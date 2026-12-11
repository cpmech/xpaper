//! Parsing of the Markdown extensions that this crate understands on top of
//! CommonMark: extended attribute blocks, citations (`[@key]`),
//! cross-references (`[@fig:key]`), and inline raw TeX commands.

use super::latex;
use crate::config::Citations;
use std::collections::BTreeSet;

/// A Markdown attribute block, e.g. `{#fig:plot .wide width=60%}`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attributes {
    /// The identifier, given as `#id`.
    pub id: Option<String>,
    /// The classes, given as `.class`.
    pub classes: Vec<String>,
    /// Additional `key=value` pairs, in source order.
    pub key_values: Vec<(String, Option<String>)>,
    /// A bare (unquoted) token, e.g. the title of a fenced div or caption.
    pub title: Option<String>,
}

impl Attributes {
    /// Look up the value of a `key=value` attribute.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.key_values
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.as_deref())
    }

    /// Parse an attribute block from the beginning of `text`.
    ///
    /// Returns the attributes and the number of bytes consumed, or `None` if
    /// `text` does not begin with a well-formed block.
    pub fn parse_prefix(text: &str) -> Option<(Attributes, usize)> {
        let leading = text.len() - text.trim_start().len();
        let text = &text[leading..];

        if !text.starts_with('{') {
            return None;
        }

        let inner_end = find_closing_brace(text)?;
        let inner = &text[1..inner_end];
        let mut attrs = Attributes::default();

        for token in tokenize_attributes(inner) {
            if let Some(rest) = token.strip_prefix('#') {
                attrs.id = Some(rest.to_string());
            } else if let Some(rest) = token.strip_prefix('.') {
                attrs.classes.push(rest.to_string());
            } else if let Some(eq) = find_unquoted_eq(&token) {
                let key = token[..eq].trim().to_string();
                let value = unquote(&token[eq + 1..]);
                if !key.is_empty() {
                    attrs.key_values.push((key, Some(value)));
                }
            } else if !token.is_empty() && attrs.title.is_none() {
                attrs.title = Some(unquote(&token));
            }
        }

        Some((attrs, leading + inner_end + 1))
    }
}

/// Find the index of the `}` that closes a leading `{`.
fn find_closing_brace(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;

    for (i, c) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }

        match c {
            '\\' => escaped = true,
            '"' if !in_quotes => in_quotes = true,
            '"' if in_quotes => in_quotes = false,
            '{' if !in_quotes => depth += 1,
            '}' if !in_quotes => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }

    None
}

/// Split the inside of an attribute block on whitespace, honoring quotes.
fn tokenize_attributes(inner: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;

    for c in inner.chars() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                current.push(c);
            }
            c if c.is_whitespace() && !in_quotes => {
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

/// Find the first `=` that is not inside quotes.
fn find_unquoted_eq(token: &str) -> Option<usize> {
    let mut in_quotes = false;

    for (i, c) in token.char_indices() {
        match c {
            '"' => in_quotes = !in_quotes,
            '=' if !in_quotes => return Some(i),
            _ => {}
        }
    }

    None
}

/// Strip one layer of surrounding double quotes.
fn unquote(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        value[1..value.len() - 1].to_string()
    } else {
        value.to_string()
    }
}

/// A single citation (`@key`) inside a bracketed group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Citation {
    /// Text that appears before the key, e.g. "see" in `[see @key]`.
    pub prefix: String,
    /// The BibTeX key.
    pub key: String,
    /// The note that appears after the key, e.g. "p. 33" in `[@key, p. 33]`.
    pub suffix: String,
    /// True for `[-@key]`, which suppresses the author name in the output.
    pub suppress_author: bool,
}

/// A cross-reference to a labeled object, e.g. `@fig:plot` or `@Fig:plot:a`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// Text that appears before the key.
    pub prefix: String,
    /// The label being referenced.
    pub key: String,
    /// Optional panel/sub-label suffix after a second colon, e.g. `a` in
    /// `[@Fig:plot:a]`, appended immediately after `\ref{...}`.
    pub sublabel: Option<String>,
    /// Text that appears after the key.
    pub suffix: String,
}

/// One element of a bracketed citation group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BracketItem {
    /// A bibliographic citation.
    Cite(Citation),
    /// A cross-reference to a labeled object.
    Reference(Reference),
    /// Literal text that sits between citations.
    Text(String),
}

