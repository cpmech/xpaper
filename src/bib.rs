//! Bibliography management: staging and extracting `references.bib`.
//!
//! By default, `xpaper` draws bibliography entries from the shared user-level
//! library at `$XDG_DATA_HOME/xpaper/references.bib` (default
//! `~/.local/share/xpaper/references.bib`) and ignores any local
//! `<root>/references.bib`. Passing `--local-bib` explicitly selects
//! `<root>/references.bib` instead.
//!
//! `xpaper bib-extract` scans all Markdown sections (after preprocessing
//! `include=` blocks) for citation keys and writes a self-contained
//! `references.bib` into the paper directory.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::config::Config;
use crate::markdown::syntax::{self, BracketItem};
use crate::preprocess::fence::Segment;
use crate::{discover, layout, preprocess};

/// Default user-level shared bibliography path, honoring `XDG_DATA_HOME`.
pub fn shared_bib_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Some(
            PathBuf::from(xdg)
                .join("xpaper")
                .join(layout::REFERENCES_BIB),
        );
    }

    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| {
            PathBuf::from(home)
                .join(".local/share/xpaper")
                .join(layout::REFERENCES_BIB)
        })
}

/// Stage `references.bib` inside `build_dir`.
///
/// By default (`local_bib == false`), `<root>/references.bib` is ignored and
/// [`shared_bib_path`] is copied into `build_dir` (or an empty `references.bib`
/// is written when no shared library exists). When `local_bib == true`
/// (`--local-bib`), `<root>/references.bib` is required and copied verbatim.
pub fn stage_references(root: &Path, build_dir: &Path, local_bib: bool) -> Result<()> {
    stage_references_with(root, build_dir, local_bib, None)
}

/// Like [`stage_references`], with an optional `shared_override` path for
/// deterministic testing without mutating process-wide environment variables.
pub fn stage_references_with(
    root: &Path,
    build_dir: &Path,
    local_bib: bool,
    shared_override: Option<&Path>,
) -> Result<()> {
    let dest = build_dir.join(layout::REFERENCES_BIB);
    let project_bib = root.join(layout::REFERENCES_BIB);

    if local_bib {
        if !project_bib.is_file() {
            bail!(
                "--local-bib was passed, but {} does not exist",
                project_bib.display()
            );
        }
        std::fs::copy(&project_bib, &dest).with_context(|| {
            format!(
                "cannot copy {} to {}",
                project_bib.display(),
                dest.display()
            )
        })?;
        return Ok(());
    }

    let shared = shared_override
        .map(Path::to_path_buf)
        .or_else(shared_bib_path)
        .filter(|path| path.is_file() && *path != project_bib);

    match shared {
        Some(shared_path) => {
            std::fs::copy(&shared_path, &dest).with_context(|| {
                format!(
                    "cannot copy {} to {}",
                    shared_path.display(),
                    dest.display()
                )
            })?;
            Ok(())
        }
        None => {
            std::fs::write(&dest, "")
                .with_context(|| format!("cannot write empty {}", dest.display()))?;
            Ok(())
        }
    }
}

/// Result summary from [`extract`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractReport {
    /// Path where the extracted `.bib` file was written.
    pub output: PathBuf,
    /// Distinct citation keys cited in the paper (sorted).
    pub cited_keys: Vec<String>,
    /// Keys successfully written into `output` (in written order, including
    /// transitive `crossref` parent entries).
    pub written_keys: Vec<String>,
    /// Cited keys not found in `<root>/references.bib` or the shared library.
    pub missing_keys: Vec<String>,
}

