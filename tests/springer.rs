//! Integration tests for the Springer Nature publisher profile (`journal = "springer"`).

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

fn write_sample_springer_paper(root: &Path, extra_paper_toml: &str) {
    std::fs::write(
        root.join("xpaper.toml"),
        format!(
            r#"[project]
title = ["Comparative Evaluation of Mesh Generation Algorithms"]
short-title = "Evaluation of Mesh Generators"
abstract = "We evaluate two-dimensional and three-dimensional mesh generation algorithms under shared geometric and topological validity gates."
keywords = ["mesh generation", "quadrilateral meshing", "finite element analysis", "Delaunay triangulation"]
{ONE_AUTHOR}
[build]
engine = "pdflatex"

[paper]
journal = "springer"
appendix-from = 3
funding = "This research received no external funding."
conflicts-of-interest = "The author declares no competing interests."
data-availability = "Benchmark data are archived at https://example.org/mesh_data."
code-availability = "Source code is available at https://github.com/example/mesher."
author-contributions = "The author performed all work."
{extra_paper_toml}"#
        ),
    )
    .unwrap();

    std::fs::write(root.join("references.bib"), SAMPLE_BIB).unwrap();

    let figures_dir = root.join("figures");
    std::fs::create_dir_all(&figures_dir).unwrap();
    let fig_ext = if has_rsvg() { "svg" } else { "pdf" };
    if fig_ext == "svg" {
        std::fs::write(figures_dir.join("fig01_domain.svg"), SAMPLE_SVG).unwrap();
        std::fs::write(figures_dir.join("fig02_appendix.svg"), SAMPLE_SVG).unwrap();
    } else {
        std::fs::write(figures_dir.join("fig01_domain.pdf"), b"%PDF-1.4\n%%EOF\n").unwrap();
        std::fs::write(figures_dir.join("fig02_appendix.pdf"), b"%PDF-1.4\n%%EOF\n").unwrap();
    }

    std::fs::write(
        root.join("01-introduction.md"),
        format!(
            "# Introduction {{#sec:intro}}\n\n\
             Mesh generation underpins finite element analysis [@shewchuk-1997]. \
             @Fig:domain illustrates the domain, and @fig:domain confirms its layout. \
             @Eq:sj defines the scaled Jacobian, @tbl:summary lists summary metrics, \
             and @sec:appendix records supplementary metrics.\n\n\
             $$\nJ_s = \\frac{{\\det \\bm{{J}}}}{{\\|\\bm{{J}}\\|_F}}\n$$ {{#eq:sj}}\n\n\
             ![Target domain schematic.](figures/fig01_domain.{fig_ext}){{#fig:domain width=70%}}\n"
        ),
    )
    .unwrap();

    std::fs::write(
        root.join("02-results.md"),
        "# Results {#sec:results}\n\n\
         Summary metrics appear in @tbl:summary and @tbl:botrule.\n\n\
         ```{=latex}\n\
         \\begin{table}[h]\n\
         \\caption{Summary metrics using booktabs bottomrule.}\\label{tbl:summary}\n\
         \\begin{tabular}{@{}lcc@{}}\n\
         \\toprule\n\
         Method & Cells & Min SJ \\\\\n\
         \\midrule\n\
         Alpha & 120 & 0.84 \\\\\n\
         \\bottomrule\n\
         \\end{tabular}\n\
         \\end{table}\n\
         ```\n\n\
         ```{=latex}\n\
         \\begin{table}[h]\n\
         \\caption{Summary metrics using Springer botrule.}\\label{tbl:botrule}\n\
         \\begin{tabular}{@{}lcc@{}}\n\
         \\toprule\n\
         Method & Cells & Min SJ \\\\\n\
         \\midrule\n\
         Beta & 140 & 0.88 \\\\\n\
         \\botrule\n\
         \\end{tabular}\n\
         \\end{table}\n\
         ```\n",
    )
    .unwrap();

    std::fs::write(
        root.join("03-appendix-metrics.md"),
        format!(
            "# Supplementary Metrics {{#sec:appendix}}\n\n\
             Additional details referencing @eq:sj, @fig:domain, @fig:app-domain, \
             @tbl:app-summary, and @eq:app-metric.\n\n\
             $$\nQ_a = 1 - J_s\n$$ {{#eq:app-metric}}\n\n\
             ![Appendix atlas schematic.](figures/fig02_appendix.{fig_ext}){{#fig:app-domain width=70%}}\n\n\
             ```{{=latex}}\n\
             \\begin{{table}}[h]\n\
             \\caption{{Appendix supplementary metrics.}}\\label{{tbl:app-summary}}\n\
             \\begin{{tabular}}{{@{{}}lcc@{{}}}}\n\
             \\toprule\n\
             Case & Cells & Min SJ \\\\\n\
             \\midrule\n\
             Appendix-1 & 64 & 0.91 \\\\\n\
             \\botrule\n\
             \\end{{tabular}}\n\
             \\end{{table}}\n\
             ```\n"
        ),
    )
    .unwrap();
}

