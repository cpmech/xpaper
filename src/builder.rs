//! The shared build pipeline.
//!
//! Assembles the paper's LaTeX, converts Markdown, copies assets, stages the
//! bibliography, and invokes `latexmk`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{Context, Result};

use crate::config::{Citations, Config, Engine};
use crate::diag;
use crate::{bib, discover, figures, markdown, preprocess};

/// How a build should behave.
#[derive(Clone, Debug, Default)]
pub struct BuildOptions {
    /// Override the build directory.
    pub build_dir: Option<PathBuf>,
    /// Empty the build directory first.
    pub clean: bool,
    /// Generate the LaTeX and stop, without running the engine.
    pub tex_only: bool,
    /// Which journal profile to use.
    pub journal: Option<String>,
    /// Override `[build] engine`, for the one build.
    pub engine: Option<Engine>,
    /// Add line numbers, overriding draft mode defaults.
    pub draft: bool,
    /// Tighten the spacing of lists.
    pub tightlist: bool,
    /// Use `<root>/references.bib` instead of the shared user bibliography.
    pub local_bib: bool,
    /// Stop the engine after one pass, for a section preview that can wait a
    /// save for cross-references moved by the last edit.
    pub fast: bool,
}

/// What a document builder produced.
pub struct Assembled {
    /// The generated `.tex` file.
    pub tex: PathBuf,
    /// Run BibTeX as part of the engine invocation.
    pub bibtex: bool,
    /// Where the PDF is copied, relative to the project root. Absent means
    /// `paper.pdf`.
    pub output: Option<String>,
}

/// Run a build.
pub fn run(root: &Path, config: &Config, options: &BuildOptions) -> Result<PathBuf> {
    let build_dir = resolve_build_dir(root, config, options)?;
    prepare_build_dir(&build_dir, root, options.clean)?;

    let paper = discover::discover(root, config)?;
    let assembled = crate::paper::build(
        root,
        config,
        &build_dir,
        options,
        &paper.sections,
        &paper.appendices,
    )?;

    finish(root, config, options, &build_dir, assembled)
}

/// Write the PDF, unless only the LaTeX was wanted.
pub(crate) fn finish(
    root: &Path,
    config: &Config,
    options: &BuildOptions,
    build_dir: &Path,
    assembled: Assembled,
) -> Result<PathBuf> {
    if options.tex_only {
        return Ok(assembled.tex);
    }

    run_engine(root, config, options, build_dir, &assembled)
}

/// The engine for this build, which the command line may override.
pub(crate) fn options_engine(config: &Config, options: &BuildOptions) -> crate::config::Engine {
    options.engine.unwrap_or(config.build.engine)
}

/// Where the build happens.
pub(crate) fn resolve_build_dir(
    root: &Path,
    config: &Config,
    options: &BuildOptions,
) -> Result<PathBuf> {
    let dir = options
        .build_dir
        .clone()
        .unwrap_or_else(|| config.build_dir());

    let dir = if dir.is_absolute() {
        dir
    } else {
        root.join(dir)
    };

    // Absolute, because this path reaches pdflatex through the `.latexmkrc` the
    // build directory gets, and latexmk reads that file with the build directory
    // as its working directory: a `build/` made relative to the project root
    // would name `build/build/` from there. The default `xpaper.toml` is the one
    // that hits it, since `Config::root` is then `"."`.
    Ok(std::path::absolute(&dir).unwrap_or(dir))
}

/// A file naming the project a build directory belongs to.
///
/// An absolute build directory can be shared by two projects, and then one
/// project's generated `.tex` and PDF silently stand in for another's -- the
/// engine sees a document it has already built and writes nothing. Recording
/// who owns the directory turns that into an error.
const OWNER: &str = ".xpaper-owner";

