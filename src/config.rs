//! Project configuration, read from `xpaper.toml`.
//!
//! One file per paper describes its metadata, authors, affiliations, and
//! journal profile. Files the paper owns have conventional locations resolved
//! by [`crate::layout`].

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// The LaTeX engine behind `latexmk`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// `latexmk -pdf` (pdfLaTeX).
    #[default]
    PdfLatex,
    /// `latexmk -xelatex` (Unicode, system fonts).
    XeLatex,
}

impl Engine {
    /// The `latexmk` flag that selects this engine.
    pub fn latexmk_flag(self) -> &'static str {
        match self {
            Engine::PdfLatex => "-pdf",
            Engine::XeLatex => "-xelatex",
        }
    }

    /// The program name `latexmk` runs: `pdflatex` or `xelatex`.
    pub fn name(self) -> &'static str {
        match self {
            Engine::PdfLatex => "pdflatex",
            Engine::XeLatex => "xelatex",
        }
    }
}

/// How a citation is written, which the document's preamble decides.
///
/// `\autocite` and `\citep` need different packages, and a page locator reads
/// differently in each, so the writer has to know which one the document uses.
/// [`Citations::from_preamble`] reads it from the assembled journal template
/// and class files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Citations {
    /// `\cite`, for a preamble that loads neither package.
    #[default]
    Plain,
    /// `\autocite`, the biblatex pipeline.
    Biblatex,
    /// `\citep`, the natbib pipeline.
    Natbib,
}

impl Citations {
    /// The pipeline a preamble asks for, by the package it loads.
    pub fn from_preamble(preamble: &str) -> Citations {
        if preamble.contains("biblatex") {
            Citations::Biblatex
        } else if preamble.contains("natbib") {
            Citations::Natbib
        } else {
            Citations::Plain
        }
    }
}

/// Document metadata.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Project {
    /// Title; accepts either a single string or a list of lines joined by space.
    #[serde(deserialize_with = "deserialize_title")]
    pub title: Vec<String>,
    /// A paper's short title, for the running head.
    pub short_title: Option<String>,
    /// A paper's abstract, as its class wants it.
    #[serde(rename = "abstract")]
    pub abstract_text: Option<String>,
    /// Keywords for the manuscript.
    pub keywords: Vec<String>,
    /// Optional publication / copyright year (may also be set under `[paper]`; defaults to current year + 1).
    pub year: Option<u32>,
}

/// Deserialize a title from either a single string or a list of strings.
fn deserialize_title<'de, D>(deserializer: D) -> std::result::Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }

    match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(s) => {
            if s.trim().is_empty() {
                Ok(Vec::new())
            } else {
                Ok(vec![s])
            }
        }
        OneOrMany::Many(items) => Ok(items),
    }
}

/// One author entry in `[[authors]]`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Author {
    /// Full display name, e.g. `"Ada M. Lovelace"`.
    pub name: String,
    /// Optional explicit short name (e.g. `"Lovelace, A. M."`).
    pub short_name: Option<String>,
    /// Optional explicit given name(s) (e.g. for Springer `\fnm{...}`).
    pub given: Option<String>,
    /// Optional explicit surname (e.g. for Springer `\sur{...}`).
    pub surname: Option<String>,
    /// Optional ORCID identifier (`0000-0001-2345-6789`).
    pub orcid: Option<String>,
    /// Optional contact email address.
    pub email: Option<String>,
    /// 1-based affiliation ids referencing `[[affiliations]]`.
    pub affiliations: Vec<usize>,
    /// Whether this author is a corresponding author.
    pub corresponding: bool,
}

impl Author {
    /// Split the full name into `(given, surname)`.
    pub fn split_name(&self) -> (String, String) {
        if let (Some(given), Some(surname)) = (&self.given, &self.surname) {
            return (given.trim().to_string(), surname.trim().to_string());
        }

        let trimmed = self.name.trim();
        let (derived_given, derived_surname) = match trimmed.rsplit_once(char::is_whitespace) {
            Some((left, right)) => (left.trim().to_string(), right.trim().to_string()),
            None => (String::new(), trimmed.to_string()),
        };

        (
            self.given
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or(derived_given),
            self.surname
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or(derived_surname),
        )
    }

