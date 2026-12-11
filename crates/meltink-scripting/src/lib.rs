//! Host-side expression engine (ADR-09, ADR-11).
//!
//! Evaluates `{{ ... }}` templates and bare JSONata expressions against an item,
//! deterministically, with no JS and no side effects. Used by the scheduler for
//! interpolation (T3.2) and by the host `expr.eval` import for `core/switch`.

use jsonata_core::evaluator::Evaluator;
use jsonata_core::{parser, value::JValue};
use serde_json::Value;

/// Errors from expression evaluation.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ExprError {
    /// The JSONata source did not parse.
    #[error("expression parse error: {0}")]
    Parse(String),
    /// Evaluation failed at runtime.
    #[error("expression evaluation error: {0}")]
    Eval(String),
    /// The provided data was not valid JSON.
    #[error("invalid JSON data: {0}")]
    Data(String),
}

/// Bindings available to expressions (`docs/05-expression-language.md`).
#[derive(Debug, Default, Clone)]
pub struct Bindings {
    /// The current item, as JSON.
    pub item: Value,
    /// Execution metadata, as JSON.
    pub exec: Value,
    /// Read-only node state snapshot, as JSON.
    pub state: Value,
}

/// Evaluate a bare JSONata expression against the given bindings.
///
/// # Errors
/// Returns [`ExprError`] on parse or evaluation failure.
pub fn eval(source: &str, bindings: &Bindings) -> Result<Value, ExprError> {
    let ast = parser::parse(source).map_err(|e| ExprError::Parse(e.to_string()))?;

    let data = to_jvalue(&bindings.item)?;
    let mut ev = Evaluator::new();
    ev.bind("item".into(), data.clone());
    ev.bind("exec".into(), to_jvalue(&bindings.exec)?);
    ev.bind("state".into(), to_jvalue(&bindings.state)?);

    let out = ev
        .evaluate(&ast, &data)
        .map_err(|e| ExprError::Eval(e.to_string()))?;
    Ok(jvalue_to_json(&out))
}

/// Evaluate a `{{ ... }}` template.
///
/// * A string that is exactly one `{{ expr }}` yields the expression's native
///   JSON type.
/// * A string mixing literal text and `{{ expr }}` yields a string with each
///   expression coerced.
/// * A string with no `{{` is returned unchanged.
///
/// # Errors
/// Returns [`ExprError`] if any embedded expression fails to parse or evaluate.
pub fn interpolate(template: &str, bindings: &Bindings) -> Result<Value, ExprError> {
    let whole = whole_expression(template);
    if let Some(expr) = whole {
        return eval(expr, bindings);
    }

    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            // Unterminated: treat the remainder literally (validated at load).
            out.push_str(&rest[start..]);
            return Ok(Value::String(out));
        };
        let expr = &after[..end];
        let value = eval(expr, bindings)?;
        out.push_str(&coerce_to_string(&value));
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(Value::String(out))
}

/// Recursively interpolate every string in a JSON value (node config).
///
/// # Errors
/// Returns [`ExprError`] if any embedded expression fails.
pub fn interpolate_value(value: &Value, bindings: &Bindings) -> Result<Value, ExprError> {
    match value {
        Value::String(s) => interpolate(s, bindings),
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(interpolate_value(item, bindings)?);
            }
            Ok(Value::Array(out))
        }
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), interpolate_value(v, bindings)?);
            }
            Ok(Value::Object(out))
        }
        other => Ok(other.clone()),
    }
}

/// If `s` is exactly one `{{ ... }}` expression, return the inner source.
fn whole_expression(s: &str) -> Option<&str> {
    let t = s.trim();
    let inner = t.strip_prefix("{{")?.strip_suffix("}}")?;
    if inner.contains("{{") || inner.contains("}}") {
        return None;
    }
    Some(inner)
}

fn coerce_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn to_jvalue(v: &Value) -> Result<JValue, ExprError> {
    let text = serde_json::to_string(v).map_err(|e| ExprError::Data(e.to_string()))?;
    JValue::from_json_str(&text).map_err(|e| ExprError::Data(e.to_string()))
}

fn jvalue_to_json(v: &JValue) -> Value {
    match v.to_json_string() {
        Ok(text) => serde_json::from_str(&text).unwrap_or(Value::Null),
        Err(_) => Value::Null,
    }
}