pub(crate) fn prepare_build_dir(dir: &Path, root: &Path, clean: bool) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;

    let owner = dir.join(OWNER);
    let mine = std::fs::canonicalize(root)
        .unwrap_or_else(|_| root.to_path_buf())
        .display()
        .to_string();

    if let Ok(theirs) = std::fs::read_to_string(&owner)
        && theirs.trim() != mine
    {
        anyhow::bail!(
            "the build directory {} belongs to another project ({});\n\
             give this one its own [build] dir, or remove that directory",
            dir.display(),
            theirs.trim()
        );
    }

    if !clean {
        return Ok(());
    }

    std::fs::write(&owner, &mine).with_context(|| format!("cannot write {}", owner.display()))?;

    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            std::fs::remove_dir_all(&path)
                .with_context(|| format!("cannot remove {}", path.display()))?;
        } else {
            std::fs::remove_file(&path)
                .with_context(|| format!("cannot remove {}", path.display()))?;
        }
    }

    Ok(())
}

/// Preprocess a Markdown file before Markdown-to-LaTeX conversion.
///
/// The expanded document is written next to the generated LaTeX, where it can
/// be inspected when something looks wrong.
pub fn prepare_markdown(root: &Path, build_dir: &Path, source: &Path) -> Result<PathBuf> {
    let text = std::fs::read_to_string(source)
        .with_context(|| format!("cannot read {}", source.display()))?;

    let expanded = preprocess::run(&text, root)?;

    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "document".to_string());
    let path = build_dir.join(format!("{stem}.pre.md"));

    std::fs::write(&path, expanded).with_context(|| format!("cannot write {}", path.display()))?;

    Ok(path)
}

/// Convert a prepared Markdown file into LaTeX using the built-in writer.
pub fn convert(
    config: &Config,
    root: &Path,
    options: &BuildOptions,
    source: &Path,
    tex: &Path,
) -> Result<()> {
    markdown::convert(source, tex, &markdown_options(config, root, options))
}

/// The Markdown writer's settings.
///
/// Display mathematics without a label is numbered, and the citation command is
/// read from the assembled journal template and class/package files.
fn markdown_options(config: &Config, root: &Path, options: &BuildOptions) -> markdown::Options {
    markdown::Options {
        raw_commands: project_macros(config, root),
        citations: Citations::from_preamble(&preamble(config, root, options)),
        number_display_math: true,
        ..Default::default()
    }
}

/// A document's preamble: the journal's template and the class and package
/// files it supplies.
///
/// The class files matter, not just the template: `USG.cls` loads NJDnatbib
/// itself, so a Wiley paper's template never names natbib and natbib is still
/// the pipeline that prints its citations.
pub(crate) fn preamble(config: &Config, _root: &Path, options: &BuildOptions) -> String {
    let Ok((_, journal)) = config.journal(options.journal.as_deref()) else {
        return String::new();
    };

    let mut text = journal.template.to_string();
    for (file, contents) in journal.files {
        if is_class_or_package(file) {
            text.push_str(&String::from_utf8_lossy(contents));
        }
    }

    text
}

/// The commands defined in `xpaper`'s bundled `commands.tex` plus optional
/// `macros.tex` beside `xpaper.toml`.
fn project_macros(config: &Config, root: &Path) -> std::collections::BTreeSet<String> {
    let sources = config.sources();
    let mut names = markdown::syntax::collect_macro_names(crate::assets::COMMANDS_TEX);

    for file in &sources.if_present {
        if file.extension().is_none_or(|ext| ext != "tex") {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(root.join(file)) {
            names.extend(markdown::syntax::collect_macro_names(&text));
        }
    }

    names
}

/// Convert one Markdown file and stage its figures.
#[allow(clippy::too_many_arguments)]
pub fn build_section(
    root: &Path,
    config: &Config,
    options: &BuildOptions,
    build_dir: &Path,
    markdown: &Path,
    tex_name: &str,
    figures_dir: &Path,
    figures_name: &str,
) -> Result<PathBuf> {
    let tex = build_dir.join(tex_name);
    if let Some(parent) = tex.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }

    let source = prepare_markdown(root, build_dir, markdown)?;
    convert(config, root, options, &source, &tex)?;

    if figures_name.is_empty() {
        figures::stage_flat(figures_dir, &tex, crate::layout::FIGURES, build_dir)?;
    } else {
        figures::stage_dir(figures_dir, crate::layout::FIGURES, build_dir)?;
    }
    Ok(tex)
}