/// Extract cited BibTeX entries into `<root>/references.bib` (or `output`).
///
/// By default (`local_bib == false`), entries are extracted strictly from
/// `shared_override` (or [`shared_bib_path`]), ignoring any existing
/// `<root>/references.bib`. When `local_bib == true` (`--local-bib`),
/// `<root>/references.bib` is required and read first so local overrides take
/// precedence over the shared library.
pub fn extract(
    root: &Path,
    config: &Config,
    local_bib: bool,
    shared_override: Option<&Path>,
    output: Option<&Path>,
) -> Result<ExtractReport> {
    let paper = discover::discover(root, config)?;
    let mut cited = BTreeSet::new();

    for section in paper.sections.iter().chain(paper.appendices.iter()) {
        let source = std::fs::read_to_string(&section.markdown)
            .with_context(|| format!("cannot read {}", section.markdown.display()))?;
        let expanded = preprocess::run(&source, root)
            .with_context(|| format!("cannot preprocess {}", section.markdown.display()))?;
        collect_cited_keys(&expanded, &mut cited);
    }

    let macros_path = root.join(layout::MACROS);
    if macros_path.is_file() {
        let macros = std::fs::read_to_string(&macros_path)
            .with_context(|| format!("cannot read {}", macros_path.display()))?;
        collect_latex_citations(&macros, &mut cited);
    }

    let mut db = BibDatabase::default();
    let project_bib = root.join(layout::REFERENCES_BIB);
    if local_bib {
        if !project_bib.is_file() {
            bail!(
                "--local-bib was passed, but {} does not exist",
                project_bib.display()
            );
        }
        let text = std::fs::read_to_string(&project_bib)
            .with_context(|| format!("cannot read {}", project_bib.display()))?;
        db.ingest(&text);
    }

    let shared = shared_override
        .map(Path::to_path_buf)
        .or_else(shared_bib_path);
    if let Some(shared_path) = shared.filter(|p| p.is_file() && *p != project_bib) {
        let text = std::fs::read_to_string(&shared_path)
            .with_context(|| format!("cannot read {}", shared_path.display()))?;
        db.ingest(&text);
    }

    let cited_keys: Vec<String> = cited.iter().cloned().collect();
    let (selected_entries, missing_keys) = db.select(&cited_keys);
    let written_keys: Vec<String> = selected_entries.iter().map(|e| e.key.clone()).collect();

    let out_path = output.map(Path::to_path_buf).unwrap_or_else(|| project_bib);

    let mut rendered = String::new();
    for preamble in &db.preambles {
        rendered.push_str(preamble.trim());
        rendered.push_str("\n\n");
    }

    let entry_blob: String = selected_entries
        .iter()
        .map(|e| e.raw.trim())
        .collect::<Vec<_>>()
        .join("\n\n");

    for string_def in db.used_strings(&entry_blob) {
        rendered.push_str(string_def.trim());
        rendered.push_str("\n\n");
    }

    if !entry_blob.is_empty() {
        rendered.push_str(&entry_blob);
        rendered.push('\n');
    }

    if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    std::fs::write(&out_path, rendered)
        .with_context(|| format!("cannot write {}", out_path.display()))?;

    Ok(ExtractReport {
        output: out_path,
        cited_keys,
        written_keys,
        missing_keys,
    })
}

/// Collect all bibliography keys referenced in preprocessed Markdown.
pub fn collect_cited_keys(markdown: &str, out: &mut BTreeSet<String>) {
    for segment in preprocess::fence::scan(markdown) {
        match segment {
            Segment::Block { info, content, .. } => {
                let trimmed = info.trim();
                let format = trimmed
                    .strip_prefix('{')
                    .and_then(|s| s.strip_suffix('}'))
                    .unwrap_or(trimmed)
                    .strip_prefix('=')
                    .map(str::trim);
                let is_raw_tex = matches!(format, Some("latex" | "tex"))
                    || trimmed.contains("lang=tex-table")
                    || trimmed.contains("lang=tex-figure");
                if is_raw_tex {
                    collect_latex_citations(&content, out);
                }
            }
            Segment::Text(text) => {
                let prose = strip_nonraw_inline_code(&text);
                collect_markdown_brackets(&prose, out);
                collect_latex_citations(&prose, out);
            }
        }
    }
}

