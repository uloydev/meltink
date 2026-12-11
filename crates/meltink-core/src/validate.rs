//! Validation: DAG acyclicity, reachability, edges, egress, and expressions.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::error::CoreError;
use crate::expr;
use crate::ir::{GraphIr, Join};

/// Validate a compiled graph against the project egress allowlist.
///
/// Returns the first error found. See [`validate_all`] to collect every error.
///
/// # Errors
/// Returns [`CoreError`] for the first invariant violation.
pub fn validate(graph: &GraphIr, egress_allow: &[String]) -> Result<(), CoreError> {
    validate_all(graph, egress_allow)
        .into_iter()
        .next()
        .map_or(Ok(()), Err)
}

/// Validate and collect every error found.
#[must_use]
pub fn validate_all(graph: &GraphIr, egress_allow: &[String]) -> Vec<CoreError> {
    let mut errors = Vec::new();

    // Unique ids.
    let mut ids = BTreeSet::new();
    for node in graph.all_nodes() {
        if !ids.insert(node.id.clone()) {
            errors.push(CoreError::NodeId(format!("duplicate: {}", node.id)));
        }
    }

    // Edges resolve.
    let mut inbound: BTreeMap<&str, Vec<(&str, Option<&str>)>> = BTreeMap::new();
    for e in &graph.edges {
        if graph.node(&e.from).is_none() {
            errors.push(CoreError::BadEdge {
                from: e.from.clone(),
                to: e.to.clone(),
                port: e.port.clone().map(|p| format!(".{p}")).unwrap_or_default(),
            });
            continue;
        }
        if graph.node(&e.to).is_none() {
            errors.push(CoreError::BadEdge {
                from: e.from.clone(),
                to: e.to.clone(),
                port: String::new(),
            });
            continue;
        }
        inbound
            .entry(e.to.as_str())
            .or_default()
            .push((e.from.as_str(), e.port.as_deref()));
    }

    // Acyclicity + reachability (Kahn from the trigger).
    let order = match kahn(graph) {
        Ok(order) => Some(order),
        Err(e) => {
            errors.push(e);
            None
        }
    };
    if let Some(order) = &order {
        let reachable: BTreeSet<&str> = order.iter().map(String::as_str).collect();
        for node in &graph.nodes {
            if !reachable.contains(node.id.as_str()) {
                errors.push(CoreError::Unreachable(node.id.clone()));
            }
        }
    }

    // Zip requires >=2 inbound edges with distinct ports.
    for node in &graph.nodes {
        if node.join == Some(Join::Zip) {
            let ins = inbound.get(node.id.as_str()).map_or(&[][..], Vec::as_slice);
            let ports: BTreeSet<Option<&str>> = ins.iter().map(|(_, p)| *p).collect();
            if ins.len() < 2 || ports.len() < 2 {
                errors.push(CoreError::BadJoin(node.id.clone()));
            }
        }
    }

    // Egress subset of project allowlist.
    let allow: BTreeSet<&str> = egress_allow.iter().map(String::as_str).collect();
    for node in graph.all_nodes() {
        for host in &node.egress {
            if !allow.contains(host.as_str()) {
                errors.push(CoreError::EgressDenied {
                    node: node.id.clone(),
                    host: host.clone(),
                });
            }
        }
    }

    // Expressions in `with` string fields.
    for node in graph.all_nodes() {
        errors.extend(expr::validate_value(&node.with, &node.id));
    }

    errors
}

/// Kahn's algorithm over the derived edges. Returns a topological order of ids
/// (trigger first), or [`CoreError::Cyclic`].
fn kahn(graph: &GraphIr) -> Result<Vec<String>, CoreError> {
    let mut indeg: BTreeMap<&str, usize> = BTreeMap::new();
    let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for node in graph.all_nodes() {
        indeg.entry(node.id.as_str()).or_insert(0);
        adj.entry(node.id.as_str()).or_default();
    }
    for e in &graph.edges {
        if let (Some(_), Some(_)) = (graph.node(&e.from), graph.node(&e.to)) {
            adj.entry(e.from.as_str()).or_default().push(e.to.as_str());
            *indeg.entry(e.to.as_str()).or_insert(0) += 1;
        }
    }

    // Deterministic start order: trigger first, then nodes in declaration order.
    let mut queue: VecDeque<&str> = VecDeque::new();
    queue.push_back(graph.trigger.id.as_str());
    for node in &graph.nodes {
        if indeg.get(node.id.as_str()).copied().unwrap_or(0) == 0 {
            queue.push_back(node.id.as_str());
        }
    }

    let mut order = Vec::with_capacity(indeg.len());
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    while let Some(id) = queue.pop_front() {
        if !seen.insert(id) {
            continue;
        }
        order.push(id.to_string());
        if let Some(nexts) = adj.get(id) {
            for &n in nexts {
                if let Some(d) = indeg.get_mut(n) {
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        queue.push_back(n);
                    }
                }
            }
        }
    }

    if order.len() != indeg.len() {
        return Err(CoreError::Cyclic);
    }
    Ok(order)
}
