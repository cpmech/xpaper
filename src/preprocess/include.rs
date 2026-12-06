//! Transcluding external files into code blocks.
//!
//! This reproduces the `include-code.lua` filter's `include` handling: a line
//! range, a dedent, and a substring filter, all by file line number.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// A request to pull part of a file into a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Include {
    /// The file, absolute or relative to the project root.
    pub path: String,
    /// The first line to keep, counting from 1.
    pub start_line: Option<usize>,
    /// The last line to keep, counting from 1.
    pub end_line: Option<usize>,
    /// How many leading columns to strip spaces from.
    pub dedent: Option<usize>,
    /// Skip lines containing this substring.
    pub filter_out: Option<String>,
}

/// Read an integer attribute.
fn number(attrs: &BTreeMap<String, String>, key: &str) -> Option<usize> {
    attrs.get(key).and_then(|v| v.trim().parse().ok())
}

impl Include {
    /// Build from a block's attributes, if it asks for an include.
    ///
    /// Both the hyphenated and PascalCase spellings are accepted, as the Lua
    /// filter accepted them.
    pub fn from_attributes(attrs: &BTreeMap<String, String>) -> Option<Include> {
        let path = attrs.get("include")?.clone();
        if path.is_empty() {
            return None;
        }

        let start_line = number(attrs, "startLine")
            .or_else(|| number(attrs, "start-line"))
            .or_else(|| number(attrs, "startFrom"));

        Some(Include {
            path,
            start_line,
            end_line: number(attrs, "endLine").or_else(|| number(attrs, "end-line")),
            dedent: number(attrs, "dedent"),
            filter_out: attrs.get("filterOut").cloned(),
        })
    }

    /// Read the requested lines.
    ///
    /// Relative paths resolve against `base`, the project root, which is what
    /// the Lua filter saw as its working directory.
    pub fn read(&self, base: &Path) -> Result<String> {
        let path = PathBuf::from(&self.path);
        let path = if path.is_absolute() {
            path
        } else {
            base.join(path)
        };

        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot include {}", path.display()))?;

        let mut content = String::new();

        for (number, line) in (1usize..).zip(text.split_inclusive('\n')) {
            let filtered = self
                .filter_out
                .as_ref()
                .is_some_and(|needle| line.contains(needle.as_str()));

            if !filtered {
                let line = match self.dedent {
                    Some(n) => dedent(line, n),
                    None => line.to_string(),
                };

                let after_start = number >= self.start_line.unwrap_or(1);
                let before_end = self.end_line.is_none_or(|end| number <= end);

                if after_start && before_end {
                    content.push_str(&line);
                }
            }
        }

        Ok(content)
    }
}

/// Remove spaces from the first `n` columns of a line, leaving the rest alone.
///
/// This mirrors the Lua filter, which worked on bytes:
/// `line:sub(1,n):gsub(" ","") .. line:sub(n+1)`.
fn dedent(line: &str, n: usize) -> String {
    if n == 0 {
        return line.to_string();
    }

    let head_end = n.min(line.len());
    // Fall back to the whole line if `n` lands inside a multi-byte character.
    let Some(head) = line.get(..head_end) else {
        return line.replace(' ', "");
    };

    let head: String = head.chars().filter(|c| *c != ' ').collect();
    format!("{head}{}", &line[head_end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(path: &str) -> Include {
        Include {
            path: path.to_string(),
            start_line: None,
            end_line: None,
            dedent: None,
            filter_out: None,
        }
    }

    #[test]
    fn dedent_removes_spaces_only_from_the_first_columns() {
        assert_eq!(dedent("    fn main() {}", 4), "fn main() {}");
        assert_eq!(dedent("  a  b", 2), "a  b");
        assert_eq!(dedent("no-indent", 4), "no-indent");
        assert_eq!(dedent("short", 99), "short");
        assert_eq!(dedent("", 4), "");
    }

    #[test]
    fn reads_a_line_range() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.txt");
        std::fs::write(&file, "one\ntwo\nthree\nfour\n").unwrap();

        let mut include = spec("sample.txt");
        include.start_line = Some(2);
        include.end_line = Some(3);

        assert_eq!(include.read(dir.path()).unwrap(), "two\nthree\n");
    }

    #[test]
    fn filters_lines_but_keeps_the_numbering() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.txt");
        std::fs::write(&file, "keep\ndrop me\nkeep too\n").unwrap();

        let mut include = spec("sample.txt");
        include.filter_out = Some("drop".to_string());
        include.start_line = Some(2);

        // Line 2 is filtered out, so the range starts at the surviving line 3.
        assert_eq!(include.read(dir.path()).unwrap(), "keep too\n");
    }

    #[test]
    fn hyphenated_and_pascal_case_line_keys_are_both_accepted() {
        let mut attrs = BTreeMap::new();
        attrs.insert("include".to_string(), "x.rs".to_string());
        attrs.insert("start-line".to_string(), "10".to_string());
        attrs.insert("endLine".to_string(), "20".to_string());

        let include = Include::from_attributes(&attrs).unwrap();
        assert_eq!(include.start_line, Some(10));
        assert_eq!(include.end_line, Some(20));
    }

    #[test]
    fn a_missing_file_reports_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let error = spec("nope.txt").read(dir.path()).unwrap_err();
        assert!(format!("{error}").contains("nope.txt"), "{error}");
    }
}
