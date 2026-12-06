//! Just enough JSON to write `describe --json` (RFC 8259) without a
//! library: strings escaped, numbers, arrays and objects.

use std::fmt::Write as _;

/// A JSON value to write.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Json {
    /// `null`.
    Null,
    /// A whole number.
    Number(i64),
    /// A string.
    Text(String),
    /// An array.
    Array(Vec<Json>),
    /// An object, its members in the order given.
    Object(Vec<(&'static str, Json)>),
}

/// The first character that is not a control character, which every one
/// below must be escaped (RFC 8259 section 7: "U+0000 through U+001F").
const FIRST_UNCONTROLLED: char = '\u{20}';

/// Writes `text` as a JSON string (RFC 8259 section 7).
fn write_text(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control < FIRST_UNCONTROLLED => {
                let _ = write!(out, "\\u{:04x}", u32::from(control));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

impl Json {
    /// The value as JSON text, indented by two spaces a level.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out.push('\n');
        out
    }

    fn write(&self, out: &mut String, depth: usize) {
        let indent = |out: &mut String, depth: usize| {
            out.push('\n');
            out.extend(std::iter::repeat_n("  ", depth));
        };
        match self {
            Self::Null => out.push_str("null"),
            Self::Number(number) => {
                let _ = write!(out, "{number}");
            }
            Self::Text(text) => write_text(out, text),
            Self::Array(items) if items.is_empty() => out.push_str("[]"),
            Self::Array(items) => {
                out.push('[');
                for (place, item) in items.iter().enumerate() {
                    if place > 0 {
                        out.push(',');
                    }
                    indent(out, depth.saturating_add(1));
                    item.write(out, depth.saturating_add(1));
                }
                indent(out, depth);
                out.push(']');
            }
            Self::Object(members) => {
                out.push('{');
                for (place, (name, value)) in members.iter().enumerate() {
                    if place > 0 {
                        out.push(',');
                    }
                    indent(out, depth.saturating_add(1));
                    write_text(out, name);
                    out.push_str(": ");
                    value.write(out, depth.saturating_add(1));
                }
                indent(out, depth);
                out.push('}');
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Json;

    #[test]
    fn strings_are_escaped() {
        let text = Json::Text("a\"b\\c\u{1}".to_owned()).to_text();
        assert_eq!(text, "\"a\\\"b\\\\c\\u0001\"\n");
    }

    #[test]
    fn objects_and_arrays_nest() {
        let value = Json::Object(vec![("n", Json::Number(-3)), ("a", Json::Array(vec![Json::Null]))]);
        assert_eq!(value.to_text(), "{\n  \"n\": -3,\n  \"a\": [\n    null\n  ]\n}\n");
    }
}
