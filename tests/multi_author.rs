//! Multi-author and multi-affiliation integration tests across all publisher profiles.

use std::path::Path;
use std::process::Command;

use xpaper::builder::BuildOptions;
use xpaper::config::Config;
use xpaper::discover;
use xpaper::paper;

const ONE_AUTHOR_TOML: &str = r#"
[[authors]]
name = "Ada M. Lovelace"
orcid = "0000-0001-2345-6789"
email = "a.lovelace@example.org"
affiliations = [1]
corresponding = true

[[affiliations]]
id = 1
department = "Department of Computing"
organization = "Analytical Institute"
city = "London"
state = "LDN"
postcode = "WC1E"
country = "United Kingdom"
"#;

const THREE_AUTHORS_TOML: &str = r#"
[[authors]]
name = "Ada M. Lovelace"
orcid = "0000-0001-2345-6789"
email = "a.lovelace@example.org"
affiliations = [1]
corresponding = true

[[authors]]
name = "Grace B. Hopper"
orcid = "0000-0002-3456-7890"
email = "g.hopper@example.org"
affiliations = [1, 2]

[[authors]]
name = "Emmy Noether"
email = "e.noether@example.org"
affiliations = [2]

[[affiliations]]
id = 1
department = "Department of Computing"
organization = "Analytical Institute"
city = "London"
state = "LDN"
postcode = "WC1E"
country = "United Kingdom"

[[affiliations]]
id = 2
department = "Department of Mathematics"
organization = "Erlangen Center"
city = "Gottingen"
state = "NI"
postcode = "37073"
country = "Germany"
"#;

const SAMPLE_BIB: &str = r#"
@article{gauss-1827,
  author  = {Gauss, Carl Friedrich},
  title   = {Disquisitiones generales circa superficies curvas},
  journal = {Commentationes Societatis Regiae Scientiarum Gottingensis},
  year    = {1827},
  volume  = {6},
  pages   = {99--146},
}
"#;

fn write_manuscript(root: &Path, journal: &str, authors_toml: &str) {
    let journal_extras = match journal {
        "mdpi" => "mdpi-journal = \"applsci\"\nmdpi-status = \"submit\"\n",
        _ => "",
    };

    std::fs::write(
        root.join("xpaper.toml"),
        format!(
            r#"[project]
title = ["Variational Discretization Across Curved Domains"]
short-title = "Variational Discretization"
abstract = "We test single-author and multi-author front matter across publisher profiles."
keywords = ["finite elements", "variational methods", "differential geometry"]
{authors_toml}
[build]
engine = "pdflatex"

[paper]
journal = "{journal}"
{journal_extras}funding = "This research received no external funding."
conflicts-of-interest = "The authors declare no competing interests."
data-availability = "All data are included in the manuscript."
"#
        ),
    )
    .unwrap();

    std::fs::write(root.join("references.bib"), SAMPLE_BIB).unwrap();
    std::fs::write(
        root.join("01-introduction.md"),
        "# Introduction {#sec:intro}\n\n\
         Differential geometry underlies curved surface discretizations [@gauss-1827].\n\n\
         $$\n\\kappa = k_1 k_2\n$$ {#eq:curvature}\n\n\
         Equation (@eq:curvature) defines Gaussian curvature.\n",
    )
    .unwrap();
}

fn has_texlive_tool(cmd: &str, arg: &str) -> bool {
    Command::new(cmd)
        .arg(arg)
        .output()
        .is_ok_and(|o| o.status.success())
}

fn latex_prereqs_present(journal: &str) -> bool {
    if !(has_texlive_tool("latexmk", "-v") && has_texlive_tool("pdflatex", "--version")) {
        return false;
    }
    if journal == "mdpi" && !has_texlive_tool("kpsewhich", "soul.sty") {
        return false;
    }
    if journal == "springer" && !has_texlive_tool("kpsewhich", "manyfoot.sty") {
        return false;
    }
    if journal == "wiley" && !has_texlive_tool("kpsewhich", "ulem.sty") {
        return false;
    }
    if journal == "springer-final"
        && !(has_texlive_tool("kpsewhich", "txfonts.sty")
            && has_texlive_tool("kpsewhich", "PTSans.sty")
            && has_texlive_tool("kpsewhich", "orcidlink.sty"))
    {
        return false;
    }
    true
}

