//! Minimal rich-text parsing for `Text` items.
//!
//! QtQuick's `Text` supports a subset of HTML when `textFormat` is
//! `Text.RichText`.  qmlrs implements the parts needed for styled text:
//! `<span style="color: ...">`, `<b>`, `<i>`, `<br>` and the usual character
//! entities.  Formatting other than colour is currently ignored; the plain
//! text and per-character colour spans are what the renderer consumes.

use crate::value::Color;

/// A coloured character range inside a [`crate::SceneText`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextColorSpan {
    /// Start character index (inclusive).
    pub start: usize,
    /// End character index (exclusive).
    pub end: usize,
    pub color: Color,
}

#[derive(Default)]
pub(crate) struct ParsedRichText {
    pub text: String,
    pub spans: Vec<TextColorSpan>,
    chars: usize,
}

pub(crate) fn parse(source: &str) -> ParsedRichText {
    let mut result = ParsedRichText {
        text: String::with_capacity(source.len()),
        spans: Vec::new(),
        chars: 0,
    };
    let mut colors: Vec<Option<Color>> = vec![None];
    let mut index = 0usize;
    while index < source.len() {
        let ch = source[index..]
            .chars()
            .next()
            .expect("index is on a character boundary");
        if ch == '<' {
            if source[index..].starts_with("<!--") {
                if let Some(end) = source[index + 4..].find("-->") {
                    index += 4 + end + 3;
                    continue;
                }
            }
            if let Some(length) = tag_length(&source[index..]) {
                let tag = &source[index + 1..index + length - 1];
                apply_tag(tag, &mut colors, &mut result);
                index += length;
                continue;
            }
            push_char(&mut result, ch, *colors.last().unwrap());
            index += ch.len_utf8();
        } else if ch == '&' {
            if let Some((decoded, length)) = entity(&source[index..]) {
                push_char(&mut result, decoded, *colors.last().unwrap());
                index += length;
            } else {
                push_char(&mut result, ch, *colors.last().unwrap());
                index += ch.len_utf8();
            }
        } else {
            push_char(&mut result, ch, *colors.last().unwrap());
            index += ch.len_utf8();
        }
    }
    result
}

fn push_char(result: &mut ParsedRichText, ch: char, color: Option<Color>) {
    let index = result.chars;
    result.chars += 1;
    if let Some(color) = color {
        if let Some(last) = result.spans.last_mut() {
            if last.end == index && last.color == color {
                last.end = index + 1;
                result.text.push(ch);
                return;
            }
        }
        result.spans.push(TextColorSpan {
            start: index,
            end: index + 1,
            color,
        });
    }
    result.text.push(ch);
}

/// Returns the byte length of a tag at the start of `source`.
fn tag_length(source: &str) -> Option<usize> {
    let inner = source.get(1..)?;
    let first = inner.chars().next()?;
    if !(first.is_ascii_alphabetic() || first == '/' || first == '!') {
        return None;
    }
    let end = inner.find('>')?;
    (end <= 512).then_some(end + 2)
}

fn apply_tag(tag: &str, colors: &mut Vec<Option<Color>>, result: &mut ParsedRichText) {
    let tag = tag.trim();
    if tag.eq_ignore_ascii_case("br")
        || tag.eq_ignore_ascii_case("br/")
        || tag.eq_ignore_ascii_case("br /")
    {
        push_char(result, '\n', *colors.last().unwrap());
        return;
    }
    if let Some(name) = tag.strip_prefix('/') {
        let name = name.trim().to_ascii_lowercase();
        if name == "span" && colors.len() > 1 {
            colors.pop();
        } else if name == "p" && !result.text.ends_with('\n') {
            push_char(result, '\n', *colors.last().unwrap());
        }
        return;
    }
    let name = tag
        .split(|ch: char| ch.is_ascii_whitespace() || ch == '/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if name == "span" {
        colors.push(span_color(tag).or(*colors.last().unwrap()));
    } else if name == "p" && !result.text.is_empty() && !result.text.ends_with('\n') {
        push_char(result, '\n', *colors.last().unwrap());
    }
}

fn span_color(tag: &str) -> Option<Color> {
    let lower = tag.to_ascii_lowercase();
    let start = lower.find("color:")? + "color:".len();
    let value = tag[start..].trim_start();
    let end = value.find([';', '"', '\'']).unwrap_or(value.len());
    Color::parse(value[..end].trim())
}

fn entity(source: &str) -> Option<(char, usize)> {
    let end = source.find(';')?;
    if end > 12 {
        return None;
    }
    let name = &source[1..end];
    let ch = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" | "#39" => '\'',
        "nbsp" => '\u{a0}',
        _ => {
            if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                char::from_u32(u32::from_str_radix(hex, 16).ok()?)?
            } else {
                let decimal = name.strip_prefix('#')?;
                char::from_u32(decimal.parse::<u32>().ok()?)?
            }
        }
    };
    Some((ch, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(hex: &str) -> Color {
        Color::parse(hex).unwrap()
    }

    #[test]
    fn extracts_plain_text_and_color_spans() {
        let parsed = parse(
            "<span style=\"color: #ff0000\">red</span> plain &amp; <span style='color:#00ff00'>green</span>",
        );
        assert_eq!(parsed.text, "red plain & green");
        assert_eq!(parsed.spans.len(), 2);
        assert_eq!(&parsed.text[0..3], "red");
        assert_eq!(parsed.spans[0].start, 0);
        assert_eq!(parsed.spans[0].end, 3);
        assert_eq!(parsed.spans[0].color, color("#ff0000"));
        assert_eq!(parsed.spans[1].start, 12);
        assert_eq!(parsed.spans[1].end, 17);
        assert_eq!(parsed.spans[1].color, color("#00ff00"));
    }

    #[test]
    fn nested_spans_restore_the_outer_color() {
        let parsed =
            parse("<span style=\"color:#ff0000\">a<span style=\"color:#0000ff\">b</span>c</span>");
        assert_eq!(parsed.text, "abc");
        assert_eq!(parsed.spans.len(), 3);
        assert_eq!(parsed.spans[0].color, color("#ff0000"));
        assert_eq!(parsed.spans[1].color, color("#0000ff"));
        assert_eq!(parsed.spans[2].color, color("#ff0000"));
    }

    #[test]
    fn line_breaks_and_entities() {
        let parsed = parse("one<br/>two&lt;three&#32;four");
        assert_eq!(parsed.text, "one\ntwo<three four");
        assert!(parsed.spans.is_empty());
    }

    #[test]
    fn malformed_markup_is_kept_as_text() {
        let parsed = parse("a < b & c");
        assert_eq!(parsed.text, "a < b & c");
    }
}