/// Copy one file into the build directory, under its own name.
pub fn copy_file(root: &Path, file: &Path, build_dir: &Path) -> Result<()> {
    let src = if file.is_absolute() {
        file.to_path_buf()
    } else {
        root.join(file)
    };

    let name = src
        .file_name()
        .with_context(|| format!("{} has no file name", src.display()))?;
    let dest = build_dir.join(name);

    std::fs::copy(&src, &dest)
        .with_context(|| format!("cannot copy {} to {}", src.display(), dest.display()))?;

    Ok(())
}

/// Copy bundled assets, stage `references.bib`, and copy present optional files
/// into `build_dir`.
pub fn copy_assets(root: &Path, config: &Config, build_dir: &Path, local_bib: bool) -> Result<()> {
    for (name, contents) in crate::assets::bundled() {
        let dest = build_dir.join(name);
        std::fs::write(&dest, contents)
            .with_context(|| format!("cannot write {}", dest.display()))?;
    }

    bib::stage_references(root, build_dir, local_bib)?;

    let sources = config.sources();
    for file in &sources.if_present {
        if root.join(file).exists() {
            copy_file(root, file, build_dir)?;
        }
    }

    Ok(())
}

/// The preamble fragments the `--draft` and `--tightlist` flags select.
///
/// A preamble opts in by carrying the placeholder; one that does not simply
/// ignores them, which keeps the default output byte for byte what it was.
pub fn fragments(options: &BuildOptions) -> std::collections::BTreeMap<String, String> {
    let mut values = std::collections::BTreeMap::new();

    values.insert(
        "linenumbers".to_string(),
        if options.draft {
            "\\usepackage{lineno}\n\\linenumbers\n".to_string()
        } else {
            String::new()
        },
    );

    values.insert(
        "tightlist".to_string(),
        if options.tightlist {
            TIGHT_LIST.to_string()
        } else {
            "\\providecommand{\\tightlist}{}\n".to_string()
        },
    );

    values
}

/// Tight lists emit `\tightlist` between items; with `paralist`, this macro
/// compresses item spacing.
const TIGHT_LIST: &str = "\\providecommand{\\tightlist}{\\setlength{\\itemsep}{0pt}\\setlength{\\parskip}{0pt}}\n\
\\usepackage{paralist}\n\
  \\let\\itemize\\compactitem\n\
  \\let\\enditemize\\endcompactitem\n\
  \\let\\enumerate\\compactenum\n\
  \\let\\endenumerate\\endcompactenum\n\
  \\let\\description\\compactdesc\n\
  \\let\\enddescription\\endcompactdesc\n\
  \\pltopsep=0.1em\n\
  \\plitemsep=1pt\n\
  \\plparsep=1pt\n\
  \\setlength{\\itemindent}{0pt}\n\
  \\setlength{\\leftmargini}{1.5em}\n\
  \\setlength{\\leftmarginii}{1.2em}\n\
  \\setlength{\\labelsep}{0.4em}\n";

/// Run the engine, and copy the PDF back to the project.
pub(crate) fn run_engine(
    root: &Path,
    config: &Config,
    options: &BuildOptions,
    build_dir: &Path,
    assembled: &Assembled,
) -> Result<PathBuf> {
    run_latexmk(config, options, build_dir, assembled)?;

    let stem = document_stem(&assembled.tex, config);
    let built = build_dir.join(format!("{stem}.pdf"));
    if !built.is_file() {
        anyhow::bail!("the engine produced no PDF");
    }

    let output = assembled
        .output
        .clone()
        .unwrap_or_else(|| config.pdf_name().to_string());
    let destination = root.join(output);
    std::fs::copy(&built, &destination)
        .with_context(|| format!("cannot write {}", destination.display()))?;

    Ok(destination)
}

/// The stem a document is typeset under: its own file name.
///
/// The engine writes the PDF, the `.aux` and the cached pdfLaTeX format under
/// this name, so a section preview or equations document uses its own name
/// rather than evicting `paper.pdf`'s `.aux` or cached format.
fn document_stem(tex: &Path, config: &Config) -> String {
    tex.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| config.stem().to_string())
}

