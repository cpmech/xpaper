//! Finding fenced code blocks, including multi-line attribute forms.
//!
//! CommonMark stops the info string at the end of the opening line, whereas
//! extended attribute blocks keep reading until the attribute braces balance:
//!
//! ```text
//! ```{lang=tex-table
//! include="tables/x.tex"
//! }
//! ```
//!
//! That single divergence is why this scanner exists instead of reusing a
//! CommonMark parser.

use std::collections::BTreeMap;

/// A piece of the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    /// Prose, outside any fence.
    Text(String),
    /// A fenced block, kept in pieces so it can be re-emitted unchanged.
    Block {
        /// The opening fence line or lines, verbatim.
        opener: String,
        /// The trimmed info string.
        info: String,
        /// The block body.
        content: String,
        /// The closing fence line, verbatim.
        closer: String,
    },
}

/// Are the braces in `s` balanced, ignoring those inside quotes?
fn braces_balanced(s: &str) -> bool {
    let mut depth: i32 = 0;
    let mut quoted = false;
    let mut escaped = false;

    for c in s.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '"' => quoted = !quoted,
            '{' if !quoted => depth += 1,
            '}' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return true;
                }
            }
            _ => {}
        }
    }

    false
}

/// The marker character and run length of a fence line, if it is one.
fn fence_marker(line: &str) -> Option<(char, usize, usize)> {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();

    // CommonMark allows up to three spaces of indentation.
    if indent > 3 {
        return None;
    }

    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }

    let run = trimmed.chars().take_while(|c| *c == marker).count();
    if run < 3 {
        return None;
    }

    Some((marker, run, indent))
}

/// Does `line` close a fence opened with `marker` and `run`?
fn closes_fence(line: &str, marker: char, run: usize) -> bool {
    let trimmed = line.trim_start();
    let count = trimmed.chars().take_while(|c| *c == marker).count();

    count >= run && trimmed[count..].trim().is_empty()
}

/// Split Markdown into prose and fenced blocks.
pub fn scan(input: &str) -> Vec<Segment> {
    let lines: Vec<&str> = input.split_inclusive('\n').collect();
    let mut segments = Vec::new();
    let mut text = String::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];

        let Some((marker, run, indent)) = fence_marker(line) else {
            text.push_str(line);
            i += 1;
            continue;
        };

        // The info string: the rest of the opening line, extended over as many
        // lines as it takes to balance a leading attribute block.
        let rest = &line[indent + run..];
        let mut next = i + 1;
        let info = if rest.trim_start().starts_with('{') {
            let mut buffer = rest.trim_start().to_string();
            while !braces_balanced(&buffer) && next < lines.len() {
                buffer.push_str(lines[next]);
                next += 1;
            }
            buffer.trim().to_string()
        } else {
            rest.trim().to_string()
        };

        // Find the closing fence.
        let mut close = next;
        while close < lines.len() && !closes_fence(lines[close], marker, run) {
            close += 1;
        }

        if close >= lines.len() {
            // Unterminated: not a fence after all.
            text.push_str(line);
            i += 1;
            continue;
        }

        if !text.is_empty() {
            segments.push(Segment::Text(std::mem::take(&mut text)));
        }

        segments.push(Segment::Block {
            opener: lines[i..next].concat(),
            info,
            content: lines[next..close].concat(),
            closer: lines[close].to_string(),
        });

        i = close + 1;
    }

    if !text.is_empty() {
        segments.push(Segment::Text(text));
    }

    segments
}

/// Split the inside of an attribute block on whitespace, honoring quotes.
fn tokenize(inner: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut escaped = false;

    for c in inner.chars() {
        if escaped {
            current.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' => {
                current.push(c);
                escaped = true;
            }
            '"' => {
                quoted = !quoted;
                current.push(c);
            }
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(c),
        }
    }

    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
}

/// Strip one layer of surrounding quotes.
fn unquote(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        value[1..value.len() - 1].to_string()
    } else {
        value.to_string()
    }
}

