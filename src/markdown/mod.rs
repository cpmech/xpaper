//! The Markdown writer: one Markdown body to one LaTeX body.
//!
//! `xpaper` owns the document templates ([`crate::paper`]) and typesetting
//! pipeline, while this module translates the paper Markdown dialect into a
//! LaTeX section body:
//!
//! * bare cross-references such as `@fig:plot`, whose first letter selects
//!   `\cref` or `\Cref`;
//! * a `{#eq:...}` attribute after display mathematics, which turns it into a
//!   numbered `equation`;
//! * raw LaTeX blocks (`{=latex}`) and an allow-list of inline commands such
//!   as `\cite{...}` and `\page{...}`;
//! * attribute blocks on headings, images and tables.
//!
//! Preprocessing ([`crate::preprocess`]) runs before this, so what arrives
//! here is the expanded Markdown and not the source.

mod latex;
pub(crate) mod syntax;
mod writer;

use std::path::Path;

use anyhow::{Context, Result};

use crate::config::Citations;

/// Everything that controls the Markdown-to-LaTeX conversion.
///
/// The document template, front matter, and package list are owned by
/// `xpaper`'s publisher templates.
#[derive(Clone, Debug)]
pub struct Options {
    /// Pass allow-listed inline LaTeX and raw `{=latex}` blocks through
    /// unescaped. With this off, a backslash in prose is literal text.
    pub raw_tex: bool,
    /// Commands the project defines for itself, read from its preamble.
    ///
    /// They are passed through unescaped alongside the built-in ones, so a
    /// macro used in prose survives the trip through Markdown.
    pub raw_commands: std::collections::BTreeSet<String>,
    /// Number sectioning commands: `\section` rather than `\section*`.
    pub number_sections: bool,
    /// How a citation is written: the project's bibliography pipeline.
    pub citations: Citations,
    /// Number display mathematics that carries no label.
    ///
    /// Without it, only labeled equations are numbered; with it enabled, every
    /// unlabeled display equation becomes a numbered `equation` environment.
    pub number_display_math: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            raw_commands: std::collections::BTreeSet::new(),
            raw_tex: true,
            number_sections: true,
            citations: Citations::Plain,
            number_display_math: false,
        }
    }
}

impl Options {
    /// The `listings` language name for a Markdown code-block language.
    ///
    /// Keeps an explicit alias table mapping what authors write (`py`, `cpp`,
    /// `python`) to the names the `listings` package defines (`Python`,
    /// `C++`, ...). An unknown language returns `None`, so the writer can fall
    /// back to a plain listing rather than ask `listings` to load a language it
    /// does not have.
    pub fn listings_language(&self, language: &str) -> Option<String> {
        if language.is_empty() {
            return None;
        }

        let key = language.to_ascii_lowercase();

        LISTINGS_LANGUAGES
            .iter()
            .find(|(alias, _)| *alias == key)
            .map(|(_, name)| (*name).to_string())
    }
}

/// Markdown code-block language aliases and the `listings` names they mean.
const LISTINGS_LANGUAGES: &[(&str, &str)] = &[
    ("abap", "ABAP"),
    ("ada", "Ada"),
    ("algol", "Algol"),
    ("ant", "Ant"),
    ("assembler", "Assembler"),
    ("awk", "Awk"),
    ("bash", "bash"),
    ("basic", "Basic"),
    ("c", "C"),
    ("c++", "C++"),
    ("cpp", "C++"),
    ("cxx", "C++"),
    ("c#", "C#"),
    ("csharp", "C#"),
    ("caml", "Caml"),
    ("clean", "Clean"),
    ("cobol", "Cobol"),
    ("comal", "Comal"),
    ("csh", "csh"),
    ("delphi", "Delphi"),
    ("eiffel", "Eiffel"),
    ("erlang", "Erlang"),
    ("euphoria", "Euphoria"),
    ("fortran", "Fortran"),
    ("gcl", "GCL"),
    ("gnuplot", "Gnuplot"),
    ("haskell", "Haskell"),
    ("html", "HTML"),
    ("idl", "IDL"),
    ("inform", "inform"),
    ("java", "Java"),
    ("jvmis", "JVMIS"),
    ("ksh", "ksh"),
    ("latex", "TeX"),
    ("lisp", "Lisp"),
    ("logo", "Logo"),
    ("lua", "Lua"),
    ("make", "make"),
    ("makefile", "make"),
    ("mathematica", "Mathematica"),
    ("matlab", "Matlab"),
    ("mercury", "Mercury"),
    ("metapost", "MetaPost"),
    ("miranda", "Miranda"),
    ("mizar", "Mizar"),
    ("ml", "ML"),
    ("modula-2", "Modula-2"),
    ("mupad", "MuPAD"),
    ("nastran", "NASTRAN"),
    ("oberon-2", "Oberon-2"),
    ("objective-c", "Objective-C"),
    ("objc", "Objective-C"),
    ("ocl", "OCL"),
    ("octave", "Octave"),
    ("oz", "Oz"),
    ("pascal", "Pascal"),
    ("perl", "Perl"),
    ("php", "PHP"),
    ("pl/i", "PL/I"),
    ("plasm", "Plasm"),
    ("pov", "POV"),
    ("prolog", "Prolog"),
    ("promela", "Promela"),
    ("py", "Python"),
    ("python", "Python"),
    ("r", "R"),
    ("reduce", "Reduce"),
    ("rexx", "Rexx"),
    ("ruby", "Ruby"),
    ("s", "S"),
    ("sas", "SAS"),
    ("scilab", "Scilab"),
    ("sh", "sh"),
    ("shell", "sh"),
    ("shelxl", "SHELXL"),
    ("simula", "Simula"),
    ("sql", "SQL"),
    ("tcl", "tcl"),
    ("tex", "TeX"),
    ("vbscript", "VBScript"),
    ("verilog", "Verilog"),
    ("vhdl", "VHDL"),
    ("vrml", "VRML"),
    ("xml", "XML"),
    ("xslt", "XSLT"),
];

/// Convert one preprocessed Markdown file into a `.tex` body.
///
/// `source` is the expanded Markdown that [`crate::builder::prepare_markdown`]
/// wrote, so both backends read the same input.
pub fn convert(source: &Path, tex: &Path, options: &Options) -> Result<()> {
    let markdown = std::fs::read_to_string(source)
        .with_context(|| format!("cannot read {}", source.display()))?;
    let rendered = writer::render_body(&markdown, options)?;

    std::fs::write(tex, rendered).with_context(|| format!("cannot write {}", tex.display()))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_dialect_the_corpus_writes() {
        let opts = Options::default();
        assert!(opts.raw_tex);
        assert!(opts.number_sections);
    }

    #[test]
    fn listings_languages_are_mapped_to_their_package_names() {
        let opts = Options::default();
        assert_eq!(opts.listings_language("python").as_deref(), Some("Python"));
        assert_eq!(opts.listings_language("CPP").as_deref(), Some("C++"));
        assert_eq!(opts.listings_language("").as_deref(), None);
        // An unknown language has no `listings` name, so the writer falls back.
        assert_eq!(opts.listings_language("notalanguage").as_deref(), None);
    }
}