#[test]
fn all_publishers_assemble_single_and_three_author_front_matter() {
    for (count_label, authors_toml, multi) in [
        ("one-author", ONE_AUTHOR_TOML, false),
        ("three-authors", THREE_AUTHORS_TOML, true),
    ] {
        for journal in ["elsevier", "mdpi", "springer", "springer-final", "wiley"] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            write_manuscript(root, journal, authors_toml);

            let config = Config::load(&root.join("xpaper.toml")).unwrap();
            let build_dir = root.join("build");
            std::fs::create_dir_all(&build_dir).unwrap();
            let discovered = discover::discover(root, &config).unwrap();

            let assembled = paper::build(
                root,
                &config,
                &build_dir,
                &BuildOptions::default(),
                &discovered.sections,
                &discovered.appendices,
            )
            .unwrap_or_else(|e| panic!("{journal} ({count_label}) assembly failed: {e:#}"));

            let tex = std::fs::read_to_string(&assembled.tex).unwrap();
            assert!(
                tex.contains("Ada M. Lovelace") || tex.contains(r"\fnm{Ada M.} \sur{Lovelace}"),
                "{journal} ({count_label}): missing first author\n{tex}"
            );
            assert!(
                tex.contains("Analytical Institute"),
                "{journal} ({count_label}): missing primary affiliation"
            );

            match journal {
                "elsevier" => {
                    assert!(tex.contains(r"\ead{a.lovelace@example.org}"));
                    assert!(tex.contains(r"\cortext[1]{Corresponding author}"));
                    assert!(tex.contains(r"\affiliation[1]{organization={Analytical Institute}"));
                    if multi {
                        assert!(tex.contains(r"\author[1,2]{Grace B. Hopper}"));
                        assert!(tex.contains(r"\author[2]{Emmy Noether}"));
                        assert!(tex.contains(r"\affiliation[2]{organization={Erlangen Center}"));
                    }
                }
                "mdpi" => {
                    assert!(tex.contains(r"\newcommand{\orcidauthorA}{0000-0001-2345-6789}"));
                    if multi {
                        assert!(
                            tex.contains(",moreauthors]"),
                            "expected MDPI moreauthors option:\n{tex}"
                        );
                        assert!(tex.contains(r"\newcommand{\orcidauthorB}{0000-0002-3456-7890}"));
                        assert!(tex.contains("Grace B. Hopper"));
                        assert!(tex.contains("Emmy Noether"));
                        assert!(tex.contains(r"\corres{Correspondence: a.lovelace@example.org"));
                    } else {
                        assert!(
                            tex.contains(",oneauthor]"),
                            "expected MDPI oneauthor option:\n{tex}"
                        );
                        assert!(!tex.contains(r"\corres{Correspondence:"));
                    }
                }
                "springer" => {
                    assert!(
                        tex.contains(r"\author*[1]{\fnm{Ada M.} \sur{Lovelace}}"),
                        "{tex}"
                    );
                    assert!(tex.contains(r"\affil*[1]{"));
                    if multi {
                        assert!(tex.contains(r"\author[1,2]{\fnm{Grace B.} \sur{Hopper}}"));
                        assert!(tex.contains(r"\author[2]{\fnm{Emmy} \sur{Noether}}"));
                        assert!(tex.contains(r"\affil[2]{"));
                    }
                }
                "springer-final" => {
                    assert!(
                        tex.contains(
                            r"Ada M. Lovelace\textsuperscript{1}\,\orcidlink{0000-0001-2345-6789}"
                        ),
                        "{tex}"
                    );
                    assert!(tex.contains(r"\springerEnvelope"));
                    if multi {
                        assert!(tex.contains(r"Grace B. Hopper\textsuperscript{1,2}"));
                        assert!(tex.contains(r"Emmy Noether\textsuperscript{2}"));
                    }
                }
                "wiley" => {
                    assert!(tex.contains(r"\author[1]{Ada M. Lovelace}"));
                    assert!(tex.contains(r"\address[1]{"));
                    if multi {
                        assert!(tex.contains(r"\author[1,2]{Grace B. Hopper}"));
                        assert!(tex.contains(r"\author[2]{Emmy Noether}"));
                        assert!(tex.contains(r"\address[2]{"));
                        assert!(
                            tex.contains(r"\authormark{LOVELACE A. M., HOPPER G. B., NOETHER E.}"),
                            "expected three-author Wiley authormark:\n{tex}"
                        );
                    }
                }
                _ => unreachable!(),
            }
        }
    }
}

#[test]
fn all_publishers_compile_single_and_three_author_manuscripts_when_texlive_available() {
    for (count_label, authors_toml) in [
        ("one-author", ONE_AUTHOR_TOML),
        ("three-authors", THREE_AUTHORS_TOML),
    ] {
        for journal in ["elsevier", "mdpi", "springer", "springer-final", "wiley"] {
            if !latex_prereqs_present(journal) {
                continue;
            }
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            write_manuscript(root, journal, authors_toml);

            let output = Command::new(env!("CARGO_BIN_EXE_xpaper"))
                .current_dir(root)
                .args(["build", "--clean", "--local-bib"])
                .output()
                .expect("failed to execute xpaper binary");
            let combined = format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                output.status.success(),
                "{journal} ({count_label}) build failed:\n{combined}"
            );

            let pdf_path = root.join("paper.pdf");
            assert!(
                pdf_path.is_file(),
                "{journal} ({count_label}): missing paper.pdf"
            );

            let log_bytes = std::fs::read(root.join("build/paper.log")).unwrap();
            let log = String::from_utf8_lossy(&log_bytes);
            let error_lines: Vec<&str> = log.lines().filter(|l| l.starts_with("! ")).collect();
            assert!(
                error_lines.is_empty(),
                "{journal} ({count_label}) LaTeX errors: {error_lines:?}"
            );
        }
    }
}