/// Replace non-raw inline code spans `` `...` `` with spaces while keeping
/// raw LaTeX spans `` `\cite{x}`{=latex} `` intact.
fn strip_nonraw_inline_code(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1] == b'`' {
            out.push_str("\\`");
            i += 2;
            continue;
        }
        if bytes[i] != b'`' {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }

        let tick_start = i;
        while i < bytes.len() && bytes[i] == b'`' {
            i += 1;
        }
        let ticks = i - tick_start;
        let code_start = i;
        let mut close_start = None;

        let mut j = i;
        while j < bytes.len() {
            if bytes[j] == b'`' {
                let run_start = j;
                while j < bytes.len() && bytes[j] == b'`' {
                    j += 1;
                }
                if j - run_start == ticks {
                    close_start = Some((run_start, j));
                    break;
                }
            } else {
                j += 1;
            }
        }

        match close_start {
            Some((code_end, after_ticks)) => {
                let after = &text[after_ticks..];
                if after.starts_with("{=latex}") {
                    out.push(' ');
                    out.push_str(&text[code_start..code_end]);
                    out.push(' ');
                    i = after_ticks + "{=latex}".len();
                } else if after.starts_with("{=tex}") {
                    out.push(' ');
                    out.push_str(&text[code_start..code_end]);
                    out.push(' ');
                    i = after_ticks + "{=tex}".len();
                } else {
                    out.push(' ');
                    i = after_ticks;
                }
            }
            None => {
                out.push_str(&text[tick_start..i]);
            }
        }
    }

    out
}

/// Extract keys from Markdown bracketed groups (`[@key]`, `[-@key]`, `[see @a; @b]`).
fn collect_markdown_brackets(text: &str, out: &mut BTreeSet<String>) {
    let bytes = text.as_bytes();
    let mut stack: Vec<(usize, bool)> = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        match bytes[i] {
            b'[' => {
                for (_, has_child) in &mut stack {
                    *has_child = true;
                }
                stack.push((i, false));
                i += 1;
            }
            b']' => {
                if let Some((start, has_child)) = stack.pop()
                    && !has_child
                {
                    let inner = &text[start + 1..i];
                    if let Some(items) = syntax::parse_bracket(inner) {
                        for item in items {
                            if let BracketItem::Cite(cite) = item {
                                out.insert(cite.key);
                            }
                        }
                    }
                }
                i += 1;
            }
            _ => {
                let ch = text[i..].chars().next().unwrap();
                i += ch.len_utf8();
            }
        }
    }
}

/// Extract keys from LaTeX `\cite*` / `\autocite*` / `\parencite` / `\textcite`
/// / `\nocite` commands.
fn collect_latex_citations(text: &str, out: &mut BTreeSet<String>) {
    const COMMANDS: &[&str] = &[
        "cite",
        "citet",
        "citep",
        "citealt",
        "citealp",
        "citeauthor",
        "citeyear",
        "citeyearpar",
        "autocite",
        "parencite",
        "textcite",
        "nocite",
    ];

    let bytes = text.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }

        let after_slash = &text[i + 1..];
        let name_len = after_slash
            .bytes()
            .take_while(|b| b.is_ascii_alphabetic())
            .count();
        let name = &after_slash[..name_len];
        if name_len == 0 || !COMMANDS.contains(&name) {
            i += 1 + name_len;
            continue;
        }

        let mut j = i + 1 + name_len;
        if j < bytes.len() && bytes[j] == b'*' {
            j += 1;
        }

        // Skip up to two optional `[...]` arguments plus intervening whitespace.
        for _ in 0..2 {
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'[' {
                let Some(next_j) = skip_balanced(text, j, b'[', b']') else {
                    break;
                };
                j = next_j;
            } else {
                break;
            }
        }

        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }

        if j < bytes.len()
            && bytes[j] == b'{'
            && let Some(end) = skip_balanced(text, j, b'{', b'}')
        {
            let keys = &text[j + 1..end - 1];
            for key in keys.split(',') {
                let key = key.trim();
                if !key.is_empty() && key != "*" && !syntax::is_label_key(key) {
                    out.insert(key.to_string());
                }
            }
            i = end;
        } else {
            i = j;
        }
    }
}

