//! Structural validation of `{{ ... }}` templates.
//!
//! Full JSONata parsing lands in `meltink-scripting` (T3.1). Here we do the
//! cheap, dependency-free checks the loader needs: balanced braces, non-empty
//! expressions, and binding roots limited to the documented set plus JSONata
//! built-ins (docs/05-expression-language.md).

use std::collections::BTreeSet;

use crate::error::CoreError;

/// The only host-provided bindings a template may reference at the root.
const BINDINGS: &[&str] = &["item", "exec", "state", "header"];

/// A conservative allowlist of JSONata built-in function names. Anything else
/// starting with `$` is rejected at load so typos fail fast.
const BUILTINS: &[&str] = &[
    "sum",
    "count",
    "max",
    "min",
    "average",
    "string",
    "number",
    "boolean",
    "not",
    "exists",
    "map",
    "filter",
    "reduce",
    "sift",
    "keys",
    "lookup",
    "spread",
    "merge",
    "append",
    "sort",
    "reverse",
    "distinct",
    "zip",
    "each",
    "error",
    "assert",
    "type",
    "abs",
    "floor",
    "ceil",
    "round",
    "power",
    "sqrt",
    "random",
    "formatNumber",
    "formatBase",
    "formatInteger",
    "parseInteger",
    "fromMillis",
    "toMillis",
    "uppercase",
    "lowercase",
    "trim",
    "pad",
    "contains",
    "split",
    "join",
    "match",
    "replace",
    "substring",
    "substringBefore",
    "substringAfter",
    "length",
    "base64encode",
    "base64decode",
    "encodeUrlComponent",
    "encodeUrl",
    "decodeUrlComponent",
    "decodeUrl",
    "eval",
    "clone",
    "now",
    "millis",
];

/// Validate every interpolatable string in a node config value.
///
/// # Errors
/// Returns one [`CoreError::Expression`] per offending string.
#[must_use]
pub fn validate_value(value: &serde_json::Value, field: &str) -> Vec<CoreError> {
    let mut out = Vec::new();
    walk(value, field, &mut out);
    out
}

fn walk(value: &serde_json::Value, field: &str, out: &mut Vec<CoreError>) {
    match value {
        serde_json::Value::String(s) => {
            if let Err(e) = check_template(s, field) {
                out.push(e);
            }
        }
        serde_json::Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                walk(item, &format!("{field}[{i}]"), out);
            }
        }
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                walk(v, &format!("{field}.{k}"), out);
            }
        }
        _ => {}
    }
}

fn check_template(s: &str, field: &str) -> Result<(), CoreError> {
    let mut rest = s;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err(CoreError::Expression {
                field: field.to_string(),
                message: "unterminated '{{' (missing '}}')".into(),
            });
        };
        let expr = &after[..end];
        if expr.trim().is_empty() {
            return Err(CoreError::Expression {
                field: field.to_string(),
                message: "empty expression".into(),
            });
        }
        check_bindings(expr, field)?;
        rest = &after[end + 2..];
    }
    Ok(())
}

fn check_bindings(expr: &str, field: &str) -> Result<(), CoreError> {
    let allowed: BTreeSet<&str> = BINDINGS.iter().chain(BUILTINS).copied().collect();
    let bytes = expr.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            let name = &expr[start..j];
            // `$` alone (rare) or a known root is fine; unknown roots are typos.
            if !name.is_empty() && !allowed.contains(name) {
                return Err(CoreError::Expression {
                    field: field.to_string(),
                    message: format!("unknown binding or function '${name}'"),
                });
            }
            i = j;
        } else {
            i += 1;
        }
    }
    Ok(())
}
