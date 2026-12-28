//! Just enough JSON to write what `--json` prints. Nothing here reads JSON.

use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(u64),
    String(String),
    Array(Vec<Json>),
    /// Keys are written in the order they are given.
    Object(Vec<(&'static str, Json)>),
}

impl From<bool> for Json {
    fn from(v: bool) -> Json {
        Json::Bool(v)
    }
}

impl From<u64> for Json {
    fn from(v: u64) -> Json {
        Json::Number(v)
    }
}

impl From<u32> for Json {
    fn from(v: u32) -> Json {
        Json::Number(v.into())
    }
}

impl From<usize> for Json {
    fn from(v: usize) -> Json {
        Json::Number(v as u64)
    }
}

impl From<&str> for Json {
    fn from(v: &str) -> Json {
        Json::String(v.into())
    }
}

impl From<String> for Json {
    fn from(v: String) -> Json {
        Json::String(v)
    }
}

impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(v: Option<T>) -> Json {
        v.map_or(Json::Null, Into::into)
    }
}

impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(v: Vec<T>) -> Json {
        Json::Array(v.into_iter().map(Into::into).collect())
    }
}

impl Json {
    /// The document, indented by two spaces and without a newline at the end.
    pub fn pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out
    }

    fn write(&self, out: &mut String, depth: usize) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(v) => out.push_str(if *v { "true" } else { "false" }),
            Json::Number(v) => {
                let _ = write!(out, "{v}");
            }
            Json::String(v) => write_string(out, v),
            Json::Array(items) => write_block(out, depth, ('[', ']'), items, |out, item| {
                item.write(out, depth + 1);
            }),
            Json::Object(fields) => write_block(out, depth, ('{', '}'), fields, |out, (key, value)| {
                write_string(out, key);
                out.push_str(": ");
                value.write(out, depth + 1);
            }),
        }
    }
}

fn write_block<T>(
    out: &mut String,
    depth: usize,
    (open, close): (char, char),
    items: &[T],
    mut each: impl FnMut(&mut String, &T),
) {
    out.push(open);
    for (i, item) in items.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        out.push_str(&"  ".repeat(depth + 1));
        each(out, item);
    }
    if !items.is_empty() {
        out.push('\n');
        out.push_str(&"  ".repeat(depth));
    }
    out.push(close);
}

fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_escaped_so_that_paths_and_labels_stay_what_they_are() {
        let text = Json::from("\\saves\\a \"b\"\n\t\u{1}ñ");
        assert_eq!(text.pretty(), "\"\\\\saves\\\\a \\\"b\\\"\\n\\t\\u0001ñ\"");
    }

    #[test]
    fn objects_and_arrays_nest_and_empty_ones_stay_on_one_line() {
        let value = Json::Object(vec![
            ("a", Json::from(1u64)),
            ("b", Json::Array(vec![])),
            ("c", Json::from(vec!["x"])),
            ("d", Json::from(None::<u64>)),
            ("e", Json::Object(vec![])),
        ]);
        assert_eq!(
            value.pretty(),
            "{\n  \"a\": 1,\n  \"b\": [],\n  \"c\": [\n    \"x\"\n  ],\n  \"d\": null,\n  \"e\": {}\n}"
        );
    }
}