fn skip_balanced(text: &str, open_idx: usize, open: u8, close: u8) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(open_idx) != Some(&open) {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open_idx;

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == open {
            depth += 1;
        } else if bytes[i] == close {
            depth -= 1;
            if depth == 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    None
}

#[derive(Clone, Debug)]
struct BibEntry {
    key: String,
    crossref: Option<String>,
    raw: String,
}

#[derive(Clone, Debug)]
struct StringDef {
    name_lower: String,
    raw: String,
}

#[derive(Default)]
struct BibDatabase {
    entries: Vec<BibEntry>,
    index_exact: HashMap<String, usize>,
    index_lower: HashMap<String, usize>,
    strings: Vec<StringDef>,
    seen_strings: HashSet<String>,
    preambles: Vec<String>,
    seen_preambles: HashSet<String>,
}

impl BibDatabase {
    fn ingest(&mut self, text: &str) {
        let bytes = text.as_bytes();
        let mut i = 0;

        while i < bytes.len() {
            if bytes[i] != b'@' {
                i += 1;
                continue;
            }

            let kind_start = i + 1;
            let mut k = kind_start;
            while k < bytes.len()
                && (bytes[k].is_ascii_alphanumeric() || bytes[k] == b'_' || bytes[k] == b'-')
            {
                k += 1;
            }
            let kind = text[kind_start..k].to_ascii_lowercase();
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if k >= bytes.len() || (bytes[k] != b'{' && bytes[k] != b'(') {
                i += 1;
                continue;
            }
            let close = if bytes[k] == b'{' { b'}' } else { b')' };
            let Some(end) = find_bib_entry_end(text, k, bytes[k], close) else {
                break;
            };
            let raw = &text[i..end];
            let body = &text[k + 1..end - 1];

            match kind.as_str() {
                "comment" => {}
                "preamble" => {
                    let norm = raw.trim().to_string();
                    if self.seen_preambles.insert(norm.clone()) {
                        self.preambles.push(norm);
                    }
                }
                "string" => {
                    if let Some((name, _)) = body.split_once('=') {
                        let name_lower = name.trim().to_ascii_lowercase();
                        if !name_lower.is_empty() && self.seen_strings.insert(name_lower.clone()) {
                            self.strings.push(StringDef {
                                name_lower,
                                raw: raw.trim().to_string(),
                            });
                        }
                    }
                }
                _ => {
                    if let Some((key_part, fields_part)) = body.split_once(',') {
                        let key = key_part.trim().to_string();
                        if !key.is_empty() {
                            let key_lower = key.to_ascii_lowercase();
                            if !self.index_lower.contains_key(&key_lower) {
                                let idx = self.entries.len();
                                let crossref = extract_crossref(fields_part);
                                self.entries.push(BibEntry {
                                    key: key.clone(),
                                    crossref,
                                    raw: raw.trim().to_string(),
                                });
                                self.index_exact.insert(key, idx);
                                self.index_lower.insert(key_lower, idx);
                            }
                        }
                    }
                }
            }

            i = end;
        }
    }

    fn lookup(&self, key: &str) -> Option<usize> {
        self.index_exact
            .get(key)
            .copied()
            .or_else(|| self.index_lower.get(&key.to_ascii_lowercase()).copied())
    }

    fn select(&self, cited_keys: &[String]) -> (Vec<&BibEntry>, Vec<String>) {
        let mut selected_indices = Vec::new();
        let mut seen = HashSet::new();
        let mut missing = Vec::new();
        let mut crossrefs_to_follow = Vec::new();

        for key in cited_keys {
            if let Some(idx) = self.lookup(key) {
                if seen.insert(idx) {
                    selected_indices.push(idx);
                    if let Some(parent) = &self.entries[idx].crossref {
                        crossrefs_to_follow.push(parent.clone());
                    }
                }
            } else {
                missing.push(key.clone());
            }
        }

        // Append transitive `crossref` parent entries after children so BibTeX
        // resolves inherited fields cleanly.
        let mut cursor = 0;
        while cursor < crossrefs_to_follow.len() {
            let parent_key = crossrefs_to_follow[cursor].clone();
            cursor += 1;
            if let Some(idx) = self.lookup(&parent_key)
                && seen.insert(idx)
            {
                selected_indices.push(idx);
                if let Some(grandparent) = &self.entries[idx].crossref {
                    crossrefs_to_follow.push(grandparent.clone());
                }
            }
        }

        let entries = selected_indices
            .into_iter()
            .map(|idx| &self.entries[idx])
            .collect();
        (entries, missing)
    }

    fn used_strings(&self, entries_blob: &str) -> Vec<&str> {
        if self.strings.is_empty() || entries_blob.is_empty() {
            return Vec::new();
        }
        let lower = entries_blob.to_ascii_lowercase();
        self.strings
            .iter()
            .filter(|def| contains_word(&lower, &def.name_lower))
            .map(|def| def.raw.as_str())
            .collect()
    }
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let before_ok = abs == 0
            || !haystack[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let end = abs + needle.len();
        let after_ok = end == haystack.len()
            || !haystack[end..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        if before_ok && after_ok {
            return true;
        }
        start = abs + needle.len();
    }
    false
}

fn find_bib_entry_end(text: &str, open_idx: usize, open: u8, close: u8) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_quotes = false;
    let mut i = open_idx;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if b == b'"' && depth == 1 {
            in_quotes = !in_quotes;
        } else if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            if close == b'}' && depth == 1 && !in_quotes {
                return Some(i + 1);
            }
            depth = depth.saturating_sub(1);
        } else if open == b'(' && b == b'(' && !in_quotes && depth == 0 {
            depth += 1;
        } else if close == b')' && b == b')' && !in_quotes && depth == 1 {
            return Some(i + 1);
        }
        i += 1;
    }

    None
}