/// Undo backslash escaping inside attributes.
///
/// Drops a backslash that precedes ASCII punctuation or whitespace and
/// keeps it otherwise. That is why a caption written as
/// `\texttt{russell\\_tensor}` reaches LaTeX as `\texttt{russell\_tensor}`,
/// while `\t` in `\texttt` is left alone.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();

    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.clone().next() {
                Some(next) if next.is_ascii_punctuation() || next.is_whitespace() => {
                    out.push(next);
                    chars.next();
                }
                _ => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }

    out
}

/// Parse `{lang=rust caption="A box" label=lst:x}` into key/value pairs.
///
/// Bare flags become empty values; `.class` and `#id` tokens are ignored here
/// because none of the wrappers need them.
pub fn parse_attributes(info: &str) -> BTreeMap<String, String> {
    let mut attrs = BTreeMap::new();

    let trimmed = info.trim();
    if !trimmed.starts_with('{') {
        return attrs;
    }

    let inner = trimmed
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(trimmed);

    for token in tokenize(inner) {
        if token.starts_with('.') || token.starts_with('#') {
            continue;
        }

        match token.split_once('=') {
            Some((key, value)) => {
                attrs.insert(key.trim().to_string(), unescape(&unquote(value)));
            }
            None => {
                attrs.insert(token, String::new());
            }
        }
    }

    attrs
}

/// Render `{key=value ...}` back into an info string.
pub fn render_attributes(attrs: &BTreeMap<String, String>) -> String {
    let body: Vec<String> = attrs
        .iter()
        .map(|(k, v)| {
            if v.is_empty() {
                k.clone()
            } else {
                format!("{k}=\"{v}\"")
            }
        })
        .collect();

    if body.is_empty() {
        String::new()
    } else {
        format!("{{{}}}", body.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs_of(info: &str) -> BTreeMap<String, String> {
        parse_attributes(info)
    }

    #[test]
    fn parses_plain_pairs_and_flags() {
        let attrs = attrs_of(r#"{lang=rust caption="A box" label=lst:x flag}"#);
        assert_eq!(attrs.get("lang").unwrap(), "rust");
        assert_eq!(attrs.get("caption").unwrap(), "A box");
        assert_eq!(attrs.get("label").unwrap(), "lst:x");
        assert_eq!(attrs.get("flag").unwrap(), "");
    }

    #[test]
    fn unescapes_punctuation_and_double_backslashes() {
        // A doubled backslash becomes one, and `\_` becomes `_`.
        let attrs = attrs_of(r#"{caption="\texttt{russell\\_tensor}"}"#);
        assert_eq!(attrs.get("caption").unwrap(), r"\texttt{russell\_tensor}");
    }

    #[test]
    fn keeps_backslashes_before_letters() {
        // `\t` and `\c` are not escapes, so they survive untouched.
        let attrs = attrs_of(r#"{caption="\texttt{x} and \cite{a:1} and \%percent"}"#);
        assert_eq!(
            attrs.get("caption").unwrap(),
            r"\texttt{x} and \cite{a:1} and %percent"
        );
    }

    #[test]
    fn an_escaped_quote_does_not_end_the_value() {
        let attrs = attrs_of(r#"{caption="say \"hi\" now" label=x}"#);
        assert_eq!(attrs.get("caption").unwrap(), r#"say "hi" now"#);
        assert_eq!(attrs.get("label").unwrap(), "x");
    }

    #[test]
    fn a_quoted_brace_does_not_close_the_block() {
        assert!(braces_balanced(r#"{caption="a } b"}"#));
    }

    #[test]
    fn renders_attributes_back() {
        let attrs = attrs_of(r#"{lang=rust caption="A box" flag}"#);
        let rendered = render_attributes(&attrs);
        assert!(rendered.contains(r#"caption="A box""#), "{rendered}");
        assert!(rendered.contains("flag"), "{rendered}");
    }
}
