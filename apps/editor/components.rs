//! Application-defined QML components for qmlrs Studio.
//!
//! Syntax highlighting is an editor concern, not part of QtQuick, so the
//! tokenizer and the highlighted overlay live in the application.  The
//! `SyntaxOverlay` component is compiled for both the native runtime and the
//! web build; it emits a single rich-text `Text` node for the visible lines.

use qmlrs::{ComponentHost, CustomComponent, CustomComponentContext, CustomNode, Result, Value};

pub fn install<H: ComponentHost>(host: &mut H) {
    host.register_component(
        CustomComponent::new("SyntaxOverlay")
            .property("source", "")
            .property("language", "qml")
            .property("scrollY", 0.0)
            .property("lineHeight", 17.5)
            .property("fontFamily", "monospace")
            .property("fontSize", 14.0)
            .property("palette", Value::Map(Default::default()))
            .build(build_overlay),
    );
}

fn build_overlay(context: &CustomComponentContext<'_>) -> Result<CustomNode> {
    let source = context.string("source");
    let language = context.string("language");
    let width = context.width();
    let height = context.height();
    let font_size = if context.number("fontSize") > 0.0 {
        context.number("fontSize")
    } else {
        14.0
    };
    let line_height = if context.number("lineHeight") > 0.0 {
        context.number("lineHeight")
    } else {
        font_size * 1.25
    };
    let scroll_y = context.number("scrollY").max(0.0);
    let first_line = (scroll_y / line_height).floor().max(0.0) as usize;
    let visible_lines = ((height.max(line_height) / line_height).ceil() as usize).max(1) + 2;

    let palette = Palette::from_context(context);
    let text = highlight(source, language, first_line, visible_lines, &palette);

    Ok(CustomNode::new("Text")
        .property("x", 0.0)
        .property("y", first_line as f64 * line_height - scroll_y)
        .property("width", width)
        .property("height", (visible_lines as f64 + 1.0) * line_height)
        .property("color", palette.text.clone())
        .property("font.family", context.string("fontFamily"))
        .property("font.pixelSize", font_size)
        .property("wrapMode", 0)
        .property("textFormat", 1)
        .property("text", text))
}

struct Palette {
    text: String,
    keyword: String,
    string: String,
    comment: String,
    number: String,
    type_name: String,
    property: String,
}

impl Palette {
    fn from_context(context: &CustomComponentContext<'_>) -> Self {
        let color = |key: &str, fallback: &str| {
            context
                .property("palette")
                .and_then(|value| match value {
                    Value::Map(values) => values.get(key),
                    _ => None,
                })
                .map(|value| value.display_string())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| fallback.to_string())
        };
        Self {
            text: color("text", "#d8dee9"),
            keyword: color("syntaxKeyword", "#c678dd"),
            string: color("syntaxString", "#98c379"),
            comment: color("syntaxComment", "#5c6370"),
            number: color("syntaxNumber", "#d19a66"),
            type_name: color("syntaxType", "#61afef"),
            property: color("syntaxProperty", "#e06c75"),
        }
    }

    fn for_kind(&self, kind: Kind) -> &str {
        match kind {
            Kind::Keyword => &self.keyword,
            Kind::String => &self.string,
            Kind::Comment => &self.comment,
            Kind::Number => &self.number,
            Kind::Type => &self.type_name,
            Kind::Property => &self.property,
        }
    }
}

fn highlight(
    source: &str,
    language: &str,
    first_line: usize,
    lines: usize,
    palette: &Palette,
) -> String {
    let chars: Vec<char> = source.chars().collect();
    let (start, end) = visible_range(&chars, first_line, lines);
    if start >= end {
        return String::new();
    }
    if !matches!(language, "qml" | "javascript" | "js" | "ecmascript") {
        return escape(&chars[start..end]);
    }

    let tokens = tokenize(&chars);
    let mut html = String::with_capacity((end - start) * 2);
    let mut cursor = start;
    for token in tokens {
        if token.end <= start || token.start >= end {
            continue;
        }
        let token_start = token.start.max(start);
        let token_end = token.end.min(end);
        if token_start > cursor {
            html.push_str(&escape(&chars[cursor..token_start]));
        }
        let color = palette.for_kind(token.kind);
        html.push_str("<span style=\"color:");
        html.push_str(color);
        html.push_str("\">");
        html.push_str(&escape(&chars[token_start..token_end]));
        html.push_str("</span>");
        cursor = token_end;
    }
    if cursor < end {
        html.push_str(&escape(&chars[cursor..end]));
    }
    html
}

