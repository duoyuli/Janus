//! JSON as the events carry it, read as the app always has: a missing field is empty.

use serde_json::Value;

/// A field as text: a string as it is, a number or a boolean written out, null empty.
pub fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Number(n) => n.as_i64().map_or_else(|| n.to_string(), |i| i.to_string()),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

/// An array field's items as text.
pub fn texts(v: &Value) -> Vec<String> {
    list(v).iter().map(text).collect()
}

/// An array field's items; none when it is not an array.
pub fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}

/// Present and not empty, zero or false (an array or object counts whatever it holds).
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
