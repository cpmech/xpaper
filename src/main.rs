//! The `xpaper` command line interface.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};

use xpaper::bib;
use xpaper::builder::BuildOptions;
use xpaper::config::{Config, Engine};
use xpaper::discover;
use xpaper::init;

/// Build journal papers from Markdown.
#[derive(Debug, Parser)]
#[command(name = "xpaper", version, about, max_term_width = 92)]
struct Cli {
    /// Path to the project configuration.
    #[arg(short = 'C', long, default_value = "xpaper.toml", global = true)]
    config: PathBuf,

    /// What to do.
    #[command(subcommand)]
    command: Command,
}

/// The available subcommands.
#[derive(Debug, Subcommand)]
enum Command {
    /// Show the sections and appendices that `xpaper` discovered.
    Discover,

    /// Build the PDF.
    Build {
        #[command(flatten)]
        common: CommonArgs,

        /// Empty the build directory before starting.
        #[arg(long)]
        clean: bool,

        /// Generate the LaTeX and stop, without running the engine.
        #[arg(long)]
        tex_only: bool,
    },

    /// Build one section of a paper as a standalone PDF, for previewing.
    Section {
        /// The section's number: the one its file name carries, as in `3`.
        number: String,

        #[command(flatten)]
        common: CommonArgs,

        /// Empty the build directory before starting.
        #[arg(long)]
        clean: bool,

        /// Stop after one pass of the engine: a cross-reference the last edit
        /// moved is one save behind, which the next save converges.
        #[arg(long)]
        fast: bool,
    },

    /// Rebuild whenever the project's files change.
    Watch {
        /// Watch a single section of a paper rather than the whole document,
        /// named by its number, as in `3`.
        #[arg(long, value_name = "NUMBER")]
        section: Option<String>,

        #[command(flatten)]
        common: CommonArgs,

        /// Stop after one pass of the engine, with `--section`: a cross-reference
        /// the last edit moved is one save behind.
        #[arg(long)]
        fast: bool,
    },

    /// Draw a picture of every labeled equation and figure.
    Pictures {
        #[command(flatten)]
        common: CommonArgs,

        /// Draw only the equations.
        #[arg(long)]
        equations: bool,

        /// Draw only the figures.
        #[arg(long)]
        figures: bool,

        /// Empty the build directory before starting.
        #[arg(long)]
        clean: bool,

        /// Draw again whenever the project's files change, once they have been
        /// quiet for a moment: the service the editor reads its pictures from.
        #[arg(long)]
        watch: bool,
    },

    /// Create a new paper project in DIR (defaults to the current directory).
    Init {
        /// Journal profile (`elsevier`, `mdpi`, `springer`, `wiley`).
        #[arg(long, value_name = "NAME", default_value = "elsevier")]
        journal: String,

        /// Target directory to initialize.
        #[arg(default_value = ".")]
        dir: PathBuf,
    },

    /// Extract cited BibTeX entries from shared (or `--local-bib`) libraries into `references.bib`.
    BibExtract {
        /// Also read `<root>/references.bib` first so local overrides take precedence.
        #[arg(long)]
        local_bib: bool,

        /// Override the shared `.bib` file (`$XDG_DATA_HOME/xpaper/references.bib`).
        #[arg(long, value_name = "FILE")]
        shared: Option<PathBuf>,

        /// Output `.bib` path (defaults to `<root>/references.bib`).
        #[arg(short = 'o', long, value_name = "FILE")]
        output: Option<PathBuf>,
    },

    /// Remove the build directory.
    Clean,
}

/// The options every kind of build takes.
///
/// `build`, `section`, and `watch` share them so that a watcher builds exactly
/// what a one-off build would; a watcher that could not honor `--journal` or
/// `--engine` would quietly preview something else.
#[derive(Debug, Default, Args)]
struct CommonArgs {
    /// Override the build directory.
    #[arg(long, value_name = "DIR")]
    build_dir: Option<PathBuf>,

    /// Which journal profile to build.
    #[arg(long, value_name = "NAME")]
    journal: Option<String>,

    /// Which engine `latexmk` runs: `pdflatex` (default) or `xelatex`.
    #[arg(long, value_name = "NAME")]
    engine: Option<String>,

    /// Add line numbers, for a draft sent to reviewers.
    #[arg(long)]
    draft: bool,

    /// Tighten the spacing of lists.
    #[arg(long)]
    tightlist: bool,

