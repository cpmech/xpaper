//! Conversion of a pulldown-cmark event stream into a LaTeX document body.
//!
//! The conversion is a single pass over a collected vector of events. Events
//! are collected up front so that the writer can look ahead: this is what
//! makes it possible to attach `{#fig:label width=50%}` attributes to the
//! preceding image, to give labeled display equations their own environment,
//! and to pick up colon-prefixed table captions.
//!
//! This is `xpaper`'s built-in Markdown writer, matching the paper Markdown
//! dialect (bare `@fig:x` references, labels after display mathematics, and raw
//! LaTeX blocks).

use std::collections::HashMap;

use anyhow::Result;
use pulldown_cmark::{Alignment, BlockQuoteKind, Event, HeadingLevel, Tag, TagEnd};

use super::Options;
use super::latex::{escape, escape_between, escape_path, escape_url};
use super::syntax::{self, Attributes};

/// A piece of inline content.
#[derive(Clone, Debug)]
enum Inline {
    /// Literal source text, to be escaped for LaTeX.
    Text(String),
    /// LaTeX that has already been produced.
    Verbatim(String),
    /// An image.
    Image {
        /// The image path or URL.
        dest: String,
        /// The rendered caption, from the Markdown alt text.
        caption: String,
        /// The caption as text: the figure's `alt` key, and whether the
        /// figure has a caption at all.
        plain_caption: String,
        /// Any `{...}` attributes that followed the image.
        attrs: Option<Attributes>,
    },
    /// A math expression.
    Math {
        /// The TeX source of the expression.
        body: String,
        /// Was it written as display math (`$$...$$`)?
        display: bool,
        /// An explicit label, from a trailing `{#eq:...}`.
        label: Option<String>,
    },
    /// A footnote whose body has already been rendered.
    Footnote(String),
}

/// A nested block-level context.
struct Frame {
    kind: FrameKind,
}

enum FrameKind {
    Root,
    Paragraph {
        items: Vec<Inline>,
        implicit: bool,
    },
    Heading {
        level: HeadingLevel,
        attrs: Attributes,
        items: Vec<Inline>,
        plain: String,
    },
    Link {
        dest: String,
        items: Vec<Inline>,
    },
    Image {
        dest: String,
        alt: Vec<Inline>,
    },
    Item,
    List {
        ordered: bool,
    },
    Quote,
    CodeBlock {
        info: String,
        text: String,
    },
    Table {
        aligns: Vec<Alignment>,
        head: Vec<Vec<Vec<Inline>>>,
        body: Vec<Vec<Vec<Inline>>>,
    },
    TableRow {
        cells: Vec<Vec<Inline>>,
        current: Vec<Inline>,
    },
    DefinitionList,
    DefinitionTitle {
        items: Vec<Inline>,
    },
    DefinitionBody,
    HtmlBlock {
        text: String,
    },
    Metadata,
}

impl FrameKind {
    /// The inline buffer that content should be appended to, if this frame
    /// holds inline content.
    fn inline_items_mut(&mut self) -> Option<&mut Vec<Inline>> {
        match self {
            FrameKind::Paragraph { items, .. } => Some(items),
            FrameKind::Heading { items, .. } => Some(items),
            FrameKind::Link { items, .. } => Some(items),
            FrameKind::Image { alt, .. } => Some(alt),
            FrameKind::TableRow { current, .. } => Some(current),
            FrameKind::DefinitionTitle { items } => Some(items),
            _ => None,
        }
    }
}

/// Convert a Markdown body into a LaTeX body.
pub fn render_body(markdown: &str, opts: &Options) -> Result<String> {
    let mut options = pulldown_cmark::Options::empty();
    options.insert(
        pulldown_cmark::Options::ENABLE_TABLES
            | pulldown_cmark::Options::ENABLE_FOOTNOTES
            | pulldown_cmark::Options::ENABLE_STRIKETHROUGH
            | pulldown_cmark::Options::ENABLE_TASKLISTS
            | pulldown_cmark::Options::ENABLE_HEADING_ATTRIBUTES
            | pulldown_cmark::Options::ENABLE_MATH
            | pulldown_cmark::Options::ENABLE_GFM
            | pulldown_cmark::Options::ENABLE_DEFINITION_LIST
            | pulldown_cmark::Options::ENABLE_SUPERSCRIPT
            | pulldown_cmark::Options::ENABLE_SUBSCRIPT,
    );

    let repaired = repair_display_math(markdown);
    let events: Vec<Event<'_>> = pulldown_cmark::Parser::new_ext(&repaired, options).collect();

    let (skip, footnotes) = collect_footnotes(&events, opts)?;

    let mut writer = Writer::new(opts, &footnotes);
    writer.run(&events, &skip)?;

    Ok(writer.finish())
}

/// Keep `$$...$$` display mathematics in one piece.
///
/// A line inside a math span that Markdown reads as the start of a block -- a
/// lone `=`, a `-` bullet, a `#` heading, and so on -- interrupts the span, and
/// pulldown-cmark then never recognizes the surrounding `$$` as mathematics.
/// The body is escaped as ordinary text, the paragraph breaks into a list or a
/// setext heading, and a `{#eq:...}` after the closing `$$` is never attached.
/// LaTeX does not care whether two math tokens are separated by a space or a
/// newline, so joining such a line to the one above it is invisible to the
/// output and keeps the span intact.
///
/// This is a repair, not a general Markdown rule: a `$$` closer may sit at the
/// end of a content line, so the delimiter scan looks at both ends of a line.
fn repair_display_math(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut in_math = false;
    let mut fence: Option<(char, usize)> = None;

    for line in markdown.split_inclusive('\n') {
        let trimmed = line.trim();

        // A fenced block is not Markdown to rewrite.
        if let Some((marker, length)) = fence {
            if closes_fence(trimmed, marker, length) {
                fence = None;
            }
            out.push_str(line);
            continue;
        }
        if let Some(start) = opens_fence(trimmed) {
            fence = Some(start);
            out.push_str(line);
            continue;
        }

        let opens = line.trim_start().starts_with("$$");
        let closes = line.trim_end().ends_with("$$");

        if opens || closes {
            // `$$` alone is one delimiter; `$$ ... $$` on one line is two,
            // which leaves the surrounding state unchanged.
            let delimiters = if trimmed == "$$" {
                1
            } else {
                usize::from(opens) + usize::from(closes)
            };

            for _ in 0..delimiters {
                in_math = !in_math;
            }

            out.push_str(line);
            continue;
        }

        if in_math && starts_markdown_block(trimmed) {
            if out.ends_with('\n') {
                out.pop();
            }
            if !out.ends_with(' ') {
                out.push(' ');
            }
            out.push_str(trimmed);
            out.push('\n');
            continue;
        }

        out.push_str(line);
    }

    out
}

/// A fenced code block's opener: three or more backticks or tildes.
fn opens_fence(trimmed: &str) -> Option<(char, usize)> {
    let marker = trimmed.chars().next()?;
    if !matches!(marker, '`' | '~') {
        return None;
    }

    let length = trimmed.chars().take_while(|c| *c == marker).count();
    (length >= 3).then_some((marker, length))
}

/// Does this line close a fence opened with `marker` repeated `length` times?
fn closes_fence(trimmed: &str, marker: char, length: usize) -> bool {
    let run = trimmed.chars().take_while(|c| *c == marker).count();
    run >= length && trimmed[run..].trim().is_empty()
}

/// Would Markdown read this line as the start of a block?
fn starts_markdown_block(trimmed: &str) -> bool {
    if matches!(trimmed, "=" | "-" | "+" | "*" | ":" | "|") {
        return true;
    }

    if trimmed.starts_with('>')
        || trimmed.starts_with(':')
        || trimmed.starts_with('#')
        || trimmed.starts_with('|')
        || trimmed.starts_with("```")
        || trimmed.starts_with("~~~")
    {
        return true;
    }

    for marker in ["- ", "* ", "+ "] {
        if trimmed.starts_with(marker) {
            return true;
        }
    }

    // An ordered-list marker: digits, then `.` or `)`, then a space or the end.
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 {
        let rest = &trimmed[digits..];
        if let Some(rest) = rest.strip_prefix('.').or_else(|| rest.strip_prefix(')'))
            && (rest.is_empty() || rest.starts_with(' '))
        {
            return true;
        }
    }

    false
}

