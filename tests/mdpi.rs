//! Integration tests for the MDPI publisher profile (`journal = "mdpi"`).

use std::path::Path;

use xpaper::builder::BuildOptions;
use xpaper::config::Config;
use xpaper::discover;
use xpaper::paper;

const ONE_AUTHOR: &str = r#"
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
state = "LDN"
postcode = "WC1E"
country = "United Kingdom"
"#;

fn write_sample_paper(root: &Path, status: &str) {
    std::fs::write(
        root.join("xpaper.toml"),
        format!(
            r#"[project]
title = ["Clean-Room Mesh Generation Benchmark"]
short-title = "Mesh Benchmark"
abstract = "We evaluate clean-room mesh generators on held-out domains."
keywords = ["mesh generation", "quadrilateral meshing", "finite element method"]
{ONE_AUTHOR}
[build]
engine = "pdflatex"

[paper]
journal = "mdpi"
mdpi-journal = "applsci"
mdpi-status = "{status}"
appendix-from = 3
funding = "This research received no external funding."
data-availability = "Openly available at Zenodo."
conflicts-of-interest = "The author declares no conflicts of interest."
"#
        ),
    )
    .unwrap();

    std::fs::write(
        root.join("01-introduction.md"),
        "# Introduction {#sec:intro}\n\n\
         Mesh generation underpins finite element analysis [@shewchuk-1997].\n\
         See @eq:sj and @sec:appendix.\n\n\
         $$\nJ_s = \\frac{\\det \\bm{J}}{\\|\\bm{J}\\|_F}\n$$ {#eq:sj}\n",
    )
    .unwrap();

    std::fs::write(
        root.join("02-methods.md"),
        "# Methods {#sec:methods}\n\n\
         Following @sec:intro and @eq:sj, we test every generator.\n",
    )
    .unwrap();

    std::fs::write(
        root.join("03-appendix-metrics.md"),
        "# Metrics and Provenance {#sec:appendix}\n\n\
         Additional details referencing @eq:sj.\n",
    )
    .unwrap();
}

#[test]
fn mdpi_assembles_submit_and_accept_modes_with_backmatter_and_appendices() {
    for status in ["submit", "accept"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_sample_paper(root, status);

        let config = Config::load(&root.join("xpaper.toml")).unwrap();
        let build_dir = root.join("build");
        std::fs::create_dir_all(&build_dir).unwrap();

        let discovered = discover::discover(root, &config).unwrap();
        assert_eq!(discovered.sections.len(), 2);
        assert_eq!(discovered.appendices.len(), 1);

        let options = BuildOptions {
            draft: true,
            ..Default::default()
        };

        let assembled = paper::build(
            root,
            &config,
            &build_dir,
            &options,
            &discovered.sections,
            &discovered.appendices,
        )
        .unwrap();
        assert!(assembled.bibtex, "MDPI uses BibTeX via natbib");

        for asset in [
            "Definitions/mdpi.cls",
            "Definitions/mdpi.bst",
            "Definitions/journalnames.tex",
            "Definitions/logo-mdpi.pdf",
            "Definitions/logo-orcid.pdf",
            "Definitions/logo-updates.pdf",
            "Definitions/logo-ccby.pdf",
        ] {
            assert!(build_dir.join(asset).exists(), "{status}: missing {asset}");
        }

        let tex = std::fs::read_to_string(&assembled.tex).unwrap();
        assert!(
            tex.contains(&format!(
                r"\documentclass[applsci,article,{status},oneauthor]{{Definitions/mdpi}}"
            )),
            "{status}: unexpected documentclass line"
        );
        assert!(
            tex.contains(
                r"\keyword{mesh generation; quadrilateral meshing; finite element method}"
            )
        );
        assert!(tex.contains(r"\begin{mdpiappendices}"));
        assert!(tex.contains(r"\end{mdpiappendices}"));
        assert!(tex.contains(r"\funding{This research received no external funding.}"));
        assert!(tex.contains(r"\dataavailability{Openly available at Zenodo.}"));
        assert!(
            tex.contains(r"\conflictsofinterest{The author declares no conflicts of interest.}")
        );
        assert!(tex.contains(r"\begin{adjustwidth}{-\extralength}{0cm}"));
        assert!(tex.contains(r"\reftitle{References}"));
        assert!(tex.contains(r"\bibliography{references}"));
        assert!(tex.contains(r"\PublishersNote{}"));
        assert!(tex.contains(r"\end{adjustwidth}"));

        assert!(
            !tex.contains(r"\usepackage{lineno}"),
            "{status}: duplicate lineno package"
        );
        if status == "submit" {
            assert!(!tex.contains(r"\AtBeginDocument{\linenumbers}"));
        } else {
            assert!(tex.contains(r"\AtBeginDocument{\linenumbers}"));
        }

        let app_tex =
            std::fs::read_to_string(build_dir.join(&discovered.appendices[0].tex_name)).unwrap();
        assert!(app_tex.contains(r"\label[appendix]{sec:appendix}"));

        let intro_tex =
            std::fs::read_to_string(build_dir.join(&discovered.sections[0].tex_name)).unwrap();
        assert!(intro_tex.contains(r"\citep{shewchuk-1997}"));
    }
}

#[test]
fn mdpi_backmatter_wraps_urls_and_escapes_special_characters() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("xpaper.toml"),
        format!(
            r#"[project]
title = ["URL Escaping Test"]
abstract = "Test."
keywords = ["meshing"]
{ONE_AUTHOR}
[paper]
journal = "mdpi"
funding = "Grant #42 & 100% funded by agency_x."
data-availability = "Source code is available at https://github.com/example/mesher."
conflicts-of-interest = 'None (see \url{{https://example.com/coi_policy}}).'
"#
        ),
    )
    .unwrap();
    std::fs::write(root.join("01-intro.md"), "# Intro\n\nBody.\n").unwrap();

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
    .unwrap();
    let tex = std::fs::read_to_string(&assembled.tex).unwrap();

    assert!(tex.contains(r"\funding{Grant \#42 \& 100\% funded by agency\_x.}"));
    assert!(tex.contains(
        r"\dataavailability{Source code is available at \url{https://github.com/example/mesher}.}"
    ));
    assert!(
        tex.contains(r"\conflictsofinterest{None (see \url{https://example.com/coi_policy}).}")
    );
}