/// Does this citation key name a label rather than a BibTeX entry?
///
/// Labels are written as `fig:something`, `eq:something`, and so on.
pub fn is_label_key(key: &str) -> bool {
    match key.split_once(':') {
        Some((prefix, rest)) => !rest.is_empty() && is_label_prefix(prefix),
        None => false,
    }
}

/// Is `prefix` one of the label namespace prefixes that we recognize?
pub fn is_label_prefix(prefix: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "fig", "tbl", "tab", "eq", "sec", "chap", "lst", "thm", "lem", "cor", "prp", "prop", "def",
        "ex", "exm", "rmk", "alg", "app", "note",
    ];

    PREFIXES.contains(&prefix.to_ascii_lowercase().as_str())
}

/// The LaTeX command used to reference a label.
pub fn ref_command(key: &str) -> &'static str {
    if key.split_once(':').map(|(p, _)| p) == Some("eq") {
        "\\eqref"
    } else {
        "\\ref"
    }
}

/// Should this character be part of a citation key?
fn is_key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '.' | '-' | '+' | '/' | '*')
}

/// A bare cross-reference written without brackets, e.g. `@fig:plot` or `@Fig:plot:a`.
///
/// The dialect distinguishes the two `cleveref` commands by the case of the
/// first letter: `@eq:x` becomes `\cref{eq:x}` and `@Eq:x` becomes
/// `\Cref{eq:x}`. The label prefix is always lower-cased, because labels are.
/// An optional second colon appends a panel or sub-label suffix directly after
/// the command (`@Fig:plot:a` becomes `\Cref{fig:plot}a`, rendering `Figure 1a`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BareReference {
    /// The label being referenced, with a lower-cased prefix.
    pub label: String,
    /// Does the source capitalize the prefix, as in `@Sec:`?
    pub capitalized: bool,
    /// Optional sub-label suffix written after a second colon, e.g. `a`.
    pub sublabel: Option<String>,
}

impl BareReference {
    /// The LaTeX command that references this label.
    pub fn command(&self) -> &'static str {
        if self.capitalized { "\\Cref" } else { "\\cref" }
    }

    /// The rendered LaTeX for this reference.
    pub fn render(&self) -> String {
        match &self.sublabel {
            Some(sub) => format!("{}{{{}}}{}", self.command(), self.label, latex::escape(sub)),
            None => format!("{}{{{}}}", self.command(), self.label),
        }
    }
}

/// Find the first bare reference in `text`.
///
/// Returns the byte range of the reference and what it resolves to. Trailing
/// sentence punctuation is not part of the label: `@eq:x.` references `eq:x`.
///
/// ```text
/// let (start, end, r) = find_bare_reference("see @fig:plot now").unwrap();
/// assert_eq!((start, end), (4, 13));
/// assert_eq!(r.render(), "\\cref{fig:plot}");
/// ```
pub fn find_bare_reference(text: &str) -> Option<(usize, usize, BareReference)> {
    let mut i = 0;

    while i < text.len() {
        let at = text[i..].find('@')? + i;

        // Only read `@` as a reference marker at a word boundary.
        if at > 0 {
            let prev = text[..at].chars().next_back().unwrap();
            if prev.is_alphanumeric() || prev == '_' {
                i = at + 1;
                continue;
            }
        }

        let rest = &text[at + 1..];
        let prefix_len = rest.bytes().take_while(|b| b.is_ascii_alphabetic()).count();

        if prefix_len == 0 {
            i = at + 1;
            continue;
        }

        let prefix = &rest[..prefix_len];
        let after = &rest[prefix_len..];

        if !after.starts_with(':') || !is_label_prefix(prefix) {
            i = at + 1;
            continue;
        }

        let tail = &after[1..];
        let mut key_len = tail
            .char_indices()
            .take_while(|(_, c)| is_key_char(*c))
            .last()
            .map(|(j, c)| j + c.len_utf8())
            .unwrap_or(0);

        // A label never ends in sentence punctuation, even though `.` and `:`
        // are legal inside one.
        while key_len > 0 {
            let last = tail[..key_len].chars().next_back().unwrap();
            if matches!(last, '.' | ',' | ';' | ':') {
                key_len -= last.len_utf8();
            } else {
                break;
            }
        }

        if key_len == 0 {
            i = at + 1;
            continue;
        }

        let key_body = &tail[..key_len];
        let (base, sublabel) = match key_body.split_once(':') {
            Some((b, s)) if !b.is_empty() && !s.is_empty() => (b, Some(s.to_string())),
            _ => (key_body, None),
        };
        let label = format!("{}:{base}", prefix.to_ascii_lowercase());
        let capitalized = prefix.starts_with(|c: char| c.is_ascii_uppercase());
        let end = at + 1 + prefix_len + 1 + key_len;

        return Some((
            at,
            end,
            BareReference {
                label,
                capitalized,
                sublabel,
            },
        ));
    }

    None
}