/// Extract footnote definitions, rendering each of their bodies.
fn collect_footnotes(
    events: &[Event<'_>],
    opts: &Options,
) -> Result<(Vec<bool>, HashMap<String, String>)> {
    let mut skip = vec![false; events.len()];
    let mut bodies = HashMap::new();
    let empty = HashMap::new();
    let mut i = 0;

    while i < events.len() {
        let label = match &events[i] {
            Event::Start(Tag::FootnoteDefinition(label)) => label.to_string(),
            _ => {
                i += 1;
                continue;
            }
        };

        let mut depth = 1;
        let mut j = i + 1;

        while j < events.len() {
            match &events[j] {
                Event::Start(Tag::FootnoteDefinition(_)) => depth += 1,
                Event::End(TagEnd::FootnoteDefinition) => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            j += 1;
        }

        let last = j.min(events.len().saturating_sub(1));
        let inner = &events[i + 1..last];
        let nested_skip = vec![false; inner.len()];
        let mut sub = Writer::new(opts, &empty);
        sub.run(inner, &nested_skip)?;
        bodies.insert(label, sub.finish().trim().to_string());

        for flag in skip.iter_mut().take(last + 1).skip(i) {
            *flag = true;
        }

        i = j + 1;
    }

    Ok((skip, bodies))
}

struct Writer<'o, 'f> {
    opts: &'o Options,
    footnotes: &'f HashMap<String, String>,
    out: String,
    frames: Vec<Frame>,
    /// Text events accumulate here so that constructs which the parser splits
    /// into several events -- `[@key]`, `\ref{...}` -- can be recognized.
    pending: String,
    /// Used to generate unique labels.
    label_counts: HashMap<String, usize>,
    /// Depth of blocks whose content must be ignored.
    skip_depth: usize,
}

impl<'o, 'f> Writer<'o, 'f> {
    fn new(opts: &'o Options, footnotes: &'f HashMap<String, String>) -> Self {
        Writer {
            opts,
            footnotes,
            out: String::new(),
            frames: vec![Frame {
                kind: FrameKind::Root,
            }],
            pending: String::new(),
            label_counts: HashMap::new(),
            skip_depth: 0,
        }
    }

    fn finish(self) -> String {
        let mut text = self.out;
        while text.ends_with("\n\n\n") {
            text.pop();
        }
        text
    }

    // -- inline plumbing ---------------------------------------------------

    fn push_inline(&mut self, item: Inline) {
        if self.skip_depth > 0 {
            return;
        }

        for frame in self.frames.iter_mut().rev() {
            match &mut frame.kind {
                FrameKind::Metadata => return,
                FrameKind::Paragraph { items, .. } => {
                    items.push(item);
                    return;
                }
                FrameKind::Heading { items, plain, .. } => {
                    if let Inline::Text(t) = &item {
                        plain.push_str(t);
                    }
                    items.push(item);
                    return;
                }
                FrameKind::Link { items, .. } => {
                    items.push(item);
                    return;
                }
                FrameKind::Image { alt, .. } => {
                    alt.push(item);
                    return;
                }
                FrameKind::TableRow { current, .. } => {
                    current.push(item);
                    return;
                }
                FrameKind::DefinitionTitle { items } => {
                    items.push(item);
                    return;
                }
                _ => {}
            }
        }

        // No enclosing inline context: start an implicit paragraph.
        self.frames.push(Frame {
            kind: FrameKind::Paragraph {
                items: vec![item],
                implicit: true,
            },
        });
    }

    fn current_items_mut(&mut self) -> Option<&mut Vec<Inline>> {
        for frame in self.frames.iter_mut().rev() {
            if let Some(items) = frame.kind.inline_items_mut() {
                return Some(items);
            }
        }
        None
    }

    /// Attach an attribute block to the preceding image or display equation.
    fn attach_attributes(&mut self, attrs: &Attributes) -> bool {
        let Some(items) = self.current_items_mut() else {
            return false;
        };
        let Some(last) = items.last_mut() else {
            return false;
        };

        match last {
            Inline::Image { attrs: slot, .. } => match slot {
                None => {
                    *slot = Some(attrs.clone());
                    true
                }
                Some(existing)
                    if existing.id.is_none()
                        && (attrs.id.is_some() || attrs.get("caption").is_some()) =>
                {
                    if attrs.id.is_some() {
                        existing.id = attrs.id.clone();
                    }
                    existing.classes.extend(attrs.classes.iter().cloned());
                    existing.key_values.extend(attrs.key_values.iter().cloned());
                    true
                }
                _ => false,
            },
            Inline::Math {
                display: true,
                label,
                ..
            } if label.is_none() => match &attrs.id {
                Some(id) => {
                    *label = Some(id.clone());
                    true
                }
                None => false,
            },
            _ => false,
        }
    }

    /// Push literal source text, converting citations, bare references, and
    /// allow-listed raw TeX commands along the way.
    fn push_text(&mut self, text: &str) {
        let mut rest = text;

        loop {
            let bracket = find_citation_group(rest);
            let bare = syntax::find_bare_reference(rest);
            let raw = if self.opts.raw_tex {
                syntax::find_raw_tex_with(rest, &self.opts.raw_commands)
            } else {
                None
            };

            let bracket_start = bracket.as_ref().map(|b| b.0).unwrap_or(usize::MAX);
            let bare_start = bare.as_ref().map(|b| b.0).unwrap_or(usize::MAX);
            let raw_start = raw.map(|r| r.0).unwrap_or(usize::MAX);

            if bracket_start == usize::MAX && bare_start == usize::MAX && raw_start == usize::MAX {
                if !rest.is_empty() {
                    self.push_inline(Inline::Text(rest.to_string()));
                }
                return;
            }

            if bracket_start <= bare_start && bracket_start <= raw_start {
                let (start, end, items) = bracket.unwrap();
                if start > 0 {
                    self.push_inline(Inline::Text(rest[..start].to_string()));
                }

                self.push_inline(Inline::Verbatim(syntax::render_bracket(
                    &items,
                    self.opts.citations,
                )));
                rest = &rest[end..];
            } else if bare_start <= raw_start {
                let (start, end, reference) = bare.unwrap();
                if start > 0 {
                    self.push_inline(Inline::Text(rest[..start].to_string()));
                }

                self.push_inline(Inline::Verbatim(reference.render()));
                rest = &rest[end..];
            } else {
                let (start, end) = raw.unwrap();
                if start > 0 {
                    self.push_inline(Inline::Text(rest[..start].to_string()));
                }

                let command = &rest[start..end];

                self.push_inline(Inline::Verbatim(command.to_string()));
                rest = &rest[end..];
            }
        }
    }

    // -- rendering ---------------------------------------------------------

    fn render_items(&self, items: &[Inline]) -> String {
        let mut out = String::new();

        for (index, item) in items.iter().enumerate() {
            match item {
                Inline::Text(t) => {
                    // What came before this piece, and what starts the next
                    // one: the character either side of a quote at a piece
                    // boundary is not in `t`.
                    let following = items.get(index + 1).and_then(source_first_char);
                    let preceding = out.chars().next_back();
                    out.push_str(&escape_between(t, preceding, following));
                }
                Inline::Verbatim(v) => out.push_str(v),
                Inline::Image { dest, .. } => {
                    out.push_str(&render_inline_image(dest));
                }
                Inline::Math {
                    body,
                    display: false,
                    ..
                } => {
                    out.push('$');
                    out.push_str(body);
                    out.push('$');
                }
                Inline::Math {
                    body,
                    display: true,
                    label,
                } => match label {
                    Some(label) => {
                        // `\protect\phantomsection` keeps the hyperlink anchor
                        // attached to the equation.
                        out.push_str(&format!(
                            "\\begin{{equation}}\\protect\\phantomsection\\label{{{label}}}{body}\\end{{equation}}"
                        ));
                    }
                    None if self.opts.number_display_math => {
                        out.push_str("\\begin{equation}");
                        out.push_str(body);
                        out.push_str("\\end{equation}");
                    }
                    None => {
                        out.push_str("\\[");
                        out.push_str(body);
                        out.push_str("\\]");
                    }
                },
                Inline::Footnote(body) => {
                    out.push_str("\\footnote{");
                    out.push_str(body);
                    out.push('}');
                }
            }
        }

        out
    }

    /// The separator that should follow a block in the current context.
    fn block_separator(&self) -> &'static str {
        match self.frames.last().map(|f| &f.kind) {
            Some(FrameKind::Item) | Some(FrameKind::DefinitionBody) => "\n",
            _ => "\n\n",
        }
    }

    fn flush_implicit(&mut self) {
        loop {
            let implicit = matches!(
                self.frames.last().map(|f| &f.kind),
                Some(FrameKind::Paragraph { implicit: true, .. })
            );

            if !implicit {
                return;
            }

            let frame = self.frames.pop().unwrap();
            if let FrameKind::Paragraph { items, .. } = frame.kind {
                self.emit_paragraph(&items);
            }
        }
    }

    fn emit_paragraph(&mut self, items: &[Inline]) {
        // A paragraph that contains nothing but an image becomes a figure.
        let meaningful: Vec<&Inline> = items
            .iter()
            .filter(|item| !matches!(item, Inline::Text(t) if t.trim().is_empty()))
            .collect();

        if let [
            Inline::Image {
                dest,
                caption,
                plain_caption,
                attrs,
            },
        ] = meaningful[..]
        {
            self.emit_figure(dest, caption, plain_caption, attrs.as_ref());
            return;
        }

        if meaningful.len() >= 2
            && meaningful
                .iter()
                .all(|item| matches!(item, Inline::Image { .. }))
            && let Some(Inline::Image {
                attrs: Some(group_attrs),
                ..
            }) = meaningful.last()
            && (group_attrs.id.is_some()
                || group_attrs.get("caption").is_some()
                || group_attrs.get("cols").is_some()
                || group_attrs
                    .classes
                    .iter()
                    .any(|c| c == "wide" || c == "grid"))
        {
            self.emit_multi_figure(&meaningful, group_attrs);
            return;
        }

        // A paragraph that looks like raw LaTeX is passed through untouched.
        if self.opts.raw_tex
            && let Some(text) = raw_source(items)
        {
            self.emit_raw_tex(text.trim());
            return;
        }

        let rendered = self.render_items(items);
        if rendered.trim().is_empty() {
            return;
        }

        let separator = self.block_separator();
        self.out.push_str(&rendered);
        self.out.push_str(separator);
    }

    fn emit_raw_tex(&mut self, text: &str) {
        self.out.push_str(text);
        let separator = self.block_separator();
        self.out.push_str(separator);
    }

    fn emit_figure(
        &mut self,
        dest: &str,
        caption: &str,
        plain_caption: &str,
        attrs: Option<&Attributes>,
    ) {
        let label = attrs.and_then(|a| a.id.clone());
        let wide = attrs.is_some_and(|a| a.classes.iter().any(|c| c == "wide"));
        let pos = attrs
            .and_then(|a| a.get("pos"))
            .map(str::trim)
            .filter(|p| !p.is_empty());
        let env = if wide { "figure*" } else { "figure" };
        let placement = match (pos, wide) {
            (Some(p), _) => format!("[{p}]"),
            (None, true) => "[!t]".to_string(),
            (None, false) => String::new(),
        };
        let sized = attrs
            .is_some_and(|attrs| attrs.get("width").is_some() || attrs.get("height").is_some());
        let options = graphic_options(attrs, plain_caption);

        self.out
            .push_str(&format!("\\begin{{{env}}}{placement}\n\\centering\n"));

        // An image with no size of its own is bounded by the text block
        // rather than stretched across it, via the bounding helper macro in the
        // template preamble.
        let image = format!("\\includegraphics{options}{{{}}}", escape_path(dest));
        if sized {
            self.out.push_str(&image);
        } else {
            self.out.push_str(&format!("\\pandocbounded{{{image}}}"));
        }
        self.out.push('\n');

        let caption_override = attrs.and_then(|a| a.get("caption"));
        if let Some(override_text) = caption_override {
            self.out
                .push_str(&format!("\\caption{{{}}}\n", escape(override_text)));
        } else if !plain_caption.trim().is_empty() {
            self.out.push_str(&format!("\\caption{{{caption}}}\n"));
        } else if label.is_some() {
            self.out.push_str("\\caption{}\n");
        }

        if let Some(label) = &label {
            self.out.push_str(&format!("\\label{{{label}}}\n"));
        }

        self.out.push_str(&format!("\\end{{{env}}}\n\n"));
    }

    fn emit_multi_figure(&mut self, panels: &[&Inline], group_attrs: &Attributes) {
        let label = group_attrs.id.clone();
        let wide = group_attrs.classes.iter().any(|c| c == "wide");
        let pos = group_attrs
            .get("pos")
            .map(str::trim)
            .filter(|p| !p.is_empty());
        let env = if wide { "figure*" } else { "figure" };
        let placement = match (pos, wide) {
            (Some(p), _) => format!("[{p}]"),
            (None, _) => "[!t]".to_string(),
        };
        let cols = group_attrs
            .get("cols")
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or_else(|| panels.len().min(2))
            .max(1);
        let col_frac = match cols {
            1 => "1.0".to_string(),
            2 => "0.486".to_string(),
            3 => "0.32".to_string(),
            n => format!("{:.3}", (1.0 - 0.025 * (n - 1) as f64) / n as f64),
        };

        self.out
            .push_str(&format!("\\begin{{{env}}}{placement}\n\\centering\n"));

        for (row_idx, row) in panels.chunks(cols).enumerate() {
            if row_idx > 0 {
                self.out.push_str("\\par\\vspace{6pt}\n");
            }
            for (col_idx, panel) in row.iter().enumerate() {
                if col_idx > 0 {
                    self.out.push_str("\\hfill\n");
                }
                let Inline::Image {
                    dest,
                    caption: sub_caption,
                    plain_caption: sub_plain,
                    attrs: panel_attrs,
                } = panel
                else {
                    continue;
                };

                let is_last = row_idx * cols + col_idx + 1 == panels.len();
                let panel_width_attrs = if is_last {
                    // Only treat `width` / `height` on the last image as panel-level
                    // when explicitly provided; group-level attributes live there too.
                    panel_attrs.as_ref().filter(|a| {
                        a.get("width").is_some()
                            || a.get("height").is_some()
                            || a.get("angle").is_some()
                    })
                } else {
                    panel_attrs.as_ref()
                };

                let mut default_full = Attributes::default();
                default_full
                    .key_values
                    .push(("width".to_string(), Some("100%".to_string())));
                let effective_attrs = panel_width_attrs.unwrap_or(&default_full);
                let options = graphic_options(Some(effective_attrs), sub_plain);

                self.out.push_str(&format!(
                    "\\begin{{minipage}}[b]{{{col_frac}\\linewidth}}\n"
                ));
                self.out.push_str("\\centering\n");
                self.out.push_str(&format!(
                    "\\includegraphics{options}{{{}}}\n",
                    escape_path(dest)
                ));
                if !sub_plain.trim().is_empty() {
                    self.out.push_str(&format!(
                        "\\par\\vspace{{2pt}}{{\\footnotesize\\sffamily\\bfseries {sub_caption}}}\n"
                    ));
                }
                self.out.push_str("\\end{minipage}");
            }
            self.out.push('\n');
        }

        if let Some(group_caption) = group_attrs.get("caption")
            && !group_caption.trim().is_empty()
        {
            self.out
                .push_str(&format!("\\caption{{{}}}\n", escape(group_caption)));
        } else if label.is_some() {
            self.out.push_str("\\caption{}\n");
        }

        if let Some(label) = &label {
            self.out.push_str(&format!("\\label{{{label}}}\n"));
        }

        self.out.push_str(&format!("\\end{{{env}}}\n\n"));
    }

    fn emit_heading(
        &mut self,
        level: HeadingLevel,
        attrs: &Attributes,
        items: &[Inline],
        plain: &str,
    ) {
        // Paper heading ladder: level 1 starts at `\section` and the deepest
        // headings clamp to `\subparagraph`.
        const LADDER: [&str; 5] = [
            "section",
            "subsection",
            "subsubsection",
            "paragraph",
            "subparagraph",
        ];
        let depth = match level {
            HeadingLevel::H1 => 0,
            HeadingLevel::H2 => 1,
            HeadingLevel::H3 => 2,
            HeadingLevel::H4 => 3,
            HeadingLevel::H5 => 4,
            HeadingLevel::H6 => 5,
        };
        let command = LADDER[depth.min(LADDER.len() - 1)];

        let label = match &attrs.id {
            Some(id) => id.clone(),
            None => {
                let base = format!("sec:{}", syntax::slugify(plain));
                self.unique_label(&base)
            }
        };

        let star = if self.opts.number_sections { "" } else { "*" };
        let title = self.render_items(items);

        self.out.push_str(&format!(
            "\\{command}{star}{{{title}}}\\label{{{label}}}\n\n"
        ));
    }

    fn unique_label(&mut self, base: &str) -> String {
        let count = self.label_counts.entry(base.to_string()).or_insert(0);
        *count += 1;

        if *count == 1 {
            base.to_string()
        } else {
            format!("{base}-{}", *count - 1)
        }
    }

    fn emit_code_block(&mut self, info: &str, text: &str) {
        // A raw block such as ```` ```{=latex} ```` is not code: pass raw LaTeX
        // through verbatim and drop raw content meant for another target. The
        // preprocessor emits its `include=`/`lang=` wrappers this way.
        if let Some(format) = raw_block_format(info) {
            if self.opts.raw_tex && matches!(format, "latex" | "tex") {
                self.emit_raw_tex(text.trim_end());
            }
            return;
        }

        let language = info.split_whitespace().next().unwrap_or("");
        let listing = self.opts.listings_language(language);

        match (language.is_empty(), listing) {
            (false, Some(name)) => {
                self.out
                    .push_str(&format!("\\begin{{lstlisting}}[language={name}]\n"));
            }
            (false, None) => {
                self.out.push_str(&format!(
                    "% Code block language {language:?} is not known to the listings package;\n\
                     % set one with \\lstset{{language=...}} if you want highlighting.\n"
                ));
                self.out.push_str("\\begin{lstlisting}\n");
            }
            (true, _) => self.out.push_str("\\begin{lstlisting}\n"),
        }

        self.out.push_str(text);
        if !text.ends_with('\n') {
            self.out.push('\n');
        }
        self.out.push_str("\\end{lstlisting}\n\n");
    }

    fn emit_table_row(&mut self, cells: &[Vec<Inline>]) {
        let rendered: Vec<String> = cells.iter().map(|c| self.render_items(c)).collect();
        self.out.push_str(&rendered.join(" & "));
        self.out.push_str(" \\\\\n");
    }

    /// File a completed table row under the header or the body.
    fn finish_table_row(&mut self, frame: Option<Frame>, header: bool) {
        let Some(Frame {
            kind: FrameKind::TableRow { cells, current, .. },
        }) = frame
        else {
            return;
        };

        let mut cells = cells;
        if !current.is_empty() {
            cells.push(current);
        }

        for frame in self.frames.iter_mut().rev() {
            if let FrameKind::Table { head, body, .. } = &mut frame.kind {
                if header {
                    head.push(cells);
                } else {
                    body.push(cells);
                }
                break;
            }
        }
    }

    // -- main loop ---------------------------------------------------------

    fn run(&mut self, events: &[Event<'_>], skip: &[bool]) -> Result<()> {
        let mut i = 0;

        while i < events.len() {
            if skip[i] {
                i += 1;
                continue;
            }

            // Text is buffered so that constructs the parser splits into
            // several events -- `[@key]`, `\ref{...}` -- can be recognized.
            // Soft breaks are buffered too, since a citation may be wrapped
            // across two source lines.
            if !matches!(&events[i], Event::Text(_) | Event::SoftBreak) {
                self.flush_pending_text();
            }

            match &events[i] {
                Event::Start(tag) => {
                    i = self.handle_start(events, i, tag)?;
                }
                Event::End(tag) => {
                    i = self.handle_end(events, i, *tag)?;
                }
                Event::Text(text) => {
                    if self.push_block_text(text) {
                        // Text inside a code or HTML block goes straight out.
                    } else {
                        self.pending.push_str(text);
                    }
                    i += 1;
                }
                Event::Code(code) => {
                    if syntax::raw_command_open_with(&self.pending, &self.opts.raw_commands) {
                        // Inside a raw command's argument, so its source, not
                        // its typeset form.
                        self.pending.push('`');
                        self.pending.push_str(code);
                        self.pending.push('`');
                        i += 1;
                    } else if let Some(rest) = events
                        .get(i + 1)
                        .and_then(|event| raw_inline_marker(event, self.opts.raw_tex))
                    {
                        // Inline raw attribute: `` `\'{e}`{=latex} `` is LaTeX
                        // to pass through verbatim rather than code to escape.
                        self.push_inline(Inline::Verbatim(code.to_string()));
                        self.pending.push_str(rest);
                        i += 2;
                    } else {
                        self.push_inline(Inline::Verbatim(format!(
                            "\\texttt{{{}}}",
                            super::latex::escape_code(code)
                        )));
                        i += 1;
                    }
                }
                Event::InlineMath(body) => {
                    if syntax::raw_command_open_with(&self.pending, &self.opts.raw_commands) {
                        self.pending.push('$');
                        self.pending.push_str(body);
                        self.pending.push('$');
                    } else {
                        self.push_inline(Inline::Math {
                            body: body.to_string(),
                            display: false,
                            label: None,
                        });
                    }
                    i += 1;
                }
                Event::DisplayMath(body) => {
                    self.push_inline(Inline::Math {
                        body: body.to_string(),
                        display: true,
                        label: None,
                    });
                    i += 1;
                }
                Event::Html(_) | Event::InlineHtml(_) => {
                    i += 1;
                }
                Event::FootnoteReference(label) => {
                    if let Some(body) = self.footnotes.get(label.as_ref()) {
                        self.push_inline(Inline::Footnote(body.clone()));
                    }
                    i += 1;
                }
                Event::SoftBreak => {
                    self.pending.push(' ');
                    i += 1;
                }
                Event::HardBreak => {
                    self.push_inline(Inline::Verbatim("\\\\\n".to_string()));
                    i += 1;
                }
                Event::Rule => {
                    self.flush_implicit();
                    // A centered, half-width horizontal rule.
                    self.out
                        .push_str("\\begin{center}\\rule{0.5\\linewidth}{0.5pt}\\end{center}\n\n");
                    i += 1;
                }
                Event::TaskListMarker(_) => {
                    i += 1;
                }
            }
        }

        self.flush_pending_text();
        self.flush_implicit();
        Ok(())
    }

    /// Send the accumulated text events through the text handler.
    fn flush_pending_text(&mut self) {
        // An unfinished raw command keeps the buffer: its argument is arriving
        // in the events that follow, and escaping half of it corrupts it.
        if self.pending.is_empty()
            || syntax::raw_command_open_with(&self.pending, &self.opts.raw_commands)
        {
            return;
        }

        let text = std::mem::take(&mut self.pending);
        self.handle_text(&text);
    }

    /// Append text to an enclosing code or HTML block, if there is one.
    fn push_block_text(&mut self, text: &str) -> bool {
        for frame in self.frames.iter_mut().rev() {
            match &mut frame.kind {
                FrameKind::CodeBlock { text: buf, .. } | FrameKind::HtmlBlock { text: buf } => {
                    buf.push_str(text);
                    return true;
                }
                _ => {}
            }
        }

        false
    }

    fn handle_text(&mut self, text: &str) {
        if (text.starts_with('{') || text.starts_with(char::is_whitespace))
            && let Some((attrs, used)) = Attributes::parse_prefix(text)
            && self.attach_attributes(&attrs)
        {
            let rest = &text[used..];
            if !rest.is_empty() {
                self.handle_text(rest);
            }
            return;
        }

        self.push_text(text);
    }

    fn handle_start(&mut self, events: &[Event<'_>], i: usize, tag: &Tag<'_>) -> Result<usize> {
        match tag {
            Tag::Paragraph => {
                self.flush_implicit();
                self.frames.push(Frame {
                    kind: FrameKind::Paragraph {
                        items: Vec::new(),
                        implicit: false,
                    },
                });
                Ok(i + 1)
            }
            Tag::Heading {
                level,
                id,
                classes,
                attrs,
            } => {
                self.flush_implicit();
                let attributes = Attributes {
                    id: id.as_ref().map(|s| s.to_string()),
                    classes: classes.iter().map(|c| c.to_string()).collect(),
                    key_values: attrs
                        .iter()
                        .map(|(k, v)| (k.to_string(), v.as_ref().map(|s| s.to_string())))
                        .collect(),
                    title: None,
                };
                self.frames.push(Frame {
                    kind: FrameKind::Heading {
                        level: *level,
                        attrs: attributes,
                        items: Vec::new(),
                        plain: String::new(),
                    },
                });
                Ok(i + 1)
            }
            Tag::BlockQuote(kind) => {
                self.flush_implicit();
                self.out.push_str("\\begin{quote}\n");
                if let Some(label) = kind.and_then(alert_label) {
                    self.out.push_str(&format!("\\textbf{{{label}:}} "));
                }
                self.frames.push(Frame {
                    kind: FrameKind::Quote,
                });
                Ok(i + 1)
            }
            Tag::CodeBlock(kind) => {
                self.flush_implicit();
                let info = match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(info) => info.to_string(),
                    pulldown_cmark::CodeBlockKind::Indented => String::new(),
                };
                self.frames.push(Frame {
                    kind: FrameKind::CodeBlock {
                        info,
                        text: String::new(),
                    },
                });
                Ok(i + 1)
            }
            Tag::HtmlBlock => {
                self.flush_implicit();
                self.frames.push(Frame {
                    kind: FrameKind::HtmlBlock {
                        text: String::new(),
                    },
                });
                Ok(i + 1)
            }
            Tag::List(start) => {
                self.flush_implicit();
                let ordered = start.is_some();
                let tight = list_is_tight(events, i);

                if ordered {
                    self.out.push_str("\\begin{enumerate}\n");
                    // Name the ordered list label format and mark tight lists so
                    // list spacing stays consistent.
                    let depth = self
                        .frames
                        .iter()
                        .filter(|f| matches!(f.kind, FrameKind::List { .. }))
                        .count();
                    if let Some(counter) = ["enumi", "enumii", "enumiii", "enumiv"].get(depth) {
                        self.out.push_str(&format!(
                            "\\def\\label{counter}{{\\arabic{{{counter}}}.}}\n"
                        ));
                    }
                    if tight {
                        self.out.push_str("\\tightlist\n");
                    }
                    if let Some(n) = start
                        && *n > 1
                    {
                        let depth = self
                            .frames
                            .iter()
                            .filter(|f| matches!(f.kind, FrameKind::List { .. }))
                            .count();
                        if let Some(counter) = ["enumi", "enumii", "enumiii", "enumiv"].get(depth) {
                            self.out
                                .push_str(&format!("\\setcounter{{{counter}}}{{{}}}\n", n - 1));
                        }
                    }
                } else {
                    self.out.push_str("\\begin{itemize}\n");
                    if tight {
                        self.out.push_str("\\tightlist\n");
                    }
                }

                self.frames.push(Frame {
                    kind: FrameKind::List { ordered },
                });
                Ok(i + 1)
            }
            Tag::Item => {
                self.flush_implicit();

                let mut next = i + 1;
                let mut marker = "\\item ".to_string();

                if let Some(Event::TaskListMarker(checked)) = events.get(next) {
                    marker = if *checked {
                        "\\item[$\\boxtimes$] ".to_string()
                    } else {
                        "\\item[$\\square$] ".to_string()
                    };
                    next += 1;
                }

                self.out.push_str(&marker);
                self.frames.push(Frame {
                    kind: FrameKind::Item,
                });
                Ok(next)
            }
            Tag::FootnoteDefinition(_) => Ok(i + 1),
            Tag::Table(aligns) => {
                self.flush_implicit();
                self.frames.push(Frame {
                    kind: FrameKind::Table {
                        aligns: aligns.clone(),
                        head: Vec::new(),
                        body: Vec::new(),
                    },
                });
                Ok(i + 1)
            }
            Tag::TableHead => {
                // `TableHead` holds its cells directly, without a `TableRow`.
                self.frames.push(Frame {
                    kind: FrameKind::TableRow {
                        cells: Vec::new(),
                        current: Vec::new(),
                    },
                });
                Ok(i + 1)
            }
            Tag::TableRow => {
                self.frames.push(Frame {
                    kind: FrameKind::TableRow {
                        cells: Vec::new(),
                        current: Vec::new(),
                    },
                });
                Ok(i + 1)
            }
            Tag::TableCell => Ok(i + 1),
            Tag::Emphasis => {
                self.push_inline(Inline::Verbatim("\\emph{".to_string()));
                Ok(i + 1)
            }
            Tag::Strong => {
                self.push_inline(Inline::Verbatim("\\textbf{".to_string()));
                Ok(i + 1)
            }
            Tag::Strikethrough => {
                self.push_inline(Inline::Verbatim("\\sout{".to_string()));
                Ok(i + 1)
            }
            Tag::Superscript => {
                self.push_inline(Inline::Verbatim("\\textsuperscript{".to_string()));
                Ok(i + 1)
            }
            Tag::Subscript => {
                self.push_inline(Inline::Verbatim("\\textsubscript{".to_string()));
                Ok(i + 1)
            }
            Tag::Link { dest_url, .. } => {
                self.frames.push(Frame {
                    kind: FrameKind::Link {
                        dest: dest_url.to_string(),
                        items: Vec::new(),
                    },
                });
                Ok(i + 1)
            }
            Tag::Image { dest_url, .. } => {
                self.frames.push(Frame {
                    kind: FrameKind::Image {
                        dest: dest_url.to_string(),
                        alt: Vec::new(),
                    },
                });
                Ok(i + 1)
            }
            Tag::DefinitionList => {
                self.flush_implicit();
                self.out.push_str("\\begin{description}\n");
                self.frames.push(Frame {
                    kind: FrameKind::DefinitionList,
                });
                Ok(i + 1)
            }
            Tag::DefinitionListTitle => {
                self.frames.push(Frame {
                    kind: FrameKind::DefinitionTitle { items: Vec::new() },
                });
                Ok(i + 1)
            }
            Tag::DefinitionListDefinition => {
                self.flush_implicit();
                self.frames.push(Frame {
                    kind: FrameKind::DefinitionBody,
                });
                Ok(i + 1)
            }
            Tag::MetadataBlock(_) => {
                self.skip_depth += 1;
                self.frames.push(Frame {
                    kind: FrameKind::Metadata,
                });
                Ok(i + 1)
            }
        }
    }

    fn handle_end(&mut self, events: &[Event<'_>], i: usize, tag: TagEnd) -> Result<usize> {
        match tag {
            TagEnd::Paragraph => {
                let frame = self.frames.pop();
                if let Some(Frame {
                    kind: FrameKind::Paragraph { items, .. },
                }) = frame
                {
                    self.emit_paragraph(&items);
                }
                Ok(i + 1)
            }
            TagEnd::Heading(_) => {
                let frame = self.frames.pop();
                if let Some(Frame {
                    kind:
                        FrameKind::Heading {
                            level,
                            attrs,
                            items,
                            plain,
                        },
                }) = frame
                {
                    self.emit_heading(level, &attrs, &items, &plain);
                }
                Ok(i + 1)
            }
            TagEnd::BlockQuote(_) => {
                self.flush_implicit();
                self.frames.pop();
                self.out.push_str("\\end{quote}\n\n");
                Ok(i + 1)
            }
            TagEnd::CodeBlock => {
                let frame = self.frames.pop();
                if let Some(Frame {
                    kind: FrameKind::CodeBlock { info, text },
                }) = frame
                {
                    self.emit_code_block(&info, &text);
                }
                Ok(i + 1)
            }
            TagEnd::HtmlBlock => {
                let frame = self.frames.pop();
                if let Some(Frame {
                    kind: FrameKind::HtmlBlock { text },
                }) = frame
                {
                    let trimmed = text.trim();
                    if self.opts.raw_tex && is_raw_tex(trimmed) {
                        self.emit_raw_tex(trimmed);
                    }
                }
                Ok(i + 1)
            }
            TagEnd::List(_) => {
                self.flush_implicit();
                let frame = self.frames.pop();
                let ordered = matches!(
                    frame.map(|f| f.kind),
                    Some(FrameKind::List { ordered: true })
                );
                self.out.push_str(if ordered {
                    "\\end{enumerate}\n\n"
                } else {
                    "\\end{itemize}\n\n"
                });
                Ok(i + 1)
            }
            TagEnd::Item => {
                self.flush_implicit();
                self.frames.pop();
                if !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
                Ok(i + 1)
            }
            TagEnd::FootnoteDefinition => Ok(i + 1),
            TagEnd::Table => {
                self.flush_implicit();
                let frame = self.frames.pop();

                let (aligns, head, body) = match frame {
                    Some(Frame {
                        kind:
                            FrameKind::Table {
                                aligns, head, body, ..
                            },
                    }) => (aligns, head, body),
                    _ => (Vec::new(), Vec::new(), Vec::new()),
                };

                // A paragraph that follows the table and starts with `:` or
                // `Table:` is a table caption.
                let mut next = i + 1;
                let mut caption: Option<(String, Option<Attributes>)> = None;

                if let Some(Event::Start(Tag::Paragraph)) = events.get(next)
                    && let Some((text, end)) = paragraph_text(events, next)
                    && let Some(rest) = caption_prefix(&text)
                {
                    caption = Some(split_caption_attributes(rest));
                    next = end + 1;
                }

                self.out.push_str(&format!(
                    "\\begin{{longtable}}{{{}}}\n",
                    align_spec(&aligns)
                ));

                if let Some((text, attrs)) = &caption {
                    self.out.push_str(&format!("\\caption{{{text}}}\n"));
                    if let Some(id) = attrs.as_ref().and_then(|a| a.id.clone()) {
                        self.out.push_str(&format!("\\label{{{id}}}\n"));
                    }
                    self.out.push_str("\\\\\n");
                }

                if !head.is_empty() {
                    self.out.push_str("\\toprule\n");
                    for row in &head {
                        self.emit_table_row(row);
                    }
                    self.out.push_str("\\midrule\n\\endhead\n");
                }

                for row in &body {
                    self.emit_table_row(row);
                }

                self.out.push_str("\\bottomrule\n\\end{longtable}\n\n");
                Ok(next)
            }
            TagEnd::TableHead => {
                let frame = self.frames.pop();
                self.finish_table_row(frame, true);
                Ok(i + 1)
            }
            TagEnd::TableRow => {
                let frame = self.frames.pop();
                self.finish_table_row(frame, false);
                Ok(i + 1)
            }
            TagEnd::TableCell => {
                for frame in self.frames.iter_mut().rev() {
                    if let FrameKind::TableRow { cells, current, .. } = &mut frame.kind {
                        cells.push(std::mem::take(current));
                        break;
                    }
                }
                Ok(i + 1)
            }
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Superscript
            | TagEnd::Subscript => {
                self.push_inline(Inline::Verbatim("}".to_string()));
                Ok(i + 1)
            }
            TagEnd::Link => {
                let frame = self.frames.pop();
                if let Some(Frame {
                    kind: FrameKind::Link { dest, items },
                }) = frame
                {
                    let text = self.render_items(&items);
                    self.push_inline(Inline::Verbatim(render_link(&dest, &text)));
                }
                Ok(i + 1)
            }
            TagEnd::Image => {
                let frame = self.frames.pop();
                if let Some(Frame {
                    kind: FrameKind::Image { dest, alt },
                }) = frame
                {
                    let caption = self.render_items(&alt);
                    let plain = plain_text(&alt);
                    self.push_inline(Inline::Image {
                        dest,
                        caption,
                        plain_caption: plain,
                        attrs: None,
                    });
                }
                Ok(i + 1)
            }
            TagEnd::DefinitionList => {
                self.flush_implicit();
                self.frames.pop();
                self.out.push_str("\\end{description}\n\n");
                Ok(i + 1)
            }
            TagEnd::DefinitionListTitle => {
                let frame = self.frames.pop();
                if let Some(Frame {
                    kind: FrameKind::DefinitionTitle { items },
                }) = frame
                {
                    let rendered = self.render_items(&items);
                    self.out.push_str(&format!("\\item[{rendered}] "));
                }
                Ok(i + 1)
            }
            TagEnd::DefinitionListDefinition => {
                self.flush_implicit();
                self.frames.pop();
                if !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
                Ok(i + 1)
            }
            TagEnd::MetadataBlock(_) => {
                self.skip_depth = self.skip_depth.saturating_sub(1);
                self.frames.pop();
                Ok(i + 1)
            }
        }
    }
}

/// The bold label used for GitHub-style alert block quotes.
fn alert_label(kind: BlockQuoteKind) -> Option<&'static str> {
    match kind {
        BlockQuoteKind::Note => Some("Note"),
        BlockQuoteKind::Tip => Some("Tip"),
        BlockQuoteKind::Important => Some("Important"),
        BlockQuoteKind::Warning => Some("Warning"),
        BlockQuoteKind::Caution => Some("Caution"),
    }
}

/// Reconstruct the raw LaTeX source of an inline run, if it begins with a
/// raw-LaTeX construct.
///
/// This is what makes hand-written LaTeX environments work: the fenced-div
/// preprocessor emits `\begin{theorem}[Title]\label{...}` as a paragraph, and
/// that paragraph is passed through to the output verbatim. Emphasis and other
/// inline markup that got in the way of the plain-text reading is fine, since
/// the LaTeX we generate for it is valid inside a LaTeX argument too.
fn raw_source(items: &[Inline]) -> Option<String> {
    let first = items
        .iter()
        .find(|item| !matches!(item, Inline::Text(t) if t.trim().is_empty()))?;

    match first {
        Inline::Text(t) if is_raw_tex(t.trim_start()) => {}
        _ => return None,
    }

    let mut out = String::new();

    for item in items {
        match item {
            Inline::Text(t) => out.push_str(t),
            Inline::Verbatim(v) => out.push_str(v),
            _ => return None,
        }
    }

    Some(out)
}

/// The plain-text content of an inline run, for a figure's `alt` key.
///
/// Mathematics contributes its TeX source and anything already rendered keeps
/// what it says, because this is what a reader gets who cannot see the figure.
/// Taking only `Inline::Text` used to lose the mathematics from every caption
/// that had any -- `distance $\sqrt{3}$ from` became `distance from` -- which
/// is common in technical figures.
fn plain_text(items: &[Inline]) -> String {
    let mut out = String::new();

    for item in items {
        match item {
            Inline::Text(text) => out.push_str(text),
            Inline::Verbatim(rendered) => out.push_str(rendered),
            Inline::Math { body, .. } => out.push_str(body),
            _ => {}
        }
    }

    out
}

/// Does this chunk of text look like a raw LaTeX block?
fn is_raw_tex(text: &str) -> bool {
    if !text.starts_with('\\') {
        return false;
    }

    let mut chars = text.chars();
    chars.next();

    matches!(
        chars.next(),
        Some(c) if c.is_ascii_alphabetic() || matches!(c, '@' | '[' | ']' | '(' | ')')
    )
}

/// The format named by a raw block's info string, e.g. `latex` for
/// ```` ```{=latex} ````. Returns `None` for an ordinary code block.
fn raw_block_format(info: &str) -> Option<&str> {
    let info = info.trim();
    let inner = info
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or(info);

    inner.strip_prefix('=').map(str::trim)
}

/// The rest of a Text event that is an inline raw attribute marker.
///
/// A code span followed by `{=latex}` (or `{=tex}`) is raw LaTeX, not a code
/// span: the marker says which writer the content is for, exactly as it does
/// on a fenced block. Returns what follows the marker, and nothing when the
/// event is not one, or when the project has turned raw TeX off.
fn raw_inline_marker<'a>(event: &'a Event<'_>, raw_tex: bool) -> Option<&'a str> {
    if !raw_tex {
        return None;
    }

    let Event::Text(text) = event else {
        return None;
    };

    let rest = text.strip_prefix("{=")?;
    let close = rest.find('}')?;
    if !matches!(rest[..close].trim(), "latex" | "tex") {
        return None;
    }

    Some(&rest[close + 1..])
}

/// The theorem-like environments a template is expected to declare.
///
/// Recording them is all this crate does: the declared preamble is the
/// document template's business, not the body renderer's.
/// Find a bracketed citation group in `text`.
fn find_citation_group(text: &str) -> Option<(usize, usize, Vec<syntax::BracketItem>)> {
    let mut search = 0;

    while let Some(open_rel) = text[search..].find('[') {
        let open = search + open_rel;

        let close_rel = text[open..].find(']')?;
        let close = open + close_rel;
        let inner = &text[open + 1..close];

        if let Some(items) = syntax::parse_bracket(inner) {
            return Some((open, close + 1, items));
        }

        search = open + 1;
    }

    None
}

/// The concatenated text of the paragraph starting at `start`, and the index
/// of its closing event.
fn paragraph_text(events: &[Event<'_>], start: usize) -> Option<(String, usize)> {
    let mut text = String::new();
    let mut i = start + 1;

    while i < events.len() {
        match &events[i] {
            Event::End(TagEnd::Paragraph) => return Some((text, i)),
            Event::Text(t) => text.push_str(t),
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            _ => return None,
        }

        i += 1;
    }

    None
}

/// Recognize the `: caption` / `Table: caption` convention.
fn caption_prefix(text: &str) -> Option<&str> {
    let trimmed = text.trim_start();

    if let Some(rest) = trimmed.strip_prefix(':') {
        return Some(rest.trim_start());
    }

    for prefix in ["Table:", "table:", "Table.", "table."] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return Some(rest.trim_start());
        }
    }

    None
}

/// Split a table caption into its text and any trailing attribute block.
fn split_caption_attributes(text: &str) -> (String, Option<Attributes>) {
    let text = text.trim();

    if text.ends_with('}')
        && let Some(open) = text.rfind('{')
        && let Some((attrs, used)) = Attributes::parse_prefix(&text[open..])
        && used == text.len() - open
    {
        return (text[..open].trim().to_string(), Some(attrs));
    }

    (text.to_string(), None)
}

/// Render a link.
fn render_link(dest: &str, text: &str) -> String {
    if let Some(label) = dest.strip_prefix('#') {
        // An internal cross-reference.
        if text.trim().is_empty() {
            return format!("{}{{{label}}}", syntax::ref_command(label));
        }

        return format!("\\hyperref[{label}]{{{text}}}");
    }

    if text.is_empty() {
        format!("\\url{{{}}}", escape_url(dest))
    } else {
        format!("\\href{{{}}}{{{text}}}", escape_url(dest))
    }
}

/// The LaTeX code for an image used inline rather than as a figure.
fn render_inline_image(dest: &str) -> String {
    format!("\\includegraphics{{{}}}", escape_path(dest))
}

/// The first character of a run, as the source wrote it.
///
/// Only the classification matters, because a quote decides by whether what
/// follows is a space. A run of another kind still counts as *something*, since
/// Is the list that opens at `events[i]` a tight one?
///
/// Emit `\tightlist` between the items of a tight list, and drop the
/// spacing of the loose one. A list is tight when none of its own items wraps
/// its content in a paragraph; a nested list's paragraphs belong to that list,
/// not to this one, so the scan counts nesting.
fn list_is_tight(events: &[Event<'_>], i: usize) -> bool {
    let mut depth = 0usize;

    for event in &events[i..] {
        match event {
            Event::Start(Tag::List(_)) => depth += 1,
            Event::End(TagEnd::List(_)) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            Event::Start(Tag::Paragraph) if depth == 1 => return false,
            _ => {}
        }
    }

    true
}

/// runs are rendered whole rather than from their source.
fn source_first_char(item: &Inline) -> Option<char> {
    match item {
        Inline::Text(text) => text.chars().next(),
        Inline::Verbatim(_) => Some('\\'),
        Inline::Math { .. } => Some('$'),
        Inline::Image { .. } => Some('!'),
        _ => None,
    }
}

/// The `\includegraphics` options implied by an attribute block.
///
/// Layout-preserving image sizing rules: a width without a height is bounded by
/// the text height, and a height without a width is bounded by the line width,
/// so that a tall figure cannot overflow the page and a wide one cannot overflow
/// the margin.
fn graphic_options(attrs: Option<&Attributes>, caption: &str) -> String {
    let width = attrs
        .and_then(|attrs| attrs.get("width"))
        .map(|value| format!("width={}", dimension(value, "\\linewidth")));
    let height = attrs
        .and_then(|attrs| attrs.get("height"))
        .map(|value| format!("height={}", dimension(value, "\\textheight")));

    let mut parts = vec![match (width, height) {
        (Some(width), Some(height)) => format!("{width},{height}"),
        (Some(width), None) => format!("{width},height=\\textheight"),
        (None, Some(height)) => format!("width=\\linewidth,{height}"),
        // Neither: leave the image its own size and let the caller bound it.
        (None, None) => String::new(),
    }];

    if let Some(angle) = attrs.and_then(|attrs| attrs.get("angle")) {
        parts.push(format!("angle={angle}"));
    }

    parts.push("keepaspectratio".to_string());

    // Store the caption as the image's alternative text.
    if !caption.trim().is_empty() {
        parts.push(format!("alt={{{}}}", escape(caption)));
    }

    let joined = parts
        .iter()
        .filter(|part| !part.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(",");

    format!("[{joined}]")
}

/// Convert an image dimension into LaTeX syntax.
///
/// `px` is not a LaTeX unit, so it is converted to inches at 96 dpi; a bare
/// fraction is a multiple of the text block.
fn dimension(value: &str, base: &str) -> String {
    let value = value.trim();

    if let Some(percent) = value.strip_suffix('%')
        && let Ok(number) = percent.trim().parse::<f64>()
    {
        return format!("{}{base}", number / 100.0);
    }

    if let Some(pixels) = value.strip_suffix("px")
        && let Ok(number) = pixels.trim().parse::<f64>()
    {
        let mut inches = format!("{:.5}", number / 96.0);
        while inches.ends_with('0') {
            inches.pop();
        }
        if inches.ends_with('.') {
            inches.pop();
        }
        return format!("{inches}in");
    }

    if let Ok(number) = value.parse::<f64>() {
        if number <= 1.0 {
            return format!("{number}{base}");
        }
        return format!("{number}pt");
    }

    value.to_string()
}

/// The `longtable` column specification for a set of alignments.
fn align_spec(aligns: &[Alignment]) -> String {
    aligns
        .iter()
        .map(|a| match a {
            Alignment::None | Alignment::Left => 'l',
            Alignment::Center => 'c',
            Alignment::Right => 'r',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert(markdown: &str) -> String {
        let opts = Options::default();
        render_body(markdown, &opts).unwrap()
    }

    fn convert_with(options: Options, markdown: &str) -> String {
        render_body(markdown, &options).unwrap()
    }

    #[test]
    fn headings_follow_the_section_ladder_and_clamp_at_subparagraph() {
        let out = convert("# One\n\n## Two\n\n### Three\n\n###### Six\n");

        assert!(out.contains("\\section{One}"), "{out}");
        assert!(out.contains("\\subsection{Two}"), "{out}");
        assert!(out.contains("\\subsubsection{Three}"), "{out}");
        // The ladder runs out at subparagraph rather than inventing commands.
        assert!(out.contains("\\subparagraph{Six}"), "{out}");
    }

    #[test]
    fn display_mathematics_is_numbered_only_when_asked() {
        let markdown = "$$\na = b\n$$\n";

        let plain = convert(markdown);
        assert!(plain.contains("\\["), "{plain}");
        assert!(!plain.contains("equation"), "{plain}");

        let numbered = convert_with(
            Options {
                number_display_math: true,
                ..Default::default()
            },
            markdown,
        );
        assert!(numbered.contains("\\begin{equation}"), "{numbered}");
    }

    #[test]
    fn a_raw_command_whose_argument_contains_math_survives() {
        // Inline mathematics splits the text into separate events, so a scan
        // that only sees one event cannot find the closing brace. The command
        // then loses its argument to escaping and to smart punctuation.
        let out = convert(r#"He wrote "\emph{an aside with $x$ and $y$ [...] here}" today."#);

        assert!(out.contains(r"\emph{an aside with"), "{out}");
        assert!(!out.contains(r"\emph\{"), "the braces were escaped: {out}");
        assert!(!out.contains(r"\ldots"), "the dots were smartened: {out}");
    }

    #[test]
    fn a_quote_at_the_end_of_a_run_sees_what_follows_it() {
        // The quote is the last character of its event, and what follows is a
        // raw command. Deciding within the event alone makes it a closing
        // quote, when the character after it is not a space at all.
        let out = convert(r#"wrote "\emph{an aside}" here"#);

        assert!(out.contains(r#"``\emph{an aside}''"#), "{out}");
    }

    #[test]
    fn a_tight_list_is_marked_and_a_loose_one_is_not() {
        let tight = convert("- one\n- two\n");
        assert!(tight.contains("\\begin{itemize}\n\\tightlist\n"), "{tight}");

        // A blank line between the items makes the list loose.
        let loose = convert("- one\n\n- two\n");
        assert!(!loose.contains("\\tightlist"), "{loose}");
    }

    #[test]
    fn an_ordered_list_names_its_label_format() {
        let out = convert("1. one\n2. two\n");
        assert!(out.contains("\\def\\labelenumi{\\arabic{enumi}.}"), "{out}");
    }

    #[test]
    fn converts_a_paragraph() {
        assert_eq!(convert("Hello, *world*!\n"), "Hello, \\emph{world}!\n\n");
    }

    #[test]
    fn converts_headings_with_automatic_labels() {
        let out = convert("# Introduction\n");
        assert!(out.contains("\\section{Introduction}\\label{sec:introduction}"));
    }

    #[test]
    fn honors_explicit_heading_labels() {
        let out = convert("# Introduction {#sec:intro}\n");
        assert!(out.contains("\\label{sec:intro}"));
    }

    #[test]
    fn makes_repeated_labels_unique() {
        let out = convert("# Same\n\n# Same\n");
        assert!(out.contains("\\label{sec:same}"));
        assert!(out.contains("\\label{sec:same-1}"));
    }

    #[test]
    fn converts_math() {
        assert!(
            convert("Inline $a^2$ math.\n").contains("Inline $a^2$ math."),
            "inline math is passed through"
        );
        assert!(convert("$$a^2$$\n").contains("\\[a^2\\]"));
    }

    #[test]
    fn labels_display_equations() {
        let out = convert("$$e = mc^2$$ {#eq:energy}\n");
        assert!(
            out.contains(
                "\\begin{equation}\\protect\\phantomsection\\label{eq:energy}e = mc^2\\end{equation}"
            ),
            "{out}"
        );
        // Without a space before the attribute block.
        let out = convert("$$e = mc^2$${#eq:energy}\n");
        assert!(out.contains("\\label{eq:energy}"), "{out}");
    }

    #[test]
    fn a_display_equation_without_a_label_is_unchanged() {
        assert!(convert("$$a^2$$\n").contains("\\[a^2\\]"));
    }

    #[test]
    fn a_lone_equals_inside_display_math_keeps_the_span() {
        let out = convert("Prose\n$$\nA\n=\nB\n$$\nAfter\n");
        assert!(out.contains("\\["), "{out}");
        assert!(out.contains("A ="), "{out}");
        assert!(!out.contains("\\textbackslash"), "{out}");

        let out = convert("Prose\n$$\nA\n=\nB\n$${#eq:joined}\n");
        assert!(out.contains("\\label{eq:joined}"), "{out}");
    }

    #[test]
    fn block_starts_inside_display_math_do_not_break_it() {
        // A `-` bullet and a `+` continuation both look like block starts.
        let out = convert("Prose\n$$\nA = x\n- y\n+ z\n$$\nAfter\n");
        assert!(out.contains("\\["), "{out}");
        assert!(!out.contains("itemize"), "{out}");

        // A definition-list marker (`:=`) does too.
        let out = convert("Prose\n$$\nA\n:=\nB\n$$\nAfter\n");
        assert!(out.contains("\\["), "{out}");
        assert!(!out.contains("description"), "{out}");

        // A closer that sits at the end of a content line.
        let out = convert("Prose\n$$\nA = x\nB = y$$\nAfter\n");
        assert!(out.contains("\\["), "{out}");
        assert!(!out.contains("\\textbackslash"), "{out}");
        assert!(!out.contains("itemize"), "{out}");
    }

    #[test]
    fn a_fenced_code_block_is_not_rewritten() {
        let out = convert("```\n$$\nA\n=\nB\n$$\n```\n");
        assert!(out.contains("$$\nA\n=\nB\n$$"), "{out}");
    }

    #[test]
    fn a_thematic_break_is_a_centered_half_width_rule() {
        // Draw a half-width centered rule for horizontal dividers.
        let out = convert(
            "above

---

below
",
        );
        assert!(
            out.contains("\\begin{center}\\rule{0.5\\linewidth}{0.5pt}\\end{center}"),
            "{out}"
        );
    }

    #[test]
    fn an_inline_raw_latex_span_is_emitted_raw() {
        // Inline raw attribute for accents inside a word: `\'{e}`{=latex} -> \'{e}.
        let out = convert("Lam`\\'{e}`{=latex}'s first parameter\n");
        assert!(out.contains("Lam\\'{e}'s first parameter"), "{out}");
        assert!(
            !out.contains("=latex"),
            "the marker must not reach the page: {out}"
        );
        assert!(
            !out.contains("texttt"),
            "the source is LaTeX, not code: {out}"
        );
    }

    #[test]
    fn a_closing_quote_after_mathematics_closes() {
        // After inline math, `"` before punctuation must close (`''`) rather than open.
        let out = convert("because \"$k$\", noting the condition\n");
        assert!(out.contains("``$k$''"), "{out}");
    }

    #[test]
    fn converts_bare_references() {
        let out = convert("See @fig:plot and @Eq:energy.\n");
        assert!(out.contains("\\cref{fig:plot}"), "{out}");
        assert!(out.contains("\\Cref{eq:energy}"), "{out}");
    }

    #[test]
    fn a_bare_reference_is_not_touched_inside_code_or_math() {
        let out = convert("`@fig:plot` and $@fig:plot$\n");
        assert!(!out.contains("\\cref"), "{out}");
        assert!(!out.contains("\\Cref"), "{out}");
    }

    #[test]
    fn raw_latex_blocks_are_passed_through() {
        let out = convert("```{=latex}\n\\begin{center}x\\end{center}\n```\n");
        assert!(out.contains("\\begin{center}x\\end{center}"), "{out}");
        assert!(!out.contains("lstlisting"), "{out}");
    }

    #[test]
    fn raw_blocks_for_other_writers_are_dropped() {
        let out = convert("```{=html}\n<b>x</b>\n```\n");
        assert!(!out.contains("lstlisting"), "{out}");
        assert!(!out.contains("<b>"), "{out}");
    }

    #[test]
    fn converts_citations() {
        let out = convert("See [@smith2001, p. 3].\n");
        assert!(out.contains("\\cite[p. 3]{smith2001}"), "{out}");
    }

    #[test]
    fn converts_references() {
        let out = convert("See [@fig:plot].\n");
        assert!(out.contains("\\ref{fig:plot}"), "{out}");
    }

    #[test]
    fn converts_images_to_figures() {
        let out = convert("![A plot](plot.png){#fig:plot width=50%}\n");
        // No float placement specifier: let LaTeX place the figure float.
        assert!(out.contains("\\begin{figure}\n\\centering\n"), "{out}");
        // A width without a height is bounded by the text height.
        assert!(
            out.contains("width=0.5\\linewidth,height=\\textheight"),
            "{out}"
        );
        assert!(out.contains("keepaspectratio"), "{out}");
        assert!(out.contains("alt={A plot}"), "{out}");
        assert!(out.contains("\\caption{A plot}"), "{out}");
        assert!(out.contains("\\label{fig:plot}"), "{out}");
    }

    #[test]
    fn an_images_alternative_text_keeps_what_the_caption_says() {
        // The alt key is what a reader who cannot see the figure gets, so
        // nothing that says something may be dropped from it. Mathematics used
        // to vanish: `distance $\sqrt{3}$ from` became `distance from`, which
        // is what every figure with a formula in its caption looked like.
        let out = convert("![Distance $\\sqrt{3}$ from the origin.](x.pdf){#fig:x}\n");
        assert!(
            out.contains("alt={Distance \\textbackslash{}sqrt\\{3\\} from the origin.}"),
            "{out}"
        );
        assert!(
            out.contains("\\caption{Distance $\\sqrt{3}$ from the origin.}"),
            "{out}"
        );

        // A citation is kept the same way: not as the Markdown that was
        // written, but as what it became, which still names the key.
        let out = convert("![Based on [@spence:99].](y.pdf){#fig:y}\n");
        assert!(
            out.contains(r"alt={Based on \textbackslash{}cite\{spence:99\}.}"),
            "{out}"
        );

        // A caption that is only mathematics is still a caption.
        let out = convert("![$x$](z.pdf){#fig:z}\n");
        assert!(out.contains("\\caption{$x$}"), "{out}");
    }

    #[test]
    fn an_image_with_no_size_is_bounded_rather_than_stretched() {
        let out = convert("![Small](small.png)\n");
        // Not `width=\linewidth`: that would blow a small diagram up.
        assert!(
            out.contains("\\pandocbounded{\\includegraphics[keepaspectratio"),
            "{out}"
        );
        assert!(!out.contains("width="), "{out}");
    }

    #[test]
    fn a_height_without_a_width_is_bounded_by_the_line() {
        let out = convert("![Tall](tall.png){height=2in}\n");
        assert!(out.contains("width=\\linewidth,height=2in"), "{out}");
    }

    #[test]
    fn image_pixel_dimensions_become_tex_units() {
        let out = convert("![A plot](plot.png){#fig:px width=220px height=110px}\n");
        assert!(out.contains("width=2.29167in"), "{out}");
        assert!(out.contains("height=1.14583in"), "{out}");
    }

    #[test]
    fn converts_lists() {
        let out = convert("- one\n- two\n");
        assert!(out.contains("\\begin{itemize}"), "{out}");
        assert!(out.contains("\\item one"), "{out}");
        assert!(out.contains("\\item two"), "{out}");
        assert!(out.contains("\\end{itemize}"), "{out}");
    }

    #[test]
    fn converts_ordered_lists() {
        let out = convert("3. three\n4. four\n");
        assert!(out.contains("\\begin{enumerate}"), "{out}");
        assert!(out.contains("\\setcounter{enumi}{2}"), "{out}");
    }

    #[test]
    fn converts_tables() {
        let out = convert("| a | b |\n|---|---|\n| 1 | 2 |\n");
        assert!(out.contains("\\begin{longtable}{ll}"), "{out}");
        assert!(out.contains("a & b"), "{out}");
    }

    #[test]
    fn converts_table_captions() {
        let out = convert("| a |\n|---|\n| 1 |\n\n: My caption {#tbl:one}\n");
        assert!(out.contains("\\caption{My caption}"), "{out}");
        assert!(out.contains("\\label{tbl:one}"), "{out}");
    }

    #[test]
    fn converts_code_blocks() {
        let out = convert("```python\nx = 1\n```\n");
        assert!(
            out.contains("\\begin{lstlisting}[language=Python]"),
            "{out}"
        );
    }

    #[test]
    fn marks_unknown_code_languages() {
        let out = convert("```notalanguage\nx = 1\n```\n");
        assert!(out.contains("\\begin{lstlisting}\n"), "{out}");
        assert!(out.contains("not known to the listings package"), "{out}");
    }

    #[test]
    fn passes_raw_tex_through() {
        let out = convert("\\begin{theorem}\n\nBody\n\n\\end{theorem}\n");
        assert!(out.contains("\\begin{theorem}"), "{out}");
        assert!(out.contains("\\end{theorem}"), "{out}");
    }

    #[test]
    fn refuses_raw_tex_when_disabled() {
        let opts = Options {
            raw_tex: false,
            ..Default::default()
        };
        let out = render_body("\\begin{theorem}\n", &opts).unwrap();
        assert!(out.contains("\\textbackslash{}"), "{out}");
    }

    #[test]
    fn converts_footnotes() {
        let out = convert("Text.[^1]\n\n[^1]: The note.\n");
        assert!(out.contains("\\footnote{The note.}"), "{out}");
    }

    #[test]
    fn converts_definition_lists() {
        let out = convert("Term\n: Definition\n");
        assert!(out.contains("\\begin{description}"), "{out}");
        assert!(out.contains("\\item[Term]"), "{out}");
    }

    #[test]
    fn converts_links() {
        let out = convert("[text](https://example.org)\n");
        assert!(out.contains("\\href{https://example.org}{text}"), "{out}");
    }

    #[test]
    fn converts_internal_links_to_references() {
        let out = convert("[the plot](#fig:plot)\n");
        assert!(out.contains("\\hyperref[fig:plot]{the plot}"), "{out}");
    }
}