fn extract_crossref(fields: &str) -> Option<String> {
    let lower = fields.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(found) = lower[pos..].find("crossref") {
        let abs = pos + found;
        let before_ok = abs == 0
            || !lower[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let mut after = abs + "crossref".len();
        while after < lower.len() && lower.as_bytes()[after].is_ascii_whitespace() {
            after += 1;
        }
        if before_ok && lower.as_bytes().get(after) == Some(&b'=') {
            let rhs = fields[after + 1..].trim_start();
            let value = if let Some(rest) = rhs.strip_prefix('{') {
                rest.split_once('}').map(|(v, _)| v)
            } else if let Some(rest) = rhs.strip_prefix('"') {
                rest.split_once('"').map(|(v, _)| v)
            } else {
                rhs.split([',', '\n', '\r']).next()
            };
            if let Some(v) = value {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
        pos = abs + "crossref".len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_markdown_and_latex_citations_skipping_code_and_labels() {
        let md = "\
See [@smith:2020] and [compare -@jones:2021, p. 4; @lee:2019].\n\
Cross-ref [@fig:plot] and @eq:one must be skipped.\n\
Inline `[@ignored] and \\cite{ignored_too}` stay out, while `\\citet{raw_key}`{=latex} counts.\n\
Native \\citep[see][p. 9]{alpha:1, beta:2} works.\n\
```rust\n\
// [@codeblock]\n\
```\n\
```{=latex}\n\
\\autocite{in_raw_block}\n\
```\n";
        let mut keys = BTreeSet::new();
        collect_cited_keys(md, &mut keys);
        let actual: Vec<&str> = keys.iter().map(String::as_str).collect();
        assert_eq!(
            actual,
            [
                "alpha:1",
                "beta:2",
                "in_raw_block",
                "jones:2021",
                "lee:2019",
                "raw_key",
                "smith:2020",
            ]
        );
    }

    #[test]
    fn collects_citations_nested_inside_figure_captions() {
        let md = "![Curve adapted from [@spence:1999].](figures/curve.pdf){#fig:curve}\n";
        let mut keys = BTreeSet::new();
        collect_cited_keys(md, &mut keys);
        assert_eq!(keys.into_iter().collect::<Vec<_>>(), ["spence:1999"]);
    }

    #[test]
    fn extract_merges_project_before_shared_follows_crossrefs_and_reports_missing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        std::fs::write(root.join("xpaper.toml"), "[project]\ntitle = [\"T\"]\n").unwrap();
        std::fs::write(
            root.join("01-intro.md"),
            "# Intro\nSee [@custom:1; @fromlib:2; @missing:9].\n",
        )
        .unwrap();
        std::fs::write(
            root.join("references.bib"),
            "@article{custom:1,\n  author = {Local Author},\n  title = {Local Edit},\n}\n",
        )
        .unwrap();

        let shared = root.join("shared.bib");
        std::fs::write(
            &shared,
            r#"
@string{JCP = "Journal of Computational Physics"}

@article{custom:1,
  author = {Shared Author},
  title = {Shared Should Lose},
}

@inproceedings{fromlib:2,
  author = {Child Author},
  title = {With Braced "Quotes" and {\"u}},
  crossref = {proc:2025},
}

@proceedings{proc:2025,
  title = {Proceedings 2025},
  journal = JCP,
}

@article{unused:3,
  author = {Nobody},
  title = {Never Cited},
}
"#,
        )
        .unwrap();

        let config = Config::load(&root.join("xpaper.toml")).unwrap();

        // Default (`local_bib = false`): ignores existing `<root>/references.bib` and reads from `shared`.
        let out_default = root.join("extracted-default.bib");
        let report_default =
            extract(root, &config, false, Some(&shared), Some(&out_default)).unwrap();
        assert_eq!(
            report_default.cited_keys,
            ["custom:1", "fromlib:2", "missing:9"]
        );
        let written_default = std::fs::read_to_string(&report_default.output).unwrap();
        assert!(
            written_default.contains("Shared Should Lose"),
            "{written_default}"
        );
        assert!(!written_default.contains("Local Edit"), "{written_default}");

        // With `--local-bib` (`local_bib = true`): local overrides take precedence over `shared`.
        let report = extract(root, &config, true, Some(&shared), None).unwrap();

        assert_eq!(report.cited_keys, ["custom:1", "fromlib:2", "missing:9"]);
        assert_eq!(report.written_keys, ["custom:1", "fromlib:2", "proc:2025"]);
        assert_eq!(report.missing_keys, ["missing:9"]);

        let written = std::fs::read_to_string(&report.output).unwrap();
        assert!(written.contains("Local Edit"), "{written}");
        assert!(!written.contains("Shared Should Lose"), "{written}");
        assert!(written.contains("fromlib:2"), "{written}");
        assert!(written.contains("proc:2025"), "{written}");
        assert!(written.contains("@string{JCP"), "{written}");
        assert!(!written.contains("unused:3"), "{written}");
    }

    #[test]
    fn stage_references_ignores_local_by_default_and_uses_local_only_when_requested() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("paper");
        let build_dir = dir.path().join("build");
        let shared = dir.path().join("shared.bib");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&build_dir).unwrap();

        let local_bib = "% local header\n@article{Alpha:2024,\n  title = {Local Override},\n}\n";
        let shared_bib = "@string{JCP = \"Journal of Computational Physics\"}\n\
             @article{alpha:2024,\n  title = {Shared Entry},\n}\n\
             @article{beta:2025,\n  title = {From Shared},\n  journal = JCP,\n}\n";
        std::fs::write(root.join("references.bib"), local_bib).unwrap();
        std::fs::write(&shared, shared_bib).unwrap();

        // Default (`local_bib = false`): stages `shared` and ignores `<root>/references.bib`.
        stage_references_with(&root, &build_dir, false, Some(&shared)).unwrap();
        let staged_default = std::fs::read_to_string(build_dir.join("references.bib")).unwrap();
        assert_eq!(staged_default, shared_bib);

        // `--local-bib` (`local_bib = true`): stages `<root>/references.bib` exclusively.
        stage_references_with(&root, &build_dir, true, Some(&shared)).unwrap();
        let staged_local = std::fs::read_to_string(build_dir.join("references.bib")).unwrap();
        assert_eq!(staged_local, local_bib);

        // Missing `<root>/references.bib` with `local_bib = true` returns an error.
        std::fs::remove_file(root.join("references.bib")).unwrap();
        let err = stage_references_with(&root, &build_dir, true, Some(&shared)).unwrap_err();
        assert!(format!("{err}").contains("--local-bib"), "{err}");
    }
}