/// Parse the inside of a `[...]` group as a citation or reference group.
///
/// Returns `None` when the group does not contain any `@key` citation marker,
/// in which case the caller should treat it as ordinary text.
///
/// ```text
/// let items = parse_bracket("@smith2001, p. 33").unwrap();
/// assert_eq!(items.len(), 1);
/// ```
pub fn parse_bracket(inner: &str) -> Option<Vec<BracketItem>> {
    if !inner.contains('@') {
        return None;
    }

    let mut items = Vec::new();
    let mut saw_marker = false;

    for part in inner.split(';') {
        let part = part.trim();

        match part.find('@') {
            None => {
                if !part.is_empty() {
                    items.push(BracketItem::Text(part.to_string()));
                }
            }
            Some(at) => {
                let before = &part[..at];
                let after = &part[at + 1..];

                let key_len = after
                    .char_indices()
                    .take_while(|(_, c)| is_key_char(*c))
                    .last()
                    .map(|(i, c)| i + c.len_utf8())
                    .unwrap_or(0);

                let (key, rest) = after.split_at(key_len);
                if key.is_empty() {
                    items.push(BracketItem::Text(part.to_string()));
                    continue;
                }

                let mut prefix = before.trim().to_string();
                let suppress_author = prefix.ends_with('-');
                if suppress_author {
                    prefix.pop();
                    prefix = prefix.trim_end().to_string();
                }

                let suffix = rest
                    .trim_start()
                    .strip_prefix(',')
                    .unwrap_or(rest)
                    .trim()
                    .to_string();

                saw_marker = true;

                if is_label_key(key) && !suppress_author {
                    let (ns, rest) = key.split_once(':').unwrap();
                    let (base, sublabel) = match rest.split_once(':') {
                        Some((b, s)) if !b.is_empty() && !s.is_empty() => (b, Some(s.to_string())),
                        _ => (rest, None),
                    };
                    items.push(BracketItem::Reference(Reference {
                        prefix,
                        key: format!("{}:{base}", ns.to_ascii_lowercase()),
                        sublabel,
                        suffix,
                    }));
                } else {
                    items.push(BracketItem::Cite(Citation {
                        prefix,
                        key: key.to_string(),
                        suffix,
                        suppress_author,
                    }));
                }
            }
        }
    }

    if saw_marker { Some(items) } else { None }
}

/// Render a parsed bracketed group into LaTeX.
///
/// `citations` is the project's bibliography pipeline. It decides both the
/// command and how a page locator reads, because the two packages disagree:
/// biblatex prints the "p." itself, and natbib wants it in the argument.
pub fn render_bracket(items: &[BracketItem], citations: Citations) -> String {
    let cites: Vec<&Citation> = items
        .iter()
        .filter_map(|i| match i {
            BracketItem::Cite(c) => Some(c),
            _ => None,
        })
        .collect();

    let only_cites = items.len() == cites.len();

    // The common cases collapse into a single natbib command.
    if only_cites && !cites.is_empty() {
        let simple = cites
            .iter()
            .all(|c| c.prefix.is_empty() && c.suffix.is_empty() && !c.suppress_author);

        if simple {
            let keys = cites
                .iter()
                .map(|c| c.key.as_str())
                .collect::<Vec<_>>()
                .join(",");
            return format!("{}{{{keys}}}", cite_command(citations));
        }

        if cites.len() == 1 {
            let c = cites[0];
            let prefix = if c.prefix.is_empty() {
                None
            } else {
                Some(latex::escape(&c.prefix))
            };
            // The note is already bracketed, or empty: how a page locator
            // reads depends on the pipeline, so it is built in one place.
            let note = citation_note(&c.suffix, citations);

            if c.suppress_author {
                return format!("\\citeyearpar{note}{{{}}}", c.key);
            }

            let opts = match (prefix, note.is_empty()) {
                (None, true) => String::new(),
                (None, false) => note,
                (Some(p), true) => format!("[{p}][]"),
                (Some(p), false) => format!("[{p}]{note}"),
            };

            return format!("{}{opts}{{{}}}", cite_command(citations), c.key);
        }
    }

    // Mixed or complex groups are rendered item by item.
    let mut out = String::new();

    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str("; ");
        }

        match item {
            BracketItem::Text(t) => out.push_str(&latex::escape(t)),
            BracketItem::Reference(r) => {
                if !r.prefix.is_empty() {
                    out.push_str(&latex::escape(&r.prefix));
                    out.push(' ');
                }
                out.push_str(ref_command(&r.key));
                out.push('{');
                out.push_str(&r.key);
                out.push('}');
                if let Some(sub) = &r.sublabel {
                    out.push_str(&latex::escape(sub));
                }
                if !r.suffix.is_empty() {
                    out.push(' ');
                    out.push_str(&latex::escape(&r.suffix));
                }
            }
            BracketItem::Cite(c) => {
                if !c.prefix.is_empty() {
                    out.push_str(&latex::escape(&c.prefix));
                    out.push(' ');
                }

                let note = citation_note(&c.suffix, citations);

                if c.suppress_author {
                    out.push_str(&format!("\\citeyearpar{note}{{{}}}", c.key));
                } else {
                    out.push_str(&format!("{}{note}{{{}}}", cite_command(citations), c.key));
                }
            }
        }
    }

    out
}

