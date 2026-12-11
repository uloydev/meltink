//! Offline test harness for Meltink. Parses `tests/*.test.yaml` fixtures, runs
//! each case against the scheduler with mocked HTTP, and checks assertions.
//! Contract: `docs/10-testing-strategy.md`, `draft-doc.md` §3.4.

use std::collections::BTreeMap;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;

use meltink_runtime::bindings::meltink::engine::types::Item;
use meltink_runtime::host::RuntimeConfig;
use meltink_scheduler::{DirResolver, run_stream};
use serde_json::Value;
use yaml_edit::{Mapping, YamlNode};

/// Errors from loading or running a fixture.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TestError {
    /// The fixture or workflow could not be parsed.
    #[error("parse: {0}")]
    Parse(String),
    /// A workflow was invalid.
    #[error("workflow: {0}")]
    Workflow(String),
    /// The scheduler failed.
    #[error("run: {0}")]
    Run(String),
    /// An assertion failed.
    #[error("assertion failed: {0}")]
    Assertion(String),
}

/// One test case in a fixture.
#[derive(Debug, Clone)]
pub struct Case {
    /// Case name.
    pub name: String,
    /// Trigger payload (becomes the initial item body).
    pub trigger_payload: Value,
    /// Mocked HTTP responses keyed by node id -> (status, body-json).
    pub http_mocks: BTreeMap<String, (u16, Vec<u8>)>,
    /// Assertions to check.
    pub assertions: Vec<Assertion>,
}

/// A single assertion.
#[derive(Debug, Clone)]
pub enum Assertion {
    /// Node emitted `count` items on `port`.
    Count {
        /// Node id.
        node: String,
        /// Port (default "out").
        port: String,
        /// Expected count.
        count: usize,
    },
    /// Node was called (produced any output on any port).
    Called {
        /// Node id.
        node: String,
    },
}

/// A parsed fixture: a workflow plus cases.
#[derive(Debug, Clone)]
pub struct Fixture {
    /// Path to the workflow YAML.
    pub workflow: String,
    /// Cases.
    pub cases: Vec<Case>,
}

/// Load a fixture from a file path. Returns the fixture and its raw text.
///
/// # Errors
/// Returns [`TestError::Parse`] on malformed YAML.
pub fn load_fixture(path: &Path) -> Result<(Fixture, String), TestError> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| TestError::Parse(format!("{}: {e}", path.display())))?;
    let doc = yaml_edit::Document::from_str(&text).map_err(|e| TestError::Parse(e.to_string()))?;
    let root = doc
        .as_mapping()
        .ok_or_else(|| TestError::Parse("fixture root must be a mapping".into()))?;

    let workflow = root
        .get("workflow")
        .and_then(|n| n.as_scalar().map(|s| s.value().to_string()))
        .ok_or_else(|| TestError::Parse("missing 'workflow'".into()))?;

    let mut cases = Vec::new();
    if let Some(seq) = root.get_sequence("cases") {
        for i in 0..seq.len() {
            let cm = seq
                .get(i)
                .and_then(|n| n.as_mapping().cloned())
                .ok_or_else(|| TestError::Parse(format!("cases[{i}] not a mapping")))?;
            cases.push(parse_case(&cm)?);
        }
    }

    Ok((Fixture { workflow, cases }, text))
}

fn parse_case(m: &Mapping) -> Result<Case, TestError> {
    let name = m
        .get("name")
        .and_then(|n| n.as_scalar().map(|s| s.value().to_string()))
        .unwrap_or_else(|| "unnamed".into());

    let trigger_payload = m
        .get("trigger_payload")
        .map(|n| yaml_to_json(&n))
        .unwrap_or(Value::Null);

    let mut http_mocks = BTreeMap::new();
    if let Some(mocks) = m.get_mapping("mocks") {
        for key in mocks.keys() {
            let Some(node_id) = key.as_scalar().map(|s| s.value().to_string()) else {
                continue;
            };
            let Some(node_map) = mocks
                .get(node_id.as_str())
                .and_then(|n| n.as_mapping().cloned())
            else {
                continue;
            };
            if let Some(h) = node_map.get_mapping("http") {
                let status = h
                    .get("status")
                    .and_then(|n| n.as_scalar().and_then(|s| s.value().parse::<u16>().ok()))
                    .unwrap_or(200);
                let body = h
                    .get("body")
                    .map(|n| yaml_to_json(&n))
                    .unwrap_or(Value::Null);
                http_mocks.insert(
                    node_id,
                    (status, serde_json::to_vec(&body).unwrap_or_default()),
                );
            }
        }
    }

    let mut assertions = Vec::new();
    if let Some(seq) = m.get_sequence("assertions") {
        for i in 0..seq.len() {
            let am = seq
                .get(i)
                .and_then(|n| n.as_mapping().cloned())
                .ok_or_else(|| TestError::Parse(format!("assertions[{i}] not a mapping")))?;
            let node = am
                .get("node")
                .and_then(|n| n.as_scalar().map(|s| s.value().to_string()))
                .ok_or_else(|| TestError::Parse("assertion missing 'node'".into()))?;
            if let Some(count) = am
                .get("count")
                .and_then(|n| n.as_scalar().and_then(|s| s.value().parse::<usize>().ok()))
            {
                let port = am
                    .get("port")
                    .and_then(|n| n.as_scalar().map(|s| s.value().to_string()))
                    .unwrap_or_else(|| "out".into());
                assertions.push(Assertion::Count { node, port, count });
            } else if am.get("called").is_some() {
                assertions.push(Assertion::Called { node });
            }
        }
    }

    Ok(Case {
        name,
        trigger_payload,
        http_mocks,
        assertions,
    })
}

