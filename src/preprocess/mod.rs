//! Source preprocessing: expanding what the dialect leaves to a build.
//!
//! Two things happen here, both before the Markdown is read as Markdown:
//!
//! * code blocks that ask for an `include=` are expanded, and blocks that name
//!   a `lang=` wrapper are turned into raw LaTeX;
//! * `.svg` image destinations become `.pdf`.
//!
//! This is what the corpus's Lua filters did, and the six diverging
//! `include-code.lua` copies collapse into it.

pub mod fence;
pub mod include;
pub mod svg;
pub mod wrappers;

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use fence::Segment;

/// Preprocess a Markdown document.
///
/// `base` is the project root, against which relative `include=` paths resolve.
pub fn run(markdown: &str, base: &Path) -> Result<String> {
    let mut out = String::with_capacity(markdown.len());

    for segment in fence::scan(markdown) {
        match segment {
            Segment::Text(text) => out.push_str(&svg::rewrite(&text)),
            Segment::Block {
                opener,
                info,
                content,
                closer,
            } => match transform(&info, &content, base)? {
                Some(latex) => out.push_str(&raw_latex_block(&latex)),
                None => {
                    out.push_str(&opener);
                    out.push_str(&content);
                    out.push_str(&closer);
                }
            },
        }
    }

    Ok(out)
}

/// Rewrite one code block, or return `None` to leave it untouched.
///
/// This matches the Lua filter's guard exactly: a block is only transformed
/// when it carries `include=`, so a `{lang=...}` block without one keeps its
/// current meaning.
fn transform(info: &str, _content: &str, base: &Path) -> Result<Option<String>> {
    // `_content` is the block's own text, unused for the same reason the Lua
    // filter ignored it: a block is only wrapped when it names something to pull
    // in. An inline `{lang=tex-table}` block therefore stays a code block, which
    // is what the current pipeline does and what parity requires.
    if !info.starts_with('{') {
        return Ok(None);
    }

    let attrs = fence::parse_attributes(info);
    let caption = attrs.get("caption").cloned().unwrap_or_default();
    let label = attrs.get("label").cloned().unwrap_or_default();

    let Some(include) = include::Include::from_attributes(&attrs) else {
        return Ok(None);
    };

    let body = include.read(base)?;
    let raw_lang = attrs.get("lang").map(String::as_str).unwrap_or("");
    let is_wide = attrs
        .get("wide")
        .is_some_and(|w| matches!(w.trim(), "true" | "1" | "yes"));
    let lang = if raw_lang == "tex-table" && is_wide {
        "tex-table-wide"
    } else {
        raw_lang
    };

    match wrappers::wrap(lang, &caption, &label, &body) {
        Some(latex) => Ok(Some(latex)),
        // No wrapper for this language: emit the transcluded text as a plain
        // fenced block. (The Lua filter returned a code block here.)
        None => Ok(Some(fenced(&body))),
    }
}

/// A raw LaTeX block whose content is `latex`, verbatim.
fn raw_latex_block(latex: &str) -> String {
    format!("```{{=latex}}\n{latex}```\n")
}

/// A plain fenced code block.
fn fenced(body: &str) -> String {
    let closer = if body.ends_with('\n') { "" } else { "\n" };
    format!("```\n{body}{closer}```\n")
}

/// Attribute lookup helper used by the tests.
#[allow(dead_code)]
fn attr<'a>(attrs: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    attrs.get(key).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_in(markdown: &str) -> String {
        run(markdown, Path::new(".")).unwrap()
    }

    #[test]
    fn rewrites_svg_images_in_prose() {
        assert_eq!(
            run_in("![plot](figures/plot.svg)\n"),
            "![plot](figures/plot.pdf)\n"
        );
    }

    #[test]
    fn leaves_unrelated_blocks_untouched() {
        let source = "```python\nx = 1\n```\n";
        assert_eq!(run_in(source), source);
    }

    #[test]
    fn a_lang_block_without_include_is_untouched() {
        // The Lua filter behaved the same way, which is why this is preserved.
        let source = "```{lang=tex-table caption=\"C\" label=\"t\"}\nbody\n```\n";
        assert_eq!(run_in(source), source);
    }

    #[test]
    fn wraps_a_tex_table_pulled_in_with_include() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("t.tex"),
            "\\begin{tabular}{l}a\\end{tabular}\n",
        )
        .unwrap();

        let source = "```{lang=tex-table caption=\"T\" label=\"tbl:x\" include=\"t.tex\"}\n```\n";
        let out = run(source, dir.path()).unwrap();

        assert!(
            out.starts_with("```{=latex}\n\n\\begin{table}[!t]"),
            "{out}"
        );
        assert!(out.contains("\\caption{T}"), "{out}");
        assert!(out.contains("\\label{tbl:x}"), "{out}");
        assert!(out.contains("\\begin{tabular}{l}a\\end{tabular}"), "{out}");
    }

    #[test]
    fn transcludes_a_file_into_a_listing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("code.rs"), "fn a() {}\nfn b() {}\n").unwrap();

        let source =
            "```{lang=rust caption=\"C\" label=\"lst:x\" include=\"code.rs\" startLine=2}\n```\n";
        let out = run(source, dir.path()).unwrap();

        assert!(
            out.contains("\\begin{lstlisting}[float=htbp, caption={C}, label={lst:x}]"),
            "{out}"
        );
        assert!(out.contains("fn b() {}"), "{out}");
        assert!(
            !out.contains("fn a() {}"),
            "the line range was ignored: {out}"
        );
        // The listing's own braces must not be mistaken for an attribute block.
        assert!(!out.contains("include="), "{out}");
    }

    #[test]
    fn svg_rewriting_skips_code_blocks() {
        let source = "```bash\necho '![x](a.svg)'\n```\n";
        assert_eq!(run_in(source), source);
    }

    #[test]
    fn a_multi_line_attribute_block_is_parsed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("t.tex"),
            "\\begin{tabular}{l}a\\end{tabular}\n",
        )
        .unwrap();

        let source =
            "```{lang=tex-table\ninclude=\"t.tex\"\ncaption=\"T\"\nlabel=\"tbl:x\"\n}\n```\n";
        let out = run(source, dir.path()).unwrap();

        assert!(out.contains("\\begin{table}[!t]"), "{out}");
        assert!(out.contains("\\caption{T}"), "{out}");
        assert!(out.contains("\\begin{tabular}{l}a\\end{tabular}"), "{out}");
    }

    #[test]
    fn enclosed_fences_are_found() {
        // A fence whose content contains a shorter fence must not be cut short.
        let source = "````markdown\n```rust\nx\n```\n````\n";
        assert_eq!(run_in(source), source);
    }
}