/// The citation command a bibliography pipeline wants.
fn cite_command(citations: Citations) -> &'static str {
    match citations {
        Citations::Plain => "\\cite",
        Citations::Biblatex => "\\autocite",
        Citations::Natbib => "\\citep",
    }
}

/// The optional argument a citation's note goes in, in the shape the pipeline
/// expects.
///
/// Read `p. 33` as a page locator and write it for the package that
/// will print it: biblatex adds the "p." itself, so the pages are passed
/// alone, while natbib keeps the prefix and joins it with a non-breaking
/// space. Anything that is not a page locator is passed through as written.
fn citation_note(suffix: &str, citations: Citations) -> String {
    if suffix.is_empty() {
        return String::new();
    }

    match (citations, split_page_locator(suffix)) {
        (Citations::Biblatex, Some((_, pages))) => format!("[{}]", latex::escape(pages)),
        (Citations::Natbib, Some((prefix, pages))) => {
            format!("[{}~{}]", latex::escape(prefix), latex::escape(pages))
        }
        _ => format!("[{}]", latex::escape(suffix)),
    }
}

/// Split `p. 33` and `pp. 33-40` into the prefix and the pages.
fn split_page_locator(suffix: &str) -> Option<(&str, &str)> {
    for prefix in ["pp.", "p."] {
        if let Some(rest) = suffix.strip_prefix(prefix) {
            let pages = rest.trim_start();
            if !pages.is_empty() {
                return Some((prefix, pages));
            }
        }
    }

    None
}

/// Turn a heading or title into a LaTeX-label-friendly slug.
///
/// ```text
/// assert_eq!(slugify("Hello, World!"), "hello-world");
/// ```
pub fn slugify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_was_dash = false;

    for c in text.chars() {
        let c = match c {
            '\u{2013}' | '\u{2014}' => '-',
            _ => c,
        };

        if c.is_alphanumeric() {
            for lc in c.to_lowercase() {
                out.push(lc);
            }
            last_was_dash = false;
        } else if (c.is_whitespace() || matches!(c, '-' | '_' | '.' | ':' | '/'))
            && !out.is_empty()
            && !last_was_dash
        {
            out.push('-');
            last_was_dash = true;
        }
        // Everything else is dropped.
    }

    while out.ends_with('-') {
        out.pop();
    }

    if out.is_empty() {
        "section".to_string()
    } else {
        out
    }
}

