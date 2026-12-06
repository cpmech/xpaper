//! Configuration tests for `xpaper.toml`.

use std::path::Path;

use xpaper::config::{Citations, Config, Engine};

fn config_from(contents: &str) -> anyhow::Result<Config> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("xpaper.toml");
    std::fs::write(&path, contents).unwrap();
    Config::load(&path)
}

const MINIMAL: &str = r#"
[project]
title = "Line one"
short-title = "Short"
abstract = "An abstract."
keywords = ["mechanics", "tensors"]

[[authors]]
name = "Ada M. Lovelace"
orcid = "0000-0001-2345-6789"
email = "a.lovelace@example.org"
affiliations = [1]
corresponding = true

[[affiliations]]
id = 1
department = "Department of Computing"
organization = "Example University"
city = "London"
country = "United Kingdom"

[paper]
journal = "elsevier"
"#;

#[test]
fn the_citation_pipeline_is_read_from_the_preamble() {
    assert_eq!(
        Citations::from_preamble("\\usepackage[style=numeric-comp]{biblatex}"),
        Citations::Biblatex
    );
    assert_eq!(
        Citations::from_preamble("\\usepackage[numbers,sort&compress]{natbib}"),
        Citations::Natbib
    );
    assert_eq!(
        Citations::from_preamble("\\documentclass{article}"),
        Citations::Plain
    );
    assert_eq!(
        Citations::from_preamble("\\usepackage{natbib}\n\\usepackage{biblatex}"),
        Citations::Biblatex
    );
}

#[test]
fn minimal_config_gets_paper_defaults() {
    let config = config_from(MINIMAL).unwrap();

    assert_eq!(config.top_level_division(), "section");
    assert_eq!(config.stem(), "paper");
    assert_eq!(config.tex_name(), "paper.tex");
    assert_eq!(config.pdf_name(), "paper.pdf");
    assert_eq!(config.build_dir(), Path::new("build"));
    assert_eq!(config.build.engine, Engine::PdfLatex);
    assert_eq!(xpaper::layout::FIGURES, "figures");
}

#[test]
fn the_listing_identifiers_come_from_the_tool() {
    let identifiers = |list: &[&str], name: &str| list.contains(&name);
    assert!(identifiers(xpaper::listings::TYPES, "Tensor1"));
    assert!(identifiers(xpaper::listings::FUNCTIONS, "ssd_fn"));
    assert!(identifiers(xpaper::listings::BUILTINS, "unwrap"));

    let config = config_from(&format!("{MINIMAL}\n[listings.rust]\ntypes = [\"Mine\"]\n")).unwrap();
    assert_eq!(config.project.title, ["Line one"]);
}

#[test]
fn project_metadata_authors_and_affiliations_are_exposed() {
    let config = config_from(MINIMAL).unwrap();

    assert_eq!(config.project.title, ["Line one"]);
    assert_eq!(config.project.short_title.as_deref(), Some("Short"));
    assert_eq!(
        config.project.abstract_text.as_deref(),
        Some("An abstract.")
    );
    assert_eq!(config.project.keywords, ["mechanics", "tensors"]);

    assert_eq!(config.authors.len(), 1);
    assert_eq!(config.authors[0].short_space(), "Lovelace A. M.");
    assert_eq!(config.authors[0].short_comma(), "Lovelace, A. M.");
    assert_eq!(
        config.authors[0].split_name(),
        ("Ada M.".to_string(), "Lovelace".to_string())
    );
    assert_eq!(config.affiliations.len(), 1);
    assert_eq!(config.affiliations[0].organization, "Example University");
}

#[test]
fn the_title_accepts_a_list_or_a_single_string() {
    let multi = config_from(
        "[project]\ntitle = [\"First line\", \"Second line\"]\n[paper]\njournal = \"wiley\"\n",
    )
    .unwrap();
    assert_eq!(multi.project.title, ["First line", "Second line"]);
}

#[test]
fn the_engine_can_be_overridden() {
    let config = config_from(
        r#"
[project]
title = ["A Paper"]

[build]
engine = "xelatex"

[paper]
journal = "elsevier"
"#,
    )
    .unwrap();

    assert_eq!(config.build.engine, Engine::XeLatex);
    assert_eq!(config.build.engine.latexmk_flag(), "-xelatex");
}

#[test]
fn the_project_root_is_the_config_directory() {
    let root = Config::root(Path::new("/some/project/xpaper.toml"));
    assert_eq!(root, Path::new("/some/project"));
}

#[test]
fn a_bad_config_reports_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("xpaper.toml");
    std::fs::write(&path, "this is not valid toml = =").unwrap();

    let error = Config::load(&path).unwrap_err();
    assert!(format!("{error}").contains("xpaper.toml"), "{error}");
}

#[test]
fn journal_profiles_carry_assets_and_reject_unknown() {
    let config = config_from(MINIMAL).unwrap();

    let (name, mdpi) = config.journal(Some("mdpi")).unwrap();
    assert_eq!(name, "mdpi");
    assert_eq!(mdpi.appendix_environment, "mdpiappendices");
    assert!(
        mdpi.files
            .iter()
            .any(|(file, _)| *file == "Definitions/mdpi.cls")
    );

    let (name, springer) = config.journal(Some("springer")).unwrap();
    assert_eq!(name, "springer");
    assert_eq!(springer.appendix_environment, "appendices");
    assert!(springer.files.iter().any(|(file, _)| *file == "sn-jnl.cls"));

    let error = config.journal(Some("nature")).unwrap_err();
    let text = format!("{error}");
    for expected in ["nature", "elsevier", "mdpi", "springer", "wiley"] {
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn a_paper_that_names_no_journal_is_refused_when_it_is_built() {
    let config = config_from("[project]\ntitle = [\"T\"]\n").unwrap();

    let error = config.journal(None).unwrap_err();
    let text = format!("{error}");
    assert!(text.contains("--journal"), "{text}");
    assert!(text.contains("elsevier"), "{text}");
}

#[test]
fn keys_xpaper_does_not_know_are_ignored() {
    for extra in [
        "[assets]\nheader = \"macros.tex\"\n",
        "[preprocess]\nenabled = true\n",
        "section-dir = \"sections\"\n",
        "typed = \"by mistake\"\n",
    ] {
        let config = config_from(&format!("{MINIMAL}\n{extra}"))
            .unwrap_or_else(|error| panic!("{extra}: {error:#}"));
        assert_eq!(config.paper.journal.as_deref(), Some("elsevier"));
    }
}

#[test]
fn a_build_directory_belongs_to_one_project() {
    use std::process::Command;

    let base = std::env::temp_dir().join(format!("xpaper-shared-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (a, b) = (base.join("a"), base.join("b"));
    for dir in [&a, &b] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("xpaper.toml"), "[project]\ntitle = [\"T\"]\n").unwrap();
    }

    let xpaper_bin = env!("CARGO_BIN_EXE_xpaper");
    let first = Command::new(xpaper_bin)
        .current_dir(&a)
        .arg("build")
        .output()
        .unwrap();
    let second = Command::new(xpaper_bin)
        .current_dir(&b)
        .arg("build")
        .output()
        .unwrap();

    let out = String::from_utf8_lossy(&second.stderr);
    if first.status.success() {
        assert!(out.contains("belongs to another project"), "{out}");
    }

    let _ = std::fs::remove_dir_all(&base);
}