/// Whether a publisher file is LaTeX source, whose text says which bibliography
/// package the document will actually use.
///
/// `USG.cls` loads NJDnatbib itself, so a Wiley paper's template need never name
/// natbib for natbib to be the pipeline that prints its citations. A `.bst` is not
/// source: one that happens to mention a package must not decide this.
fn is_class_or_package(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        extension.eq_ignore_ascii_case("cls") || extension.eq_ignore_ascii_case("sty")
    })
}

/// The `.latexmkrc` a build directory needs.
///
/// The `xdvipdfmx` line keeps XeLaTeX's `.xdv` conversion quiet. `format` is
/// handed to `pdflatex` via `%O`, and `cap` adds the one-pass limit `--fast`
/// asks for.
fn latexmkrc(cap: bool, format: Option<&str>) -> String {
    let mut text = String::from("$xdvipdfmx = \"xdvipdfmx -q -E -o %D %O %S\";\n");

    if let Some(format) = format {
        text.push_str(&format!("$pdflatex = 'pdflatex {format} %O %S';\n"));
    }

    if cap {
        text.push_str("$max_repeat = 1;\n");
    }

    text
}

/// Where a document's preamble ends and its body begins.
pub(crate) fn split_at_document(text: &str) -> Option<(&str, &str)> {
    let marker = "\\begin{document}";
    let at = text.find(marker)?;
    Some((&text[..at], &text[at..]))
}

/// The files a preamble inputs, by name.
fn input_names(preamble: &str) -> Vec<String> {
    let mut names = Vec::new();

    for command in ["\\input{", "\\include{"] {
        let mut rest = preamble;
        while let Some(at) = rest.find(command) {
            rest = &rest[at + command.len()..];
            if let Some(end) = rest.find('}') {
                names.push(rest[..end].to_string());
                rest = &rest[end..];
            }
        }
    }

    names
}

/// A digest of everything a preamble is made of: its own text, and the contents
/// of the files it inputs.
fn preamble_digest(preamble: &str, build_dir: &Path) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    preamble.hash(&mut hasher);

    for name in input_names(preamble) {
        name.hash(&mut hasher);
        if let Ok(text) = std::fs::read_to_string(build_dir.join(&name)) {
            text.hash(&mut hasher);
        }
    }

    hasher.finish()
}

/// Make, or reuse, a pdfLaTeX format holding the document's preamble, and leave
/// the assembled `.tex` as the body latexmk compiles against it.
fn cached_format(
    config: &Config,
    options: &BuildOptions,
    build_dir: &Path,
    assembled: &Assembled,
) -> Option<String> {
    if options_engine(config, options) != Engine::PdfLatex {
        return None;
    }

    let text = std::fs::read_to_string(&assembled.tex).ok()?;
    let (preamble, body) = split_at_document(&text)?;

    let stem = document_stem(&assembled.tex, config);
    let format = build_dir.join(format!("{stem}fmt.fmt"));
    let digest_file = build_dir.join(format!("{stem}fmt.digest"));
    let digest = preamble_digest(preamble, build_dir).to_string();

    let cached = format.is_file()
        && std::fs::read_to_string(&digest_file).is_ok_and(|saved| saved == digest);

    if !cached {
        let source = build_dir.join(format!("{stem}fmt.tex"));
        std::fs::write(&source, format!("{preamble}\n\\dump\n")).ok()?;

        let status = std::process::Command::new("pdflatex")
            .arg("-ini")
            .arg("-interaction=batchmode")
            .arg(format!("-jobname={stem}fmt"))
            .arg(format!("&pdflatex {stem}fmt.tex"))
            .current_dir(build_dir)
            .status()
            .ok()?;

        if !status.success() || !format.is_file() {
            return None;
        }

        let _ = std::fs::remove_file(build_dir.join(format!("{stem}fmt.log")));
        std::fs::write(&digest_file, digest).ok()?;
    }

    std::fs::write(&assembled.tex, body).ok()?;

    Some(format!("-fmt=\"{}\"", format.display()))
}

/// Write `.latexmkrc` and run it.
fn run_latexmk(
    config: &Config,
    options: &BuildOptions,
    build_dir: &Path,
    assembled: &Assembled,
) -> Result<()> {
    let cap = options.fast
        && build_dir
            .join(format!("{}.aux", document_stem(&assembled.tex, config)))
            .is_file();
    let format = cached_format(config, options, build_dir, assembled);
    write_latexmkrc(build_dir, cap, format.as_deref())?;

    let target = assembled
        .tex
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| config.tex_name().to_string());

    println!("... running latexmk ({target}) ...");
    run_latexmk_target(config, options, build_dir, &target, assembled.bibtex)
}

