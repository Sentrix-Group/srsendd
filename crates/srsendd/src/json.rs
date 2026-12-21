//! Newline-delimited JSON events. See `docs/cli-output.md`.

use std::fmt::Write as _;

/// Bumped only on a backward incompatible change.
const SCHEMA_VERSION: u32 = 1;

pub enum Value {
    Str(String),
    Num(u64),
    Bool(bool),
    Null,
    List(Vec<Value>),
    Object(Vec<(&'static str, Value)>),
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Self::Str(v.to_string())
    }
}

impl From<u64> for Value {
    fn from(v: u64) -> Self {
        Self::Num(v)
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}

/// Strings are escaped beyond what JSON requires: nothing that could steer a
/// terminal reaches the output raw.
fn string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control()
                || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') =>
            {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn value(out: &mut String, v: &Value) {
    match v {
        Value::Str(s) => string(out, s),
        Value::Num(n) => {
            let _ = write!(out, "{n}");
        }
        Value::Bool(b) => {
            let _ = write!(out, "{b}");
        }
        Value::Null => out.push_str("null"),
        Value::List(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                value(out, item);
            }
            out.push(']');
        }
        Value::Object(fields) => {
            out.push('{');
            for (i, (key, item)) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                string(out, key);
                out.push(':');
                value(out, item);
            }
            out.push('}');
        }
    }
}

/// One event line, without the newline.
pub fn line(event: &str, fields: Vec<(&'static str, Value)>) -> String {
    let mut all = vec![
        ("schema_version", Value::Num(SCHEMA_VERSION.into())),
        ("event", event.into()),
    ];
    all.extend(fields);
    let mut out = String::new();
    value(&mut out, &Value::Object(all));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_is_one_line_without_control_characters() {
        let out = line(
            "file_done",
            vec![("path", "a\"b\\\x1b[31m\n\u{202e}\u{9b}é".into())],
        );
        assert_eq!(
            out,
            r#"{"schema_version":1,"event":"file_done","path":"a\"b\\\u001b[31m\n\u202e\u009bé"}"#
        );
        assert!(!out.chars().any(char::is_control));
    }
}