fn visible_range(chars: &[char], first_line: usize, lines: usize) -> (usize, usize) {
    let mut line = 0usize;
    let mut index = 0usize;
    loop {
        if line == first_line {
            break;
        }
        if index >= chars.len() {
            return (chars.len(), chars.len());
        }
        if chars[index] == '\n' {
            line += 1;
        }
        index += 1;
    }
    let start = index;
    let mut remaining = lines.max(1);
    while index < chars.len() {
        if chars[index] == '\n' {
            remaining -= 1;
            if remaining == 0 {
                return (start, index + 1);
            }
        }
        index += 1;
    }
    (start, chars.len())
}

fn escape(chars: &[char]) -> String {
    let mut result = String::with_capacity(chars.len());
    for &ch in chars {
        match ch {
            '&' => result.push_str("&amp;"),
            '<' => result.push_str("&lt;"),
            '>' => result.push_str("&gt;"),
            '"' => result.push_str("&quot;"),
            _ => result.push(ch),
        }
    }
    result
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Keyword,
    String,
    Comment,
    Number,
    Type,
    Property,
}

struct Token {
    start: usize,
    end: usize,
    kind: Kind,
}

fn tokenize(chars: &[char]) -> Vec<Token> {
    const KEYWORDS: &[&str] = &[
        "import",
        "as",
        "property",
        "signal",
        "function",
        "readonly",
        "required",
        "on",
        "var",
        "let",
        "const",
        "if",
        "else",
        "for",
        "while",
        "do",
        "switch",
        "case",
        "default",
        "break",
        "continue",
        "return",
        "throw",
        "try",
        "catch",
        "finally",
        "new",
        "typeof",
        "instanceof",
        "in",
        "of",
        "this",
        "true",
        "false",
        "null",
        "undefined",
        "void",
        "delete",
        "class",
        "extends",
        "super",
        "export",
        "enum",
        "pragma",
        "component",
        "alias",
        "use",
    ];
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        if ch == '/' && chars.get(index + 1) == Some(&'/') {
            let start = index;
            index += 2;
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            tokens.push(Token {
                start,
                end: index,
                kind: Kind::Comment,
            });
            continue;
        }
        if ch == '/' && chars.get(index + 1) == Some(&'*') {
            let start = index;
            index += 2;
            while index < chars.len() {
                if chars[index] == '*' && chars.get(index + 1) == Some(&'/') {
                    index += 2;
                    break;
                }
                index += 1;
            }
            tokens.push(Token {
                start,
                end: index,
                kind: Kind::Comment,
            });
            continue;
        }
        if matches!(ch, '"' | '\'' | '`') {
            let start = index;
            let quote = ch;
            index += 1;
            while index < chars.len() {
                if chars[index] == '\\' {
                    index = (index + 2).min(chars.len());
                    continue;
                }
                if chars[index] == quote {
                    index += 1;
                    break;
                }
                index += 1;
            }
            tokens.push(Token {
                start,
                end: index,
                kind: Kind::String,
            });
            continue;
        }
        if ch.is_ascii_digit() {
            let start = index;
            index += 1;
            while index < chars.len()
                && (chars[index].is_ascii_alphanumeric() || matches!(chars[index], '.' | '_'))
            {
                index += 1;
            }
            tokens.push(Token {
                start,
                end: index,
                kind: Kind::Number,
            });
            continue;
        }
        if is_identifier_start(ch) {
            let start = index;
            index += 1;
            while index < chars.len() && is_identifier_continue(chars[index]) {
                index += 1;
            }
            let word = &chars[start..index];
            let is_keyword = KEYWORDS
                .iter()
                .any(|keyword| keyword.chars().eq(word.iter().copied()));
            let kind = if is_keyword {
                Some(Kind::Keyword)
            } else if next_non_space(chars, index) == Some(':') {
                Some(Kind::Property)
            } else if ch.is_uppercase() {
                Some(Kind::Type)
            } else {
                None
            };
            if let Some(kind) = kind {
                tokens.push(Token {
                    start,
                    end: index,
                    kind,
                });
            }
            continue;
        }
        index += 1;
    }
    tokens
}

fn next_non_space(chars: &[char], mut index: usize) -> Option<char> {
    while index < chars.len() {
        if !chars[index].is_whitespace() {
            return Some(chars[index]);
        }
        index += 1;
    }
    None
}

fn is_identifier_start(ch: char) -> bool {
    ch == '_' || ch == '$' || ch.is_alphabetic()
}

fn is_identifier_continue(ch: char) -> bool {
    ch == '_' || ch == '$' || ch.is_alphanumeric()
}