/// Write the `.latexmkrc` a build directory needs.
fn write_latexmkrc(build_dir: &Path, cap: bool, format: Option<&str>) -> Result<()> {
    let path = build_dir.join(".latexmkrc");
    std::fs::write(&path, latexmkrc(cap, format))
        .with_context(|| format!("cannot write {}", path.display()))
}

/// Typeset one document in the build directory with the engine itself, once.
///
/// `latexmk` earns its keep on the project's own document: it converges the
/// cross-references and runs the bibliography tool. On a document that has
/// neither it converges all the same, in three passes over the same pages. The
/// equations the editor previews are isolated from one another, so one pass is
/// all there is to do.
pub(crate) fn run_engine_once(
    config: &Config,
    options: &BuildOptions,
    build_dir: &Path,
    target: &str,
) -> Result<()> {
    let engine = options_engine(config, options);
    let started = Instant::now();
    println!("... running {} ({target}) ...", engine.name());

    let output = Command::new(engine.name())
        .arg("-shell-escape")
        .arg("-halt-on-error")
        .arg("-file-line-error")
        .arg("-interaction=batchmode")
        .arg(target)
        .current_dir(build_dir)
        .output()
        .with_context(|| format!("cannot run {}; is TeX Live installed?", engine.name()))?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    let filtered = diag::filter_noise(&stderr, diag::IGNORED_NOISE);
    if !filtered.trim().is_empty() {
        eprintln!("{filtered}");
    }

    let elapsed = started.elapsed().as_secs_f64();
    println!("... the engine finished in {elapsed:.1}s ...");

    let stem = Path::new(target)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| config.stem().to_string());
    let log = build_dir.join(format!("{stem}.log"));

    if !output.status.success() {
        anyhow::bail!("the engine failed (see {}){}", log.display(), explain(&log));
    }

    if !build_dir.join(format!("{stem}.pdf")).is_file() {
        anyhow::bail!(
            "the engine produced no PDF (see {}){}",
            log.display(),
            explain(&log)
        );
    }

    Ok(())
}

/// Run latexmk on one target in the build directory, and insist that it worked.
///
/// The flags do not depend on what is being typeset, so a document built beside
/// the project's own -- the equations the editor previews -- gets the same
/// engine, the same security stance and the same patience with warnings.
///
/// A reused build directory still holds the last run's PDF, so the file being
/// there says nothing about this run: the exit status does. Without that check, a
/// failed engine published the previous build's PDF as the document.
pub(crate) fn run_latexmk_target(
    config: &Config,
    options: &BuildOptions,
    build_dir: &Path,
    target: &str,
    bibtex: bool,
) -> Result<()> {
    let started = Instant::now();
    let engine = options_engine(config, options);
    let mut command = Command::new("latexmk");
    command.arg(engine.latexmk_flag());
    if bibtex {
        command.arg("-bibtex");
    }
    // Always on: a publisher's class converts its own EPS figures with
    // `epstopdf`, which is an external program.
    command.arg("-shell-escape");
    command
        .arg("-halt-on-error")
        .arg("-file-line-error")
        .arg("-interaction=batchmode")
        .arg(target)
        .current_dir(build_dir);

    let output = command
        .output()
        .context("cannot run latexmk; is TeX Live installed?")?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    let filtered = diag::filter_noise(&stderr, diag::IGNORED_NOISE);
    if !filtered.trim().is_empty() {
        eprintln!("{filtered}");
    }

    let elapsed = started.elapsed().as_secs_f64();
    println!("... latexmk finished in {elapsed:.1}s ...");

    let stem = Path::new(target)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| config.stem().to_string());
    let log = build_dir.join(format!("{stem}.log"));

    if !output.status.success() {
        anyhow::bail!("latexmk failed (see {}){}", log.display(), explain(&log));
    }

    if !build_dir.join(format!("{stem}.pdf")).is_file() {
        anyhow::bail!(
            "latexmk produced no PDF (see {}){}",
            log.display(),
            explain(&log)
        );
    }

    Ok(())
}

