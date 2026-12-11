//! Integration tests for the two-column final Springer profile (`journal = "springer-final"`).

use std::path::Path;
use std::process::Command;

use xpaper::builder::BuildOptions;
use xpaper::config::Config;
use xpaper::discover;
use xpaper::paper;

const SAMPLE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="80" viewBox="0 0 160 80">
  <rect x="4" y="4" width="152" height="72" fill="#f8fafc" stroke="#334155" stroke-width="2"/>
  <line x1="20" y1="60" x2="140" y2="20" stroke="#0f766e" stroke-width="2"/>
</svg>
"##;

const TWO_AUTHORS: &str = r#"
[[authors]]
name = "Ada M. Lovelace"
orcid = "0000-0001-2345-6789"
email = "a.lovelace@example.org"
affiliations = [1]
corresponding = true

[[authors]]
name = "Grace B. Hopper"
affiliations = [1, 2]

[[affiliations]]
id = 1
department = "Department of Mechanics"
organization = "Example University"
city = "London"
state = "LDN"
postcode = "WC1E"
country = "United Kingdom"

[[affiliations]]
id = 2
department = "Computing Division"
organization = "Institute of Numerical Analysis"
city = "Boston"
state = "MA"
postcode = "02115"
country = "USA"
"#;

const SAMPLE_BIB: &str = r#"
@article{shewchuk-1997,
  author  = {Shewchuk, Jonathan Richard},
  title   = {Adaptive Precision Floating-Point Arithmetic and Fast Robust Geometric Predicates},
  journal = {Discrete \& Computational Geometry},
  year    = {1997},
  volume  = {18},
  number  = {3},
  pages   = {305--363},
}
"#;