    /// Use `<root>/references.bib` instead of the shared user bibliography.
    #[arg(long)]
    local_bib: bool,
}

impl CommonArgs {
    /// The build options these describe.
    fn options(&self) -> Result<BuildOptions> {
        let engine = match self.engine.as_deref() {
            None => None,
            Some("xelatex") => Some(Engine::XeLatex),
            Some("pdflatex") => Some(Engine::PdfLatex),
            Some(other) => anyhow::bail!("unknown engine {other:?}; use xelatex or pdflatex"),
        };

        Ok(BuildOptions {
            build_dir: self.build_dir.clone(),
            engine,
            journal: self.journal.clone(),
            draft: self.draft,
            tightlist: self.tightlist,
            local_bib: self.local_bib,
            ..Default::default()
        })
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    match run(&cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> Result<()> {
    if let Command::Init { journal, dir } = &cli.command {
        init::run(dir, journal)?;
        println!(
            "note: initialized {} ({journal})",
            dir.join("xpaper.toml").display()
        );
        return Ok(());
    }

    let config = Config::load(&cli.config)?;
    let root = Config::root(&cli.config);

    match &cli.command {
        Command::Init { .. } => unreachable!(),
        Command::Discover => discover(&root, &config),
        Command::Build {
            common,
            clean,
            tex_only,
        } => {
            let options = BuildOptions {
                clean: *clean,
                tex_only: *tex_only,
                ..common.options()?
            };
            let output = xpaper::builder::run(&root, &config, &options)?;
            println!("note: wrote {}", output.display());
            Ok(())
        }
        Command::Section {
            number,
            common,
            clean,
            fast,
        } => {
            let options = BuildOptions {
                clean: *clean,
                fast: *fast,
                ..common.options()?
            };
            let output = xpaper::section::run(&root, &config, &options, number)?;
            println!("note: wrote {}", output.display());
            Ok(())
        }
        Command::Watch {
            section,
            common,
            fast,
        } => {
            if *fast && section.is_none() {
                anyhow::bail!(
                    "--fast is for a preview: without --section it would \
                     leave the whole document's references a save behind"
                );
            }

            let options = BuildOptions {
                fast: *fast,
                ..common.options()?
            };

            xpaper::watch::run(&root, &config, || {
                match section {
                    Some(number) => xpaper::section::run(&root, &config, &options, number),
                    None => xpaper::builder::run(&root, &config, &options),
                }
                .map(|_| ())
            })
        }
        Command::Pictures {
            common,
            equations,
            figures,
            clean,
            watch,
        } => {
            let options = BuildOptions {
                clean: *clean,
                ..common.options()?
            };
            let kind = xpaper::pictures::Kind::from_flags(*equations, *figures);

            if *watch {
                return xpaper::pictures::watch_kind(&root, &config, &options, kind);
            }

            for index in xpaper::pictures::run_kind(&root, &config, &options, kind)? {
                println!("note: wrote {}", index.display());
            }
            Ok(())
        }
        Command::BibExtract {
            local_bib,
            shared,
            output,
        } => {
            let report = bib::extract(
                &root,
                &config,
                *local_bib,
                shared.as_deref(),
                output.as_deref(),
            )?;
            println!(
                "note: wrote {} ({} entry/entries for {} cited key(s))",
                report.output.display(),
                report.written_keys.len(),
                report.cited_keys.len()
            );
            if !report.missing_keys.is_empty() {
                eprintln!(
                    "warning: missing BibTeX entry/entries: {}",
                    report.missing_keys.join(", ")
                );
            }
            Ok(())
        }
        Command::Clean => {
            let dir = config.build_dir();
            let dir = if dir.is_absolute() {
                dir
            } else {
                root.join(dir)
            };

            if dir.is_dir() {
                std::fs::remove_dir_all(&dir)
                    .with_context(|| format!("cannot remove {}", dir.display()))?;
                println!("note: removed {}", dir.display());
            }
            Ok(())
        }
    }
}

/// Print what was discovered.
fn discover(root: &std::path::Path, config: &Config) -> Result<()> {
    let paper = discover::discover(root, config)?;
    println!(
        "paper: {} sections, {} appendices",
        paper.sections.len(),
        paper.appendices.len()
    );
    for section in &paper.sections {
        println!("  {:<34} {}", section.tex_name, section.markdown.display());
    }
    for appendix in &paper.appendices {
        println!(
            "  {:<34} {}",
            appendix.tex_name,
            appendix.markdown.display()
        );
    }

    Ok(())
}
