//! JSON pretty-printing and syntax highlighting for the result pane.

use ratatui::style::Color;
use ratatui::text::{Line, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonToken {
    Key,
    String,
    Number,
    Boolean,
    Null,
    Punctuation,
    Whitespace,
}

/// Tokenizes a single line of JSON text.
pub fn tokenize(line: &str) -> Vec<(&str, JsonToken)> {
    let mut tokens = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        let c = rest.chars().next().unwrap();
        match c {
            '"' => {
                let mut token_end = rest.len();
                let mut escaped = false;
                for (offset, ch) in rest.char_indices() {
                    if offset == 0 {
                        continue;
                    }
                    if escaped {
                        escaped = false;
                        continue;
                    }
                    if ch == '\\' {
                        escaped = true;
                        continue;
                    }
                    if ch == '"' {
                        token_end = offset + 1;
                        break;
                    }
                }
                let kind = if rest[token_end..].trim_start().starts_with(':') {
                    JsonToken::Key
                } else {
                    JsonToken::String
                };
                tokens.push((&rest[..token_end], kind));
                rest = &rest[token_end..];
            }
            '{' | '}' | '[' | ']' | ':' | ',' => {
                tokens.push((&rest[..1], JsonToken::Punctuation));
                rest = &rest[1..];
            }
            ' ' | '\t' => {
                let mut end = 1;
                for (offset, ch) in rest.char_indices() {
                    if ch == ' ' || ch == '\t' {
                        end = offset + 1;
                    } else {
                        break;
                    }
                }
                tokens.push((&rest[..end], JsonToken::Whitespace));
                rest = &rest[end..];
            }
            '-' | '0'..='9' => {
                let mut end = 1;
                for (offset, ch) in rest.char_indices() {
                    if ch.is_ascii_digit() || ch == '-' || ch == '.' || ch == 'e' || ch == 'E' || ch == '+' {
                        end = offset + 1;
                    } else {
                        break;
                    }
                }
                tokens.push((&rest[..end], JsonToken::Number));
                rest = &rest[end..];
            }
            _ => {
                if rest.starts_with("false") {
                    tokens.push((&rest[..5], JsonToken::Boolean));
                    rest = &rest[5..];
                } else if rest.starts_with("true") {
                    tokens.push((&rest[..4], JsonToken::Boolean));
                    rest = &rest[4..];
                } else if rest.starts_with("null") {
                    tokens.push((&rest[..4], JsonToken::Null));
                    rest = &rest[4..];
                } else {
                    let len = c.len_utf8();
                    tokens.push((&rest[..len], JsonToken::Punctuation));
                    rest = &rest[len..];
                }
            }
        }
    }
    tokens
}

/// Renders one line of text as a sequence of styled spans.
pub fn syntax_highlight<'a>(line: &'a str) -> Vec<Span<'a>> {
    tokenize(line)
        .into_iter()
        .filter(|(token, _)| !token.is_empty())
        .map(|(token, kind)| {
            let color = match kind {
                JsonToken::Key => Color::Cyan,
                JsonToken::String => Color::Green,
                JsonToken::Number => Color::Yellow,
                JsonToken::Boolean => Color::Magenta,
                JsonToken::Null => Color::Red,
                JsonToken::Punctuation | JsonToken::Whitespace => Color::Indexed(238),
            };
            Span::styled(token, ratatui::style::Style::default().fg(color))
        })
        .collect()
}

/// Renders every line of `text` as styled lines (whitespace preserved).
pub fn highlight_lines<'a>(text: &'a str) -> Vec<Line<'a>> {
    text.lines().map(|line| Line::from(syntax_highlight(line))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenize_keys_strings_numbers() {
        let tokens = tokenize("  \"city\": \"Paris\", 42");
        let kinds: Vec<(&str, JsonToken)> = tokens.into_iter().collect();
        let key_idx = kinds.iter().position(|(t, _k)| t.contains("city")).unwrap();
        assert_eq!(kinds[key_idx].1, JsonToken::Key, "keys highlighted as keys: {kinds:?}");
        let value_idx = kinds.iter().position(|(t, _k)| t.contains("Paris")).unwrap();
        assert_eq!(kinds[value_idx].1, JsonToken::String, "string values highlighted as strings: {kinds:?}");
        let number_idx = kinds.iter().position(|(t, _k)| *t == "42").unwrap();
        assert_eq!(kinds[number_idx].1, JsonToken::Number);
    }

    #[test]
    fn tokenize_boolean_and_null() {
        let tokens = tokenize("true");
        assert_eq!(tokens.last().unwrap().1, JsonToken::Boolean);
        let tokens = tokenize("false");
        assert_eq!(tokens.last().unwrap().1, JsonToken::Boolean);
        let tokens = tokenize("null");
        assert_eq!(tokens.last().unwrap().1, JsonToken::Null);
    }

    #[test]
    fn tokenize_does_not_treat_keys_as_strings() {
        let tokens = tokenize("\"k\": \"v\"");
        let kinds: Vec<JsonToken> = tokens.iter().map(|(_, k)| *k).collect();
        assert!(kinds.contains(&JsonToken::Key));
        assert!(kinds.contains(&JsonToken::String));
        let key_pos = kinds.iter().position(|k| *k == JsonToken::Key).unwrap();
        let string_pos = kinds.iter().position(|k| *k == JsonToken::String).unwrap();
        assert!(key_pos < string_pos, "key must come before the string value: {kinds:?}");
    }

    #[test]
    fn syntax_highlight_applies_styles() {
        let spans = syntax_highlight("\"city\": \"Paris\"");
        let kinds: Vec<(&str, Color)> = spans.iter().map(|s| (s.content.as_ref(), s.style.fg.unwrap())).collect();
        assert_eq!(kinds[0].1, Color::Cyan, "key color: {kinds:?}");
        assert_eq!(kinds[1].1, Color::Indexed(238), "colon: {kinds:?}");
        assert_eq!(kinds[2].1, Color::Indexed(238), "whitespace: {kinds:?}");
        assert_eq!(kinds[3].1, Color::Green, "string color: {kinds:?}");
    }

    #[test]
    fn highlight_lines_preserves_indentation() {
        let lines = highlight_lines("{\n  \"a\": 1\n}");
        assert_eq!(lines.len(), 3);
        let all: String = lines.iter().flat_map(|l| l.spans.iter().map(|s| s.content.as_ref().to_string())).collect();
        assert_eq!(all, "{  \"a\": 1}");
        let line_content: Vec<String> = lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref().to_string()).collect()).collect();
        assert_eq!(line_content[1], "  \"a\": 1");
    }

    #[test]
    fn syntax_highlight_colors_number_and_boolean() {
        let spans = syntax_highlight("42");
        assert_eq!(spans.last().unwrap().style.fg, Some(Color::Yellow));
        let spans = syntax_highlight("true");
        assert_eq!(spans.last().unwrap().style.fg, Some(Color::Magenta));
        let spans = syntax_highlight("null");
        assert_eq!(spans.last().unwrap().style.fg, Some(Color::Red));
    }
}
