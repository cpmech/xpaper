//! Project scaffolding (`xpaper init`).
//!
//! Creates a minimal, self-contained paper project in a directory:
//! `xpaper.toml`, `01-introduction.md`, `references.bib`, `figures/`, and
//! `.gitignore`. Optional author defaults are loaded from
//! `$XDG_CONFIG_HOME/xpaper/author.toml` (or `~/.config/xpaper/author.toml`).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::config::{Affiliation, Author};
use crate::publishers;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
struct AuthorDefaults {
    authors: Vec<Author>,
    affiliations: Vec<Affiliation>,
}

/// Optional user-level author profile for `xpaper init`, honoring
/// `XDG_CONFIG_HOME`.
pub fn author_config_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("xpaper").join("author.toml"));
    }

    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".config/xpaper/author.toml"))
}

fn load_author_defaults(override_path: Option<&Path>) -> (Vec<Author>, Vec<Affiliation>) {
    let candidate = override_path
        .map(Path::to_path_buf)
        .or_else(author_config_path);

    if let Some(path) = candidate.filter(|p| p.is_file())
        && let Ok(text) = std::fs::read_to_string(&path)
        && let Ok(parsed) = toml::from_str::<AuthorDefaults>(&text)
        && !parsed.authors.is_empty()
    {
        return (parsed.authors, parsed.affiliations);
    }

    (
        vec![Author {
            name: "Ada M. Lovelace".to_string(),
            short_name: None,
            given: None,
            surname: None,
            orcid: Some("0000-0001-2345-6789".to_string()),
            email: Some("a.lovelace@example.org".to_string()),
            affiliations: vec![1],
            corresponding: true,
        }],
        vec![Affiliation {
            id: 1,
            department: Some("Department of Computing".to_string()),
            organization: "Example University".to_string(),
            city: Some("London".to_string()),
            state: None,
            postcode: None,
            country: Some("United Kingdom".to_string()),
        }],
    )
}

fn escape_toml_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn push_opt_str(out: &mut String, key: &str, value: Option<&str>) {
    if let Some(v) = value.filter(|s| !s.is_empty()) {
        out.push_str(&format!("{key} = {}\n", escape_toml_string(v)));
    }
}

fn render_xpaper_toml(journal: &str, authors: &[Author], affiliations: &[Affiliation]) -> String {
    let mut out = String::new();
    out.push_str("[project]\n");
    out.push_str("title = \"Paper Title\"\n");
    out.push_str("short-title = \"Short Title\"\n");
    out.push_str("abstract = \"Write a concise abstract here.\"\n");
    out.push_str("keywords = [\"keyword one\", \"keyword two\"]\n\n");

    for author in authors {
        out.push_str("[[authors]]\n");
        out.push_str(&format!("name = {}\n", escape_toml_string(&author.name)));
        push_opt_str(&mut out, "short-name", author.short_name.as_deref());
        push_opt_str(&mut out, "given", author.given.as_deref());
        push_opt_str(&mut out, "surname", author.surname.as_deref());
        push_opt_str(&mut out, "orcid", author.orcid.as_deref());
        push_opt_str(&mut out, "email", author.email.as_deref());
        if !author.affiliations.is_empty() {
            let ids = author
                .affiliations
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!("affiliations = [{ids}]\n"));
        }
        if author.corresponding {
            out.push_str("corresponding = true\n");
        }
        out.push('\n');
    }

    for aff in affiliations {
        out.push_str("[[affiliations]]\n");
        out.push_str(&format!("id = {}\n", aff.id));
        push_opt_str(&mut out, "department", aff.department.as_deref());
        out.push_str(&format!(
            "organization = {}\n",
            escape_toml_string(&aff.organization)
        ));
        push_opt_str(&mut out, "city", aff.city.as_deref());
        push_opt_str(&mut out, "state", aff.state.as_deref());
        push_opt_str(&mut out, "postcode", aff.postcode.as_deref());
        push_opt_str(&mut out, "country", aff.country.as_deref());
        out.push('\n');
    }

    out.push_str("[build]\n");
    out.push_str("engine = \"pdflatex\"\n\n");

    out.push_str("[paper]\n");
    out.push_str(&format!("journal = {}\n", escape_toml_string(journal)));
    out.push_str("# appendix-from = 6\n");
    match journal {
        "mdpi" => {
            out.push_str("mdpi-journal = \"applsci\"\n");
            out.push_str("mdpi-status = \"submit\"\n");
        }
        "springer" => {
            out.push_str("springer-style = \"sn-mathphys-num\"\n");
        }
        "springer-final" => {
            out.push_str("springer-journal = \"Computational Mechanics\"\n");
            out.push_str("springer-style = \"sn-mathphys-num\"\n");
        }
        _ => {}
    }

    out
}