    /// Initials derived from the given name(s), e.g. `"Ada M."` -> `"A. M."`.
    fn initials(&self) -> String {
        let (given, _) = self.split_name();
        given
            .split_whitespace()
            .filter_map(|token| {
                let first = token.chars().next()?;
                if token.ends_with('.') && token.chars().count() <= 3 {
                    Some(token.to_string())
                } else {
                    Some(format!("{first}."))
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Short form without comma, e.g. `"Lovelace A. M."`.
    pub fn short_space(&self) -> String {
        if let Some(short) = &self.short_name {
            let cleaned = short.replace(',', "");
            return cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        let (_, surname) = self.split_name();
        let initials = self.initials();
        if initials.is_empty() {
            surname
        } else {
            format!("{surname} {initials}")
        }
    }

    /// Short form with comma, e.g. `"Lovelace, A. M."`.
    pub fn short_comma(&self) -> String {
        if let Some(short) = &self.short_name {
            return short.trim().to_string();
        }
        let (_, surname) = self.split_name();
        let initials = self.initials();
        if initials.is_empty() {
            surname
        } else {
            format!("{surname}, {initials}")
        }
    }
}

/// One affiliation entry in `[[affiliations]]`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Affiliation {
    /// 1-based affiliation id referenced by `Author::affiliations`.
    pub id: usize,
    /// Optional department / division / school.
    pub department: Option<String>,
    /// Institution / organization name.
    pub organization: String,
    /// Optional city.
    pub city: Option<String>,
    /// Optional state or province.
    pub state: Option<String>,
    /// Optional postal code.
    pub postcode: Option<String>,
    /// Optional country.
    pub country: Option<String>,
}

/// How the PDF is typeset.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Build {
    /// The engine to run.
    pub engine: Engine,
}

/// Files owned by the paper beside `xpaper.toml`.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    /// Files copied into the build directory when present.
    pub if_present: Vec<PathBuf>,
}

/// Paper-specific configuration.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Paper {
    /// Which journal to build when the command line does not name one.
    pub journal: Option<String>,
    /// Publication / copyright year for templates that print one (defaults to current year + 1).
    pub year: Option<u32>,
    /// The number a paper's appendices start at.
    pub appendix_from: Option<usize>,
    /// MDPI journal short code (default `"applsci"`).
    pub mdpi_journal: Option<String>,
    /// MDPI manuscript status: `"submit"` (default) or `"accept"`.
    pub mdpi_status: Option<String>,
    /// Springer Nature reference style option (default `"sn-mathphys-num"`).
    pub springer_style: Option<String>,
    /// Journal header title for `springer-final` (default `"Computational Mechanics"`).
    pub springer_journal: Option<String>,
    /// Optional extra `sn-jnl.cls` class options (e.g. `"referee"`, `"iicol"`).
    #[serde(default, deserialize_with = "deserialize_string_or_vec")]
    pub springer_options: Vec<String>,
    /// Backmatter funding declaration.
    pub funding: Option<String>,
    /// Backmatter data availability statement.
    pub data_availability: Option<String>,
    /// Backmatter code availability statement (used by Springer).
    pub code_availability: Option<String>,
    /// Backmatter author contribution statement (used by Springer).
    pub author_contributions: Option<String>,
    /// Backmatter ethics approval statement (used by Springer; default `"Not applicable."`).
    pub ethics_approval: Option<String>,
    /// Backmatter conflicts of interest / competing interests declaration.
    pub conflicts_of_interest: Option<String>,
}

/// Deserialize an option list from either a single (optionally comma-separated)
/// string or a TOML array of strings.
fn deserialize_string_or_vec<'de, D>(deserializer: D) -> std::result::Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StringOrVec {
        One(String),
        Many(Vec<String>),
    }

    match StringOrVec::deserialize(deserializer)? {
        StringOrVec::One(s) => Ok(s
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect()),
        StringOrVec::Many(items) => Ok(items
            .into_iter()
            .flat_map(|item| {
                item.split(',')
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .collect()),
    }
}

/// A whole `xpaper.toml`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Config {
    /// Document metadata.
    pub project: Project,
    /// Authors of the manuscript.
    #[serde(default)]
    pub authors: Vec<Author>,
    /// Affiliations referenced by `authors`.
    #[serde(default)]
    pub affiliations: Vec<Affiliation>,
    /// Build settings. Absent means the default engine (`pdflatex`).
    #[serde(default)]
    pub build: Build,
    /// Paper configuration.
    #[serde(default)]
    pub paper: Paper,
}