/// The set of plain LaTeX commands that we allow inside running text.
///
/// This is intentionally a short, explicit allow-list. It gives authors a way
/// to use the handful of LaTeX commands that are genuinely useful mid-sentence
/// (`\ref`, `\cite`, `\SI`, ...) without making every stray backslash in prose
/// a source of cryptic TeX errors.
const INLINE_TEX_COMMANDS: &[&str] = &[
    "ref",
    "eqref",
    "autoref",
    "pageref",
    "nameref",
    "cite",
    "citep",
    "citet",
    "citealp",
    "citealt",
    "citeauthor",
    "citeyear",
    "citeyearpar",
    "copyright",
    "label",
    "hyperref",
    "url",
    "href",
    "nolinkurl",
    "footnote",
    "textbf",
    "textit",
    "texttt",
    "textrm",
    "textsf",
    "textsc",
    "emph",
    "textsuperscript",
    "textsubscript",
    "textbackslash",
    "textasciitilde",
    "textasciicircum",
    "textbar",
    "textless",
    "textgreater",
    "ldots",
    "dots",
    "cdots",
    "TeX",
    "LaTeX",
    "XeTeX",
    "si",
    "SI",
    "num",
    "qty",
    "ang",
    "degree",
    "celsius",
    "micro",
    "percent",
    "textmu",
    "textdegree",
    "checkmark",
    "boxtimes",
    "square",
    "quad",
    "qquad",
    "hfill",
    "newline",
    "linebreak",
    "par",
    "paraLabel",
    "noindent",
    "medskip",
    "smallskip",
    "bigskip",
    "vspace",
    "hspace",
    "index",
    "gls",
    "glspl",
    "acrshort",
    "acrlong",
    "input",
    "include",
    "includegraphics",
    "todo",
    "marginpar",
    "verb",
];

/// Find the first allow-listed raw LaTeX command in `text`.
///
/// Returns the byte range of the command and its arguments, if any.
///
/// ```text
/// assert_eq!(find_raw_tex("see \\ref{fig:x} now"), Some((4, 15)));
/// assert_eq!(find_raw_tex("no commands"), None);
/// ```
/// May this command be passed through unescaped?
fn allowed(name: &str, extra: &BTreeSet<String>) -> bool {
    INLINE_TEX_COMMANDS.contains(&name) || extra.contains(name)
}

/// The commands a preamble defines, by name.
///
/// The forms that matter in practice: `\newcommand`, `\renewcommand` and
/// `\providecommand`, with the name braced or bare, `\DeclareMathOperator`,
/// and plain `\def`.
pub fn collect_macro_names(tex: &str) -> BTreeSet<String> {
    const DECLARATIONS: [&str; 3] = ["newcommand", "renewcommand", "providecommand"];

    let mut names = BTreeSet::new();
    let bytes = tex.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }

        let start = i + 1;
        let mut j = start;
        while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
            j += 1;
        }

        let word = &tex[start..j];
        let declared = DECLARATIONS.contains(&word)
            || word == "def"
            || word.starts_with("DeclareMathOperator");

        if !declared {
            i = j.max(i + 1);
            continue;
        }

        // The name is braced or bare, and may sit inside the declaration's own
        // braces.
        let rest = tex[j..].trim_start();
        let unbraced = rest.strip_prefix('{').unwrap_or(rest).trim_start();
        if let Some(name) = unbraced.strip_prefix('\\') {
            let end = name
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '@')
                .unwrap_or(name.len());
            if end > 0 {
                names.insert(name[..end].to_string());
            }
        }

        i = j.max(i + 1);
    }

    names
}

/// Is `text` sitting inside an unfinished raw command's argument?
///
/// `\emph{a $x$ b}` reaches the writer as several events, because the inline
/// mathematics ends one and starts another. A scan of a single event then sees
/// `\emph{a ` -- a command whose group never closes -- and treats it as
/// ordinary text, escaping its brace and smartening what follows. Knowing that
/// the command is still open lets the writer complete the group from the events
/// that follow.
/// The same, allowing commands the project defines for itself.
pub fn raw_command_open_with(text: &str, extra: &BTreeSet<String>) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }

        let mut j = i + 1;
        while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
            j += 1;
        }

        let name = &text[i + 1..j];
        if name.is_empty() || !allowed(name, extra) {
            i += 1;
            continue;
        }

        loop {
            let rest = &text[j..];
            let trimmed = rest.trim_start();
            let skipped = rest.len() - trimmed.len();

            if trimmed.starts_with('{') {
                match find_group_end(trimmed, '{', '}') {
                    Some(end) => j += skipped + end + 1,
                    // The argument is still arriving.
                    None => return true,
                }
            } else if trimmed.starts_with('[') {
                match find_group_end(trimmed, '[', ']') {
                    Some(end) => j += skipped + end + 1,
                    None => break,
                }
            } else {
                break;
            }
        }

        i = j.max(i + 1);
    }

    false
}