/// Initialize a new `xpaper` project in `dir` for the given `journal` profile.
pub fn run(dir: &Path, journal: &str) -> Result<()> {
    run_with_author_config(dir, journal, None)
}

/// Initialize a project using an optional override for `author.toml` (for tests).
pub fn run_with_author_config(
    dir: &Path,
    journal: &str,
    author_config_override: Option<&Path>,
) -> Result<()> {
    publishers::profile(journal)?;

    let config_path = dir.join("xpaper.toml");
    if config_path.exists() {
        bail!("{} already exists", config_path.display());
    }

    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    std::fs::create_dir_all(dir.join("figures"))
        .with_context(|| format!("cannot create {}", dir.join("figures").display()))?;

    let (authors, affiliations) = load_author_defaults(author_config_override);
    let toml_text = render_xpaper_toml(journal, &authors, &affiliations);
    std::fs::write(&config_path, toml_text)
        .with_context(|| format!("cannot write {}", config_path.display()))?;

    let intro = dir.join("01-introduction.md");
    if !intro.exists() {
        std::fs::write(
            &intro,
            "# Introduction {#sec:introduction}\n\nWrite your introduction here.\n",
        )
        .with_context(|| format!("cannot write {}", intro.display()))?;
    }

    let bib = dir.join("references.bib");
    if !bib.exists() {
        std::fs::write(
            &bib,
            "% Local bibliography entries (pass `--local-bib` to use this file, or run `xpaper bib-extract`).\n",
        )
        .with_context(|| format!("cannot write {}", bib.display()))?;
    }

    let gitignore = dir.join(".gitignore");
    if !gitignore.exists() {
        std::fs::write(&gitignore, "build/\npaper.pdf\nsection.pdf\n")
            .with_context(|| format!("cannot write {}", gitignore.display()))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn init_scaffolds_a_valid_project_and_honors_author_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let author_toml = dir.path().join("author.toml");
        std::fs::write(
            &author_toml,
            r#"
[[authors]]
name = "Grace Hopper"
orcid = "0000-0002-0000-0001"
email = "grace@example.edu"
affiliations = [1]
corresponding = true

[[affiliations]]
id = 1
department = "Department of Mathematics"
organization = "Yale University"
city = "New Haven"
state = "CT"
country = "USA"
"#,
        )
        .unwrap();

        let paper_dir = dir.path().join("my-paper");
        run_with_author_config(&paper_dir, "springer", Some(&author_toml)).unwrap();

        assert!(paper_dir.join("xpaper.toml").is_file());
        assert!(paper_dir.join("01-introduction.md").is_file());
        assert!(paper_dir.join("references.bib").is_file());
        assert!(paper_dir.join("figures").is_dir());
        assert!(paper_dir.join(".gitignore").is_file());

        let loaded = Config::load(&paper_dir.join("xpaper.toml")).unwrap();
        assert_eq!(loaded.authors.len(), 1);
        assert_eq!(loaded.authors[0].name, "Grace Hopper");
        assert_eq!(loaded.affiliations.len(), 1);
        assert_eq!(loaded.affiliations[0].organization, "Yale University");
        assert_eq!(loaded.paper.journal.as_deref(), Some("springer"));
    }

    #[test]
    fn init_refuses_unknown_journal_and_existing_manifest() {
        let dir = tempfile::tempdir().unwrap();
        assert!(run(dir.path(), "unknown-journal").is_err());

        run(dir.path(), "elsevier").unwrap();
        let err = run(dir.path(), "elsevier").unwrap_err();
        assert!(format!("{err}").contains("already exists"), "{err}");
    }
}