#[test]
fn springer_assembles_single_file_with_flat_figures_macros_and_declarations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_sample_springer_paper(root, "springer-options = \"referee\"\n");
    std::fs::write(
        root.join("macros.tex"),
        "\\newcommand{\\customop}{\\operatorname{op}}\n",
    )
    .unwrap();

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
    assert!(assembled.bibtex, "Springer uses BibTeX via natbib");

    for asset in ["sn-jnl.cls", "sn-mathphys-num.bst", "sn-basic.bst"] {
        assert!(build_dir.join(asset).exists(), "missing {asset}");
    }
    assert!(
        build_dir.join("fig01_domain.pdf").is_file(),
        "expected flat build/fig01_domain.pdf"
    );

    let tex = std::fs::read_to_string(&assembled.tex).unwrap();
    assert!(tex.contains(r"\newcommand{\customop}{\operatorname{op}}"));
    assert!(
        tex.contains(r"\documentclass[pdflatex,referee,lineno,sn-mathphys-num]{sn-jnl}"),
        "unexpected documentclass line"
    );
    assert!(
        !tex.contains(r"\usepackage{lineno}"),
        "must not inject duplicate lineno package"
    );
    assert!(
        !tex.contains(r"\input{"),
        "Springer submission paper.tex must contain zero \\input{{...}} commands"
    );
    assert!(tex.contains(r"{fig01_domain.pdf}"));
    assert!(!tex.contains(r"{figures/"));

    let backmatter_pos = tex.find(r"\backmatter").expect("missing \\backmatter");
    let decl_pos = tex
        .find(r"\section*{Declarations}")
        .expect("missing Declarations");
    let app_pos = tex.find(r"\begin{appendices}").expect("missing appendices");
    let end_app_pos = tex
        .find(r"\end{appendices}")
        .expect("missing end appendices");
    let bib_pos = tex
        .find(r"\bibliography{references}")
        .expect("missing bibliography");
    let clearpage_pos = tex[end_app_pos..bib_pos]
        .find(r"\clearpage")
        .map(|offset| end_app_pos + offset)
        .expect("missing \\clearpage before \\bibliography{references}");
    assert!(
        backmatter_pos < decl_pos
            && decl_pos < app_pos
            && app_pos < end_app_pos
            && end_app_pos < clearpage_pos
            && clearpage_pos < bib_pos
    );

    assert!(tex.contains(r"\textbf{Funding:} This research received no external funding."));
    assert!(
        tex.contains(r"\textbf{Competing interests:} The author declares no competing interests.")
    );
    assert!(tex.contains(r"\textbf{Ethics approval and consent to participate:} Not applicable."));
    assert!(tex.contains(
        r"\textbf{Data availability:} Benchmark data are archived at \url{https://example.org/mesh_data}."
    ));
    assert!(tex.contains(
        r"\textbf{Code availability:} Source code is available at \url{https://github.com/example/mesher}."
    ));
    assert!(tex.contains(r"\textbf{Author contribution:} The author performed all work."));
    assert!(tex.contains(r"\label[appendix]{sec:appendix}"));
    assert!(tex.contains(r"\citep{shewchuk-1997}"));
}

#[test]
fn springer_compiles_clean_and_draft_when_tex_live_is_available() {
    let has_latexmk = Command::new("latexmk")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    let has_manyfoot = Command::new("kpsewhich")
        .arg("manyfoot.sty")
        .output()
        .is_ok_and(|o| o.status.success());
    if !(has_latexmk && has_manyfoot && has_rsvg()) {
        return;
    }

    for draft in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_sample_springer_paper(root, "");

        let config = Config::load(&root.join("xpaper.toml")).unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xpaper"));
        cmd.current_dir(root)
            .args(["build", "--clean", "--local-bib"]);
        if draft {
            cmd.arg("--draft");
        }
        let output = cmd.output().expect("failed to execute xpaper binary");
        let combined_out = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.status.success(),
            "Springer build failed (draft={draft}):\n{combined_out}"
        );

        let pdf_path = root.join(config.pdf_name());
        assert!(pdf_path.is_file(), "draft={draft}: PDF not produced");

        let build_dir = root.join("build");
        let log = std::fs::read_to_string(build_dir.join("paper.log")).unwrap();
        let error_lines: Vec<&str> = log.lines().filter(|l| l.starts_with("! ")).collect();
        assert!(
            error_lines.is_empty(),
            "draft={draft}: LaTeX errors in paper.log: {error_lines:?}"
        );
        let overfull: Vec<&str> = log
            .lines()
            .filter(|l| l.contains(r"Overfull \hbox"))
            .collect();
        assert!(
            overfull.is_empty(),
            "draft={draft}: Overfull \\hbox warnings: {overfull:?}"
        );

        if let Ok(output) = Command::new("pdftotext").arg(&pdf_path).arg("-").output()
            && output.status.success()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            assert!(text.contains("[1]"), "draft={draft}: missing citation [1]");
            assert!(
                text.contains("Figure 1") && text.contains("Fig. 1"),
                "draft={draft}: missing cleveref figure labels"
            );
            assert!(text.contains("Equation (1)"));
            assert!(text.contains("Table 1"));
            assert!(text.contains("Appendix A"));
            assert!(text.contains("Declarations"));
            assert!(text.contains("Fig. A1"));
            assert!(text.contains("Table A1"));
        }
    }
}

#[test]
fn springer_rejects_unresolved_input_in_single_file_submission() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_sample_springer_paper(root, "");

    let intro_path = root.join("01-introduction.md");
    let mut intro = std::fs::read_to_string(&intro_path).unwrap();
    intro.push_str("\n```{=latex}\n\\input{extra_macros.tex}\n```\n");
    std::fs::write(&intro_path, intro).unwrap();

    let config = Config::load(&root.join("xpaper.toml")).unwrap();
    let build_dir = root.join("build");
    std::fs::create_dir_all(&build_dir).unwrap();

    let discovered = discover::discover(root, &config).unwrap();

    let Err(err) = paper::build(
        root,
        &config,
        &build_dir,
        &BuildOptions::default(),
        &discovered.sections,
        &discovered.appendices,
    ) else {
        panic!("expected single-file submission to reject \\input{{...}}");
    };
    let msg = format!("{err:#}");
    assert!(
        msg.contains(r"\input{") && msg.contains("single-file"),
        "expected single-file \\input{{ rejection error, got: {msg}"
    );
}