fn has_rsvg() -> bool {
    Command::new("rsvg-convert")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn write_sample_springer_final_paper(root: &Path) {
    std::fs::write(
        root.join("xpaper.toml"),
        format!(
            r#"[project]
title = ["Two-Column Evaluation of Coupled Finite Element Formulations"]
short-title = "Two-Column Coupled Formulations"
abstract = "We evaluate mixed finite element discretizations and two-column figure placement under shared geometric and algebraic accuracy checks."
keywords = ["finite elements", "mixed formulations", "consistent linearization", "quadrature"]
{TWO_AUTHORS}
[build]
engine = "pdflatex"

[paper]
journal = "springer-final"
springer-journal = "Computational Mechanics"
appendix-from = 3
funding = "This research received no external funding."
conflicts-of-interest = "The authors declare no competing interests."
data-availability = "Benchmark data are archived at https://example.org/mesh_data."
code-availability = "Source code is available at https://github.com/example/mesher."
author-contributions = "Both authors contributed equally."
"#
        ),
    )
    .unwrap();

    std::fs::write(root.join("references.bib"), SAMPLE_BIB).unwrap();

    let figures_dir = root.join("figures");
    std::fs::create_dir_all(&figures_dir).unwrap();
    let fig_ext = if has_rsvg() { "svg" } else { "pdf" };
    for stem in ["fig01_col", "fig02_a", "fig02_b", "fig03_app"] {
        if fig_ext == "svg" {
            std::fs::write(figures_dir.join(format!("{stem}.svg")), SAMPLE_SVG).unwrap();
        } else {
            std::fs::write(
                figures_dir.join(format!("{stem}.pdf")),
                b"%PDF-1.4\n%%EOF\n",
            )
            .unwrap();
        }
    }

    std::fs::create_dir_all(root.join("tables")).unwrap();
    std::fs::write(
        root.join("tables/summary.tex"),
        "\\begin{tabular}{@{}lcc@{}}\n\\toprule\nMethod & Cells & Min SJ \\\\\n\\midrule\nAlpha & 120 & 0.84 \\\\\n\\bottomrule\n\\end{tabular}\n",
    )
    .unwrap();

    std::fs::write(
        root.join("01-introduction.md"),
        format!(
            "# Introduction {{#sec:intro}}\n\n\
             Mesh generation underpins finite element analysis [@shewchuk-1997]. \
             @Fig:single fits inside one column, @Fig:pair:a and @Fig:pair:b span both columns, \
             @Eq:sj defines the scaled Jacobian, @tbl:summary spans both columns, \
             and @sec:appendix records supplementary metrics.\n\n\
             $$\nJ_s = \\frac{{\\det \\bm{{J}}}}{{\\|\\bm{{J}}\\|_F}}\n$$ {{#eq:sj}}\n\n\
             ![Single-column domain schematic.](figures/fig01_col.{fig_ext}){{#fig:single width=90%}}\n"
        ),
    )
    .unwrap();

    std::fs::write(
        root.join("02-results.md"),
        format!(
            "# Results {{#sec:results}}\n\n\
             Summary metrics appear in @tbl:summary and @Fig:pair.\n\n\
             ```{{lang=tex-table-wide\n\
             caption=\"Wide two-column summary metrics.\"\n\
             label=\"tbl:summary\"\n\
             include=\"tables/summary.tex\"\n\
             }}\n```\n\n\
             ![(a)](figures/fig02_a.{fig_ext})\n\
             ![(b)](figures/fig02_b.{fig_ext})\n\
             {{#fig:pair .wide cols=2 caption=\"Paired two-column results showing (a) baseline convergence and (b) refined mesh accuracy.\"}}\n"
        ),
    )
    .unwrap();

    std::fs::write(
        root.join("03-appendix-metrics.md"),
        format!(
            "# Supplementary Metrics {{#sec:appendix}}\n\n\
             Additional details referencing @eq:sj, @fig:pair, @fig:app-wide, and @eq:app-metric.\n\n\
             $$\nQ_a = 1 - J_s\n$$ {{#eq:app-metric}}\n\n\
             ![Wide appendix schematic.](figures/fig03_app.{fig_ext}){{#fig:app-wide .wide width=75%}}\n"
        ),
    )
    .unwrap();
}

#[test]
fn springer_final_assembles_two_column_layout_with_wide_floats_and_multi_panels() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_sample_springer_final_paper(root);

    let config = Config::load(&root.join("xpaper.toml")).unwrap();
    let build_dir = root.join("build");
    std::fs::create_dir_all(&build_dir).unwrap();

    let discovered = discover::discover(root, &config).unwrap();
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
    assert!(assembled.bibtex);

    for asset in ["springer-final.cls", "sn-mathphys-num.bst", "sn-basic.bst"] {
        assert!(build_dir.join(asset).exists(), "missing {asset}");
    }

    let tex = std::fs::read_to_string(&assembled.tex).unwrap();
    assert!(tex.contains(r"\documentclass{springer-final}"));
    assert!(tex.contains(r"\springerjournal{Computational Mechanics}"));
    assert!(tex.contains(r"\usepackage[switch]{lineno}"));
    assert!(tex.contains(r"Ada M. Lovelace\textsuperscript{1}\,\orcidlink{0000-0001-2345-6789} \textperiodcentered\ Grace B. Hopper\textsuperscript{1,2}"));
    assert!(tex.contains(r"\springerEnvelope"));
    assert!(tex.contains(r"finite elements \textperiodcentered\ mixed formulations"));
    assert!(tex.contains(r"\begin{table*}[!t]"));
    assert!(tex.contains(r"\begin{figure*}[!t]"));
    assert!(tex.contains(r"\begin{minipage}[b]{0.486\linewidth}"));
    assert!(tex.contains(r"\section*{Declarations}"));
    assert!(!tex.contains(r"\input{"));
}

#[test]
fn springer_final_compiles_clean_and_draft_when_tex_live_is_available() {
    let has_latexmk = Command::new("latexmk")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    let has_times = Command::new("kpsewhich")
        .arg("txfonts.sty")
        .output()
        .is_ok_and(|o| o.status.success());
    let has_ptsans = Command::new("kpsewhich")
        .arg("PTSans.sty")
        .output()
        .is_ok_and(|o| o.status.success());
    let has_orcid = Command::new("kpsewhich")
        .arg("orcidlink.sty")
        .output()
        .is_ok_and(|o| o.status.success());
    if !(has_latexmk && has_times && has_ptsans && has_orcid && has_rsvg()) {
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_sample_springer_final_paper(root);
    let config = Config::load(&root.join("xpaper.toml")).unwrap();

    // Verify clean -> draft -> final sequence in the same workspace (without --clean between draft and final).
    for args in [
        &["build", "--clean", "--local-bib"][..],
        &["build", "--draft", "--local-bib"][..],
        &["build", "--local-bib"][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_xpaper"))
            .current_dir(root)
            .args(args)
            .output()
            .expect("failed to execute xpaper binary");
        let combined_out = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.status.success(),
            "springer-final build failed ({args:?}):\n{combined_out}"
        );

        let pdf_path = root.join(config.pdf_name());
        assert!(pdf_path.is_file(), "{args:?}: PDF not produced");
    }
}