#[cfg(test)]
pub fn find_raw_tex(text: &str) -> Option<(usize, usize)> {
    find_raw_tex_with(text, &BTreeSet::new())
}

/// The same, allowing commands the project defines for itself.
///
/// A document's own macros live in its preamble and it may use them in prose --
/// `\mathematica` naming a program, say. No built-in list can know them, so the
/// project's own `.tex` assets are read and their definitions added.
pub fn find_raw_tex_with(text: &str, extra: &BTreeSet<String>) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }

        let start = i;
        let mut j = i + 1;
        while j < bytes.len() && (bytes[j] as char).is_ascii_alphabetic() {
            j += 1;
        }

        let name = &text[i + 1..j];

        if name.is_empty() || !allowed(name, extra) {
            i += 1;
            continue;
        }

        // Consume optional `[...]` and `{...}` argument groups.
        loop {
            let rest = &text[j..];
            let trimmed = rest.trim_start();
            let skipped = rest.len() - trimmed.len();

            if trimmed.starts_with('[') {
                match find_group_end(trimmed, '[', ']') {
                    Some(end) => j += skipped + end + 1,
                    None => break,
                }
            } else if trimmed.starts_with('{') {
                match find_group_end(trimmed, '{', '}') {
                    Some(end) => j += skipped + end + 1,
                    None => break,
                }
            } else {
                break;
            }
        }

        return Some((start, j));
    }

    None
}