/// Run a single case against a workflow source.
///
/// # Errors
/// Returns [`TestError`] on parse/run/assertion failure.
pub async fn run_case(
    workflow_src: &str,
    workflow_name: &str,
    case: &Case,
    plugins_dir: &Path,
) -> Result<(), TestError> {
    let graph = meltink_core::parse_workflow(workflow_src)
        .map_err(|e| TestError::Workflow(e.to_string()))?;

    // Map node-id mocks to URL-keyed mocks via each node's `url` config.
    let mut url_mocks: BTreeMap<String, (u16, Vec<u8>)> = BTreeMap::new();
    for node in &graph.nodes {
        if let Some((status, body)) = case.http_mocks.get(&node.id)
            && let Some(url) = node.with.get("url").and_then(|u| u.as_str())
        {
            url_mocks.insert(url.to_string(), (*status, body.clone()));
        }
    }

    let config = RuntimeConfig {
        http_mock: Some(Arc::new(url_mocks)),
        ..Default::default()
    };

    let item = Item {
        id: format!("{workflow_name}-{}", case.name),
        idempotency_key: format!("{workflow_name}-{}", case.name),
        content_type: "application/json".into(),
        payload: serde_json::to_vec(&case.trigger_payload).unwrap_or_default(),
        headers: Vec::new(),
    };

    let resolver = DirResolver {
        plugins_dir: plugins_dir.to_path_buf(),
    };
    let outputs = run_stream(&graph, &resolver, config, vec![item])
        .await
        .map_err(|e| TestError::Run(e.to_string()))?;

    for a in &case.assertions {
        match a {
            Assertion::Count { node, port, count } => {
                let actual = outputs
                    .get(&(node.clone(), port.clone()))
                    .map(Vec::len)
                    .unwrap_or(0);
                if actual != *count {
                    return Err(TestError::Assertion(format!(
                        "case '{}': node '{node}' port '{port}' expected {count} items, got {actual}",
                        case.name
                    )));
                }
            }
            Assertion::Called { node } => {
                let called = outputs.iter().any(|((n, _), v)| n == node && !v.is_empty());
                if !called {
                    return Err(TestError::Assertion(format!(
                        "case '{}': node '{node}' was not called",
                        case.name
                    )));
                }
            }
        }
    }
    Ok(())
}

/// Run all cases in a fixture file.
///
/// # Errors
/// Returns the first failure.
pub async fn run_fixture(path: &Path, plugins_dir: &Path) -> Result<usize, TestError> {
    let (fixture, _text) = load_fixture(path)?;
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let wf_path = base.join(&fixture.workflow);
    let workflow_src = std::fs::read_to_string(&wf_path)
        .map_err(|e| TestError::Parse(format!("{}: {e}", wf_path.display())))?;
    let name = wf_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("workflow")
        .to_string();

    for case in &fixture.cases {
        run_case(&workflow_src, &name, case, plugins_dir).await?;
    }
    Ok(fixture.cases.len())
}

fn yaml_to_json(n: &YamlNode) -> Value {
    if let Some(s) = n.as_scalar() {
        let v = s.value();
        if let Ok(b) = v.parse::<bool>() {
            return Value::Bool(b);
        }
        if let Ok(i) = v.parse::<i64>() {
            return Value::from(i);
        }
        return Value::String(v);
    }
    if let Some(seq) = n.as_sequence() {
        let mut arr = Vec::with_capacity(seq.len());
        for i in 0..seq.len() {
            if let Some(item) = seq.get(i) {
                arr.push(yaml_to_json(&item));
            }
        }
        return Value::Array(arr);
    }
    if let Some(m) = n.as_mapping() {
        let mut obj = serde_json::Map::new();
        for key in m.keys() {
            if let Some(k) = key.as_scalar().map(|s| s.value().to_string())
                && let Some(val) = m.get(k.as_str())
            {
                obj.insert(k, yaml_to_json(&val));
            }
        }
        return Value::Object(obj);
    }
    Value::Null
}