/// The first LaTeX error in a log, when there is one.
///
/// `latexmk` filters its own output heavily, so a failed run otherwise says
/// nothing useful.
pub(crate) fn explain(log: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(log) else {
        return String::new();
    };

    for line in text.lines() {
        // LaTeX writes `! ...` for its own errors, but a package or class
        // failure arrives as `file:line: LaTeX Error: ...` instead, and with
        // `-file-line-error` even LaTeX's own errors arrive as
        // `file:line: message`, with no `!` to look for.
        if line.starts_with('!')
            || line.contains("LaTeX Error")
            || line.contains("Fatal error")
            || stopped_in(line).is_some()
        {
            return format!("\n  the first error was: {line}");
        }
    }

    String::new()
}

/// The line a `file.tex:123: message` line names, if it is one.
fn stopped_in(line: &str) -> Option<usize> {
    let at = line.find(".tex:")?;
    let rest = &line[at + ".tex:".len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let number = digits.parse().ok()?;

    rest[digits.len()..].starts_with(':').then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_paper() -> Config {
        toml::from_str(
            "[project]\ntitle = [\"Minimal\"]\n\
             [[authors]]\nname = \"Ada Lovelace\"\n\
             [paper]\njournal = \"elsevier\"\n",
        )
        .unwrap()
    }

    #[test]
    fn a_build_directory_is_absolute_even_from_the_project_root() {
        let config = minimal_paper();
        let dir = resolve_build_dir(Path::new("."), &config, &BuildOptions::default()).unwrap();

        assert!(dir.is_absolute(), "{}", dir.display());
        assert!(dir.ends_with("build"), "{}", dir.display());

        let options = BuildOptions {
            build_dir: Some(PathBuf::from("/tmp/elsewhere")),
            ..BuildOptions::default()
        };
        assert_eq!(
            resolve_build_dir(Path::new("."), &config, &options).unwrap(),
            PathBuf::from("/tmp/elsewhere")
        );
    }

    #[test]
    fn the_first_error_is_found_with_and_without_a_bang() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("paper.log");

        std::fs::write(
            &log,
            "some chatter\n! Undefined control sequence.\nl.42 \\foo\n",
        )
        .unwrap();
        assert!(explain(&log).contains("Undefined control sequence"));

        std::fs::write(
            &log,
            "chatter\n./equations.tex:123: Undefined control sequence.\n",
        )
        .unwrap();
        assert!(
            explain(&log).contains("Undefined control sequence"),
            "{}",
            explain(&log)
        );
        assert_eq!(
            stopped_in("./equations.tex:123: Undefined control sequence."),
            Some(123)
        );

        assert_eq!(stopped_in("(./equations.tex"), None);
        assert!(explain(&dir.path().join("missing.log")).is_empty());
    }

    #[test]
    fn a_fast_preview_asks_latexmk_for_one_pass() {
        assert!(!latexmkrc(false, None).contains("max_repeat"));
        assert!(latexmkrc(true, None).contains("$max_repeat = 1;"));

        for cap in [false, true] {
            assert!(latexmkrc(cap, None).contains("xdvipdfmx -q -E"));
        }
    }

    #[test]
    fn a_cached_format_is_handed_to_pdflatex_through_latexmk() {
        let rc = latexmkrc(false, Some("-fmt=\"/tmp/paperfmt.fmt\""));
        assert!(rc.contains("$pdflatex = 'pdflatex -fmt=\"/tmp/paperfmt.fmt\" %O %S';"));
        assert!(!latexmkrc(false, None).contains("$pdflatex"));
    }

    #[test]
    fn the_preamble_is_what_comes_before_the_document() {
        let text = "\\documentclass{article}\n\\begin{document}\nwords\n\\end{document}\n";
        let (preamble, body) = split_at_document(text).unwrap();

        assert_eq!(preamble, "\\documentclass{article}\n");
        assert_eq!(body, "\\begin{document}\nwords\n\\end{document}\n");
        assert!(split_at_document("plain words").is_none());
    }

    #[test]
    fn the_digest_follows_the_preamble_and_what_it_inputs() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("commands.tex"), "\\newcommand{\\x}{1}\n").unwrap();
        let preamble = "\\input{commands.tex}\n";
        let first = preamble_digest(preamble, dir.path());

        assert_eq!(first, preamble_digest(preamble, dir.path()));
        assert_ne!(
            first,
            preamble_digest("\\input{commands.tex}\n\\usepackage{x}\n", dir.path())
        );

        std::fs::write(dir.path().join("commands.tex"), "\\newcommand{\\x}{2}\n").unwrap();
        assert_ne!(first, preamble_digest(preamble, dir.path()));
    }

    #[test]
    fn the_pipeline_is_read_from_the_journal_profile_and_class() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let options = BuildOptions::default();

        // A Wiley paper's template does not name natbib directly: USG.cls loads it.
        let wiley: Config =
            toml::from_str("[project]\ntitle = [\"T\"]\n[paper]\njournal = \"wiley\"\n").unwrap();
        assert_eq!(
            Citations::from_preamble(&preamble(&wiley, root, &options)),
            Citations::Natbib
        );
    }

    #[test]
    fn only_class_and_package_sources_are_read_as_a_preamble() {
        assert!(is_class_or_package("USG.cls"));
        assert!(is_class_or_package("LETTERSP.STY"));
        assert!(is_class_or_package("thumbnails/cas-common.sty"));
        assert!(!is_class_or_package("wileyNJD-Chicago.bst"));
        assert!(!is_class_or_package("Wiley_logo.eps"));
        assert!(!is_class_or_package("no-extension"));
    }

    #[test]
    fn bundled_assets_and_project_bib_and_macros_are_staged() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let build = root.join("build");
        std::fs::create_dir_all(&build).unwrap();

        std::fs::write(root.join("references.bib"), "@article{mine, title={M}}\n").unwrap();
        std::fs::write(
            root.join("macros.tex"),
            "\\newcommand{\\myvec}[1]{\\bm{#1}}\n",
        )
        .unwrap();

        // Without `--local-bib`, `<root>/references.bib` is NOT autodetected.
        copy_assets(root, &minimal_paper(), &build, false).unwrap();
        let default_staged = std::fs::read_to_string(build.join("references.bib")).unwrap();
        assert!(
            !default_staged.contains("@article{mine, title={M}}"),
            "local references.bib must be ignored unless local_bib=true: {default_staged}"
        );

        // With `--local-bib` (`local_bib = true`), `<root>/references.bib` is staged verbatim.
        copy_assets(root, &minimal_paper(), &build, true).unwrap();

        assert_eq!(
            std::fs::read_to_string(build.join("commands.tex")).unwrap(),
            crate::assets::COMMANDS_TEX
        );
        let staged_bib = std::fs::read_to_string(build.join("references.bib")).unwrap();
        assert_eq!(staged_bib, "@article{mine, title={M}}\n");
        assert_eq!(
            std::fs::read_to_string(build.join("macros.tex")).unwrap(),
            "\\newcommand{\\myvec}[1]{\\bm{#1}}\n"
        );
        assert!(build.join("listings-rust.tex").exists());
        assert!(!build.join("biblatex.cfg").exists());

        let macros = project_macros(&minimal_paper(), root);
        assert!(macros.contains("afterList"), "{macros:?}");
        assert!(macros.contains("myvec"), "{macros:?}");

        // Removing `<root>/references.bib` makes `local_bib = true` fail explicitly.
        std::fs::remove_file(root.join("references.bib")).unwrap();
        assert!(copy_assets(root, &minimal_paper(), &build, true).is_err());
    }

    #[test]
    fn a_table_xpaper_does_not_know_is_ignored() {
        let config: Config =
            toml::from_str("[project]\ntitle = [\"T\"]\n[something-else]\nanswer = 42\n").unwrap();
        assert_eq!(config.project.title, ["T"]);
    }

    #[test]
    fn the_assumed_layout_lists_optional_macros_and_biblatex_cfg() {
        let sources = minimal_paper().sources();
        assert_eq!(
            sources.if_present,
            [PathBuf::from("biblatex.cfg"), PathBuf::from("macros.tex")]
        );
    }
}