impl Config {
    /// Read a configuration file.
    pub fn load(path: &Path) -> Result<Config> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let config: Config =
            toml::from_str(&text).with_context(|| format!("cannot parse {}", path.display()))?;
        Ok(config)
    }

    /// The stem shared by the output PDF and the generated `.tex`.
    pub fn stem(&self) -> &'static str {
        "paper"
    }

    /// The output PDF, written next to `xpaper.toml`.
    pub fn pdf_name(&self) -> &'static str {
        "paper.pdf"
    }

    /// The name of the generated `.tex` file.
    pub fn tex_name(&self) -> &'static str {
        "paper.tex"
    }

    /// The directory a build happens in, relative to the project root.
    pub fn build_dir(&self) -> PathBuf {
        PathBuf::from("build")
    }

    /// What a level-one heading becomes (`"section"`).
    pub fn top_level_division(&self) -> &'static str {
        "section"
    }

    /// The project root: the directory holding `xpaper.toml`.
    pub fn root(config_path: &Path) -> PathBuf {
        config_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// The journal profile to build, given an optional command-line choice.
    pub fn journal(&self, requested: Option<&str>) -> Result<(String, crate::publishers::Profile)> {
        let name = match requested
            .map(str::to_string)
            .or_else(|| self.paper.journal.clone())
        {
            Some(name) => name,
            None => bail!(
                "no journal chosen; pass --journal or set [paper] journal. Available: {}",
                crate::publishers::names().join(", ")
            ),
        };

        let profile = crate::publishers::profile(&name)?;

        Ok((name, profile))
    }

    /// What this project owns, by the layout every paper is assumed to have.
    pub fn sources(&self) -> Sources {
        crate::layout::assumed()
    }
}

/// Default publication year when neither `[paper] year` nor `[project] year` is set:
/// one year ahead of the current UTC calendar year (`current_year + 1`).
pub fn default_year() -> u32 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    civil_year_from_unix_seconds(secs).saturating_add(1)
}

/// Convert Unix timestamp seconds since `1970-01-01T00:00:00Z` to the proleptic Gregorian year
/// (Howard Hinnant's `civil_from_days` algorithm).
fn civil_year_from_unix_seconds(secs: u64) -> u32 {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let year = y + i64::from(mp >= 10);
    u32::try_from(year).unwrap_or(2026)
}

#[cfg(test)]
mod year_tests {
    use super::*;

    #[test]
    fn civil_year_matches_known_timestamps_and_boundaries() {
        assert_eq!(civil_year_from_unix_seconds(0), 1970);
        // 2026-01-01T00:00:00Z = 1767225600
        assert_eq!(civil_year_from_unix_seconds(1_767_225_600), 2026);
        // 2026-12-31T23:59:59Z = 1798761599
        assert_eq!(civil_year_from_unix_seconds(1_798_761_599), 2026);
        // 2027-01-01T00:00:00Z = 1798761600
        assert_eq!(civil_year_from_unix_seconds(1_798_761_600), 2027);
    }
}