/// Find the closing bracket of a balanced group starting at `text[0]`.
fn find_group_end(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;

    for (i, c) in text.char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_attributes() {
        let (a, n) = Attributes::parse_prefix("{#fig:x .wide width=60% key=\"a b\"}").unwrap();
        assert_eq!(a.id.as_deref(), Some("fig:x"));
        assert_eq!(a.classes, vec!["wide"]);
        assert_eq!(a.get("width"), Some("60%"));
        assert_eq!(a.get("key"), Some("a b"));
        assert_eq!(n, "{#fig:x .wide width=60% key=\"a b\"}".len());
    }

    #[test]
    fn parses_bare_title_attribute() {
        let (a, _) = Attributes::parse_prefix("{.theorem \"A nice result\"}").unwrap();
        assert_eq!(a.title.as_deref(), Some("A nice result"));
        assert_eq!(a.classes, vec!["theorem"]);
    }

    #[test]
    fn rejects_non_attributes() {
        assert!(Attributes::parse_prefix("not an attr").is_none());
        assert!(Attributes::parse_prefix("{unclosed").is_none());
    }

    #[test]
    fn parses_simple_citation() {
        let items = parse_bracket("@smith2001").unwrap();
        assert_eq!(
            items,
            vec![BracketItem::Cite(Citation {
                prefix: String::new(),
                key: "smith2001".into(),
                suffix: String::new(),
                suppress_author: false,
            })]
        );
        assert_eq!(
            render_bracket(&items, Citations::Plain),
            "\\cite{smith2001}"
        );
    }

    #[test]
    fn parses_citation_with_note() {
        let items = parse_bracket("@smith2001, p. 33").unwrap();
        assert_eq!(
            render_bracket(&items, Citations::Plain),
            "\\cite[p. 33]{smith2001}"
        );
    }

    #[test]
    fn parses_multiple_citations() {
        let items = parse_bracket("@a; @b").unwrap();
        assert_eq!(render_bracket(&items, Citations::Plain), "\\cite{a,b}");
    }

    #[test]
    fn citations_follow_the_projects_pipeline() {
        for (citations, command) in [
            (Citations::Plain, "\\cite"),
            (Citations::Biblatex, "\\autocite"),
            (Citations::Natbib, "\\citep"),
        ] {
            let items = parse_bracket("@smith2001").unwrap();
            assert_eq!(
                render_bracket(&items, citations),
                format!("{command}{{smith2001}}")
            );

            let items = parse_bracket("@a; @b").unwrap();
            assert_eq!(
                render_bracket(&items, citations),
                format!("{command}{{a,b}}")
            );
        }
    }

    #[test]
    fn a_page_locator_is_written_for_the_pipeline() {
        let items = parse_bracket("@smith2001, p. 33").unwrap();

        // biblatex prints the "p." itself, so the pages are passed alone;
        // natbib keeps the prefix and joins it with a non-breaking space.
        assert_eq!(
            render_bracket(&items, Citations::Biblatex),
            "\\autocite[33]{smith2001}"
        );
        assert_eq!(
            render_bracket(&items, Citations::Natbib),
            "\\citep[p.~33]{smith2001}"
        );
        assert_eq!(
            render_bracket(&items, Citations::Plain),
            "\\cite[p. 33]{smith2001}"
        );

        // A page range keeps its comma.
        let items = parse_bracket("@smith2001, p. 234, 237").unwrap();
        assert_eq!(
            render_bracket(&items, Citations::Biblatex),
            "\\autocite[234, 237]{smith2001}"
        );

        // Something that is not a page locator is passed through.
        let items = parse_bracket("@smith2001, chap. 3").unwrap();
        assert_eq!(
            render_bracket(&items, Citations::Biblatex),
            "\\autocite[chap. 3]{smith2001}"
        );
    }

    #[test]
    fn parses_suppressed_author() {
        let items = parse_bracket("-@smith2001").unwrap();
        assert_eq!(
            render_bracket(&items, Citations::Plain),
            "\\citeyearpar{smith2001}"
        );
    }

    #[test]
    fn parses_reference() {
        let items = parse_bracket("@fig:plot").unwrap();
        assert_eq!(render_bracket(&items, Citations::Plain), "\\ref{fig:plot}");
    }

    #[test]
    fn parses_reference_with_leading_text() {
        let items = parse_bracket("see @fig:plot").unwrap();
        assert_eq!(
            render_bracket(&items, Citations::Plain),
            "see \\ref{fig:plot}"
        );
    }

    #[test]
    fn parses_equation_reference() {
        let items = parse_bracket("@eq:energy").unwrap();
        assert_eq!(
            render_bracket(&items, Citations::Plain),
            "\\eqref{eq:energy}"
        );
    }

    #[test]
    fn bracketed_reference_lowercases_its_namespace() {
        let fig = parse_bracket("see @Fig:flowchart-adaptive-driver").unwrap();
        assert_eq!(
            render_bracket(&fig, Citations::Plain),
            "see \\ref{fig:flowchart-adaptive-driver}"
        );

        let eq = parse_bracket("@Eq:energy").unwrap();
        assert_eq!(render_bracket(&eq, Citations::Plain), "\\eqref{eq:energy}");
    }

    #[test]
    fn parses_citation_with_prefix() {
        let items = parse_bracket("see @smith2001").unwrap();
        assert_eq!(
            render_bracket(&items, Citations::Plain),
            "\\cite[see][]{smith2001}"
        );
    }

    #[test]
    fn parses_citation_prefix_and_suffix() {
        let items = parse_bracket("see @smith2001, p. 33").unwrap();
        assert_eq!(
            render_bracket(&items, Citations::Plain),
            "\\cite[see][p. 33]{smith2001}"
        );
    }

    #[test]
    fn ignores_plain_brackets() {
        assert!(parse_bracket("just some text").is_none());
    }

    #[test]
    fn slugs_headings() {
        assert_eq!(slugify("Hello, World!"), "hello-world");
        assert_eq!(slugify("2. Methods & Materials"), "2-methods-materials");
        assert_eq!(slugify("---"), "section");
    }

    #[test]
    fn reads_the_names_a_preamble_defines() {
        let names = collect_macro_names(
            "\\newcommand{\\paraLabel}[1]{#1}\n\
             \\renewcommand\\foo{bar}\n\
             \\providecommand{\\baz}{}\n\
             \\DeclareMathOperator{\\argmax}{arg\\,max}\n\
             \\def\\qux{x}\n",
        );

        for name in ["paraLabel", "foo", "baz", "argmax", "qux"] {
            assert!(names.contains(name), "{name} missing from {names:?}");
        }
        // The declaration's own name is not a macro.
        assert!(!names.contains("newcommand"), "{names:?}");
    }

    #[test]
    fn a_command_the_project_defines_is_allowed_with_its_argument() {
        let mut defined = BTreeSet::new();
        defined.insert("mathematica".to_string());

        let text = "see \\mathematica{x} here";
        let (start, end) = find_raw_tex_with(text, &defined).expect("recognized as a command");
        assert_eq!(&text[start..end], "\\mathematica{x}");

        // Without a definition it is ordinary text, and would be escaped.
        assert!(find_raw_tex(text).is_none());
    }

    #[test]
    fn finds_raw_tex() {
        assert_eq!(find_raw_tex("see \\ref{fig:x} now"), Some((4, 15)));
        assert_eq!(find_raw_tex("a \\ref{a} and \\cite{b}"), Some((2, 9)));
        assert_eq!(find_raw_tex("no commands here"), None);
        assert_eq!(find_raw_tex("\\notacommand{x}"), None);
    }

    #[test]
    fn finds_raw_tex_with_two_arguments() {
        // `\href{url}{text}` consumes both brace groups.
        let text = "\\href{https://x.org}{link}";
        assert_eq!(find_raw_tex(text), Some((0, text.len())));
    }

    #[test]
    fn the_allow_list_covers_inline_prose_macros() {
        // `\page` and `\paraLabel` are project macros used mid-sentence, so
        // they must survive as raw TeX rather than be escaped.
        // A command the project defines for itself is allowed for the same
        // reason, and its argument is consumed the same way.
        let mut defined = BTreeSet::new();
        defined.insert("page".to_string());
        assert_eq!(find_raw_tex_with("x \\page{12} y", &defined), Some((2, 11)));
        assert_eq!(find_raw_tex("x \\page{12} y"), None);
        assert_eq!(find_raw_tex("\\paraLabel{Example} T"), Some((0, 19)));
        assert_eq!(find_raw_tex("\\copyright{}"), Some((0, 12)));
    }

    #[test]
    fn finds_bare_references() {
        let (start, end, r) = find_bare_reference("see @fig:plot now").unwrap();
        assert_eq!((start, end), (4, 13));
        assert_eq!(r.label, "fig:plot");
        assert_eq!(r.render(), "\\cref{fig:plot}");

        // The first letter's case selects the command; the label is lower-cased.
        let (_, _, r) = find_bare_reference("see @Sec:method-02").unwrap();
        assert_eq!(r.label, "sec:method-02");
        assert_eq!(r.command(), "\\Cref");
        assert_eq!(r.render(), "\\Cref{sec:method-02}");

        let (_, _, r) = find_bare_reference("(see @Eq:energy)").unwrap();
        assert_eq!(r.render(), "\\Cref{eq:energy}");
    }

    #[test]
    fn a_bare_reference_ignores_trailing_punctuation() {
        let (_, end, r) = find_bare_reference("in @eq:x.").unwrap();
        assert_eq!(r.label, "eq:x");
        assert_eq!(&"in @eq:x."[..end], "in @eq:x");
    }

    #[test]
    fn reference_supports_a_panel_sublabel_after_a_second_colon() {
        let (start, end, r) =
            find_bare_reference("see @Fig:solution-path-continuation:a.").unwrap();
        assert_eq!(
            &"see @Fig:solution-path-continuation:a."[start..end],
            "@Fig:solution-path-continuation:a"
        );
        assert_eq!(r.label, "fig:solution-path-continuation");
        assert_eq!(r.sublabel.as_deref(), Some("a"));
        assert_eq!(r.render(), "\\Cref{fig:solution-path-continuation}a");

        let (_, _, lower) = find_bare_reference("(@fig:plot:b)").unwrap();
        assert_eq!(lower.render(), "\\cref{fig:plot}b");

        let (_, _, range) = find_bare_reference("@Fig:plot:a-c").unwrap();
        assert_eq!(range.render(), "\\Cref{fig:plot}a-c");

        // A trailing sentence colon is still punctuation, not an empty sublabel.
        let (_, end, trailing) = find_bare_reference("see @eq:x:").unwrap();
        assert_eq!(&"see @eq:x:"[..end], "see @eq:x");
        assert_eq!(trailing.label, "eq:x");
        assert_eq!(trailing.sublabel, None);
        assert_eq!(trailing.render(), "\\cref{eq:x}");

        // Bracketed form appends the sublabel right after `\ref{...}`.
        let bracketed = parse_bracket("see @Fig:solution-path-continuation:a").unwrap();
        assert_eq!(
            render_bracket(&bracketed, Citations::Plain),
            "see \\ref{fig:solution-path-continuation}a"
        );
    }

    #[test]
    fn a_bare_reference_needs_a_known_prefix_and_a_boundary() {
        assert!(find_bare_reference("no reference here").is_none());
        assert!(find_bare_reference("mail@example.com").is_none());
        assert!(find_bare_reference("@unknown:x").is_none());
        // `@` in the middle of a word does not start a reference.
        assert!(find_bare_reference("foo@eq:x").is_none());
    }
}
