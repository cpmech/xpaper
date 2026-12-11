//! The publishers `xpaper` carries a profile for.
//!
//! A paper names its journal in one line, and what that journal needs beside the
//! document -- the class, its packages, the bibliography styles, the class's own
//! thumbnails -- travels with the tool. A project therefore holds no path into a
//! publisher's directory tree, and no list of repairs: the files here are the
//! publisher's, with the few repairs a build in this repository needs already
//! made, each one named where it was made.
//!
//! Only the files a PDF asks for are carried. A class may name a hundred more --
//! Wiley's `images/` is 6.8 MB of social-media badges -- and a document that
//! never calls those macros never reads them.
//!
//! The template goes with them. Two papers built for the same journal share it,
//! which is the point: a template is the publisher's arrangement plus the
//! typesetting setup, and what differs between papers -- title, abstract,
//! keywords, authors, affiliations, short title -- is filled from `xpaper.toml`.

use anyhow::{Result, bail};

/// A publisher, and what its documents are assembled from.
#[derive(Debug)]
pub struct Profile {
    /// The template the assembled document is rendered from, with `${...}`
    /// placeholders for the title, authors, abstract, keywords and the rest.
    pub template: &'static str,
    /// The files to write into the build directory, under the name they are read
    /// by. Some carry a directory, because a class reaches for `thumbnails/…`.
    pub files: &'static [(&'static str, &'static [u8])],
    /// The environment that introduces the appendices.
    ///
    /// The `appendix` package provides `appendices`. A class that implements the
    /// machinery itself -- Wiley's USG, for one -- has its own name, and loading
    /// the package alongside it clashes.
    pub appendix_environment: &'static str,
    /// Template fragment emitted after the main sections and before the
    /// appendices (or before the bibliography when there are no appendices).
    ///
    /// Springer Nature places `\backmatter` and `\section*{Declarations}` here,
    /// ahead of `\begin{appendices}` and `\bibliography{references}`.
    pub before_appendices: &'static str,
    /// Template fragment emitted immediately before `\bibliography{references}`.
    ///
    /// Empty for publishers that need no backmatter or wrapper around the
    /// reference list; Springer Nature emits `\clearpage` so appendix floats
    /// flush before `References`, and MDPI emits mandatory declarations and
    /// opens `\begin{adjustwidth}{-\extralength}{0cm}\reftitle{References}`.
    pub before_bibliography: &'static str,
    /// Template fragment emitted immediately after `\bibliography{references}`.
    ///
    /// Empty for publishers that need no epilogue; MDPI closes the
    /// `adjustwidth` wrapper after `\PublishersNote{}` here.
    pub after_bibliography: &'static str,
    /// Stage figures flat in `build/` and inline all `\input{...}` into
    /// `paper.tex`, as required by Springer Nature's submission system.
    pub single_file_submission: bool,
}

/// The journals `xpaper` carries a profile for.
pub fn names() -> [&'static str; 5] {
    ["elsevier", "mdpi", "springer", "springer-final", "wiley"]
}

/// The profile for a journal.
pub fn profile(journal: &str) -> Result<Profile> {
    let profile = match journal {
        "elsevier" => Profile {
            template: include_str!("../assets/publishers/elsevier/paper-elsevier.tex"),
            files: ELSEVIER,
            appendix_environment: "appendices",
            before_appendices: "",
            before_bibliography: "",
            after_bibliography: "",
            single_file_submission: false,
        },
        "mdpi" => Profile {
            template: include_str!("../assets/publishers/mdpi/paper-mdpi.tex"),
            files: MDPI,
            appendix_environment: "mdpiappendices",
            before_appendices: "",
            before_bibliography: MDPI_BEFORE_BIBLIOGRAPHY,
            after_bibliography: MDPI_AFTER_BIBLIOGRAPHY,
            single_file_submission: false,
        },
        "springer" => Profile {
            template: include_str!("../assets/publishers/springer/paper-springer.tex"),
            files: SPRINGER,
            appendix_environment: "appendices",
            before_appendices: SPRINGER_DECLARATIONS,
            before_bibliography: r"\clearpage",
            after_bibliography: "",
            single_file_submission: true,
        },
        "springer-final" => Profile {
            template: include_str!("../assets/publishers/springer-final/paper-springer-final.tex"),
            files: SPRINGER_FINAL,
            appendix_environment: "appendices",
            before_appendices: SPRINGER_FINAL_DECLARATIONS,
            before_bibliography: "",
            after_bibliography: "",
            single_file_submission: true,
        },
        "wiley" => Profile {
            template: include_str!("../assets/publishers/wiley/paper-wiley.tex"),
            files: WILEY,
            appendix_environment: "appendix",
            before_appendices: "",
            before_bibliography: "",
            after_bibliography: "",
            single_file_submission: false,
        },
        other => bail!(
            "no publisher profile for {other}; available: {}",
            names().join(", ")
        ),
    };

    Ok(profile)
}

const SPRINGER_DECLARATIONS: &str = "\
\\backmatter\n\n\
\\section*{Declarations}\n\n\
\\begin{itemize}\n\
\\item \\textbf{Funding:} ${funding}\n\
\\item \\textbf{Competing interests:} ${conflicts-of-interest}\n\
\\item \\textbf{Ethics approval and consent to participate:} ${ethics-approval}\n\
\\item \\textbf{Data availability:} ${data-availability}\n\
\\item \\textbf{Code availability:} ${code-availability}\n\
\\item \\textbf{Author contribution:} ${author-contributions}\n\
\\end{itemize}";

const SPRINGER_FINAL_DECLARATIONS: &str = "\
\\par\\vspace{8pt}\n\
{\\small\n\
\\noindent{\\sffamily\\bfseries Funding}\\hspace{0.6em}${funding}\\par\\vspace{4pt}\n\
\\noindent{\\sffamily\\bfseries Data availability}\\hspace{0.6em}${data-availability}\\par\\vspace{4pt}\n\
\\noindent{\\sffamily\\bfseries Code availability}\\hspace{0.6em}${code-availability}\\par\\vspace{4pt}\n\
\\noindent{\\sffamily\\bfseries Author contribution}\\hspace{0.6em}${author-contributions}\\par\n\
\\section*{Declarations}\n\
\\noindent{\\sffamily\\bfseries Competing interests}\\hspace{0.6em}${conflicts-of-interest}\\par\\vspace{4pt}\n\
\\noindent{\\sffamily\\bfseries Ethics approval and consent to participate}\\hspace{0.6em}${ethics-approval}\\par\n\
}";

const MDPI_BEFORE_BIBLIOGRAPHY: &str = "\
\\funding{${funding}}\n\
\\dataavailability{${data-availability}}\n\
\\conflictsofinterest{${conflicts-of-interest}}\n\
\\begin{adjustwidth}{-\\extralength}{0cm}\n\
\\reftitle{References}";

const MDPI_AFTER_BIBLIOGRAPHY: &str = "\
\\PublishersNote{}\n\
\\end{adjustwidth}";

/// Elsevier's CAS class and the files it reads: the thumbnails are the little
/// icons `cas-common.sty` prints in front of an email address or a URL.
const ELSEVIER: &[(&str, &[u8])] = &[
    (
        "cas-sc.cls",
        include_bytes!("../assets/publishers/elsevier/cas-sc.cls"),
    ),
    (
        "cas-common.sty",
        include_bytes!("../assets/publishers/elsevier/cas-common.sty"),
    ),
    (
        "cas-model2-names.bst",
        include_bytes!("../assets/publishers/elsevier/cas-model2-names.bst"),
    ),
    (
        "elsarticle-num.bst",
        include_bytes!("../assets/publishers/elsevier/elsarticle-num.bst"),
    ),
    (
        "thumbnails/cas-email.jpeg",
        include_bytes!("../assets/publishers/elsevier/thumbnails/cas-email.jpeg"),
    ),
    (
        "thumbnails/cas-facebook.jpeg",
        include_bytes!("../assets/publishers/elsevier/thumbnails/cas-facebook.jpeg"),
    ),
    (
        "thumbnails/cas-gplus.jpeg",
        include_bytes!("../assets/publishers/elsevier/thumbnails/cas-gplus.jpeg"),
    ),
    (
        "thumbnails/cas-linkedin.jpeg",
        include_bytes!("../assets/publishers/elsevier/thumbnails/cas-linkedin.jpeg"),
    ),
    (
        "thumbnails/cas-twitter.jpeg",
        include_bytes!("../assets/publishers/elsevier/thumbnails/cas-twitter.jpeg"),
    ),
    (
        "thumbnails/cas-url.jpeg",
        include_bytes!("../assets/publishers/elsevier/thumbnails/cas-url.jpeg"),
    ),
];

/// MDPI's class and the minimal files it reads.
///
/// `Definitions/mdpi.cls` is MDPI's official class (12 September 2024) with two
/// minimal repairs applied:
///
/// * `logo-mdpi`, `logo-updates`, and `logo-ccby` are included without the
///   `.eps` suffix so `pdflatex` reads the PDF logos directly without shelling
///   out to `epstopdf`;
/// * in `accept` mode, `Definitions/\@journal-logo` is guarded with
///   `\IfFileExists` so any MDPI journal compiles cleanly without bundling
///   hundreds of per-journal logo files.
const MDPI: &[(&str, &[u8])] = &[
    (
        "Definitions/mdpi.cls",
        include_bytes!("../assets/publishers/mdpi/Definitions/mdpi.cls"),
    ),
    (
        "Definitions/mdpi.bst",
        include_bytes!("../assets/publishers/mdpi/Definitions/mdpi.bst"),
    ),
    (
        "Definitions/journalnames.tex",
        include_bytes!("../assets/publishers/mdpi/Definitions/journalnames.tex"),
    ),
    (
        "Definitions/logo-mdpi.pdf",
        include_bytes!("../assets/publishers/mdpi/Definitions/logo-mdpi.pdf"),
    ),
    (
        "Definitions/logo-orcid.pdf",
        include_bytes!("../assets/publishers/mdpi/Definitions/logo-orcid.pdf"),
    ),
    (
        "Definitions/logo-updates.pdf",
        include_bytes!("../assets/publishers/mdpi/Definitions/logo-updates.pdf"),
    ),
    (
        "Definitions/logo-ccby.pdf",
        include_bytes!("../assets/publishers/mdpi/Definitions/logo-ccby.pdf"),
    ),
];

/// Springer Nature's official `sn-jnl.cls` (v3.1, December 2024) and the
/// numbered/basic bibliography styles staged flat in `build/`.
const SPRINGER: &[(&str, &[u8])] = &[
    (
        "sn-jnl.cls",
        include_bytes!("../assets/publishers/springer/sn-jnl.cls"),
    ),
    (
        "sn-mathphys-num.bst",
        include_bytes!("../assets/publishers/springer/sn-mathphys-num.bst"),
    ),
    (
        "sn-basic.bst",
        include_bytes!("../assets/publishers/springer/sn-basic.bst"),
    ),
];

/// Two-column final-production layout matching Springer Computational Mechanics
/// (`springer-final.cls`) paired with Springer Nature's numbered/basic `.bst` files.
const SPRINGER_FINAL: &[(&str, &[u8])] = &[
    (
        "springer-final.cls",
        include_bytes!("../assets/publishers/springer-final/springer-final.cls"),
    ),
    (
        "sn-mathphys-num.bst",
        include_bytes!("../assets/publishers/springer/sn-mathphys-num.bst"),
    ),
    (
        "sn-basic.bst",
        include_bytes!("../assets/publishers/springer/sn-basic.bst"),
    ),
];

/// Wiley's USG class and the files it reads.
///
/// `USG.cls` is Wiley's file with three repairs applied:
///
/// * the allergy journal's logo is not included, so the 1.4 MB `allergy.eps`
///   is not carried;
/// * standard `natbib` is loaded rather than the publisher's `NJDnatbib`, so
///   `NJDnatbib.sty` is not carried either;
/// * `subfig` is not forced, because it stops `subcaption` from providing the
///   `subfigure` environments a paper that loads it needs. The paper that wants
///   `subfig` loads it itself.
///
/// `Wiley_logo.eps` and its `epstopdf` output are the class's own title-page logo.
/// Two of Wiley's `images/` are printed on every title page and so are not
/// optional: `openaccess.eps` beside the article type, and `ORCID_Logo.eps` beside
/// an author whose ORCID URL is given. The rest of the directory -- the
/// Facebook, LinkedIn and Twitter badges, the research badges and `box.eps` --
/// is reached only by macros unused here, and 5.4 MB of it is left out.
const WILEY: &[(&str, &[u8])] = &[
    (
        "USG.cls",
        include_bytes!("../assets/publishers/wiley/USG.cls"),
    ),
    (
        "LETTERSP.STY",
        include_bytes!("../assets/publishers/wiley/LETTERSP.STY"),
    ),
    (
        "natbib.sty",
        include_bytes!("../assets/publishers/wiley/natbib.sty"),
    ),
    (
        "wileyNJD-Chicago.bst",
        include_bytes!("../assets/publishers/wiley/wileyNJD-Chicago.bst"),
    ),
    (
        "Wiley_logo.eps",
        include_bytes!("../assets/publishers/wiley/Wiley_logo.eps"),
    ),
    (
        "Wiley_logo-eps-converted-to.pdf",
        include_bytes!("../assets/publishers/wiley/Wiley_logo-eps-converted-to.pdf"),
    ),
    (
        "images/openaccess.eps",
        include_bytes!("../assets/publishers/wiley/images/openaccess.eps"),
    ),
    (
        "images/openaccess-eps-converted-to.pdf",
        include_bytes!("../assets/publishers/wiley/images/openaccess-eps-converted-to.pdf"),
    ),
    (
        "images/ORCID_Logo.eps",
        include_bytes!("../assets/publishers/wiley/images/ORCID_Logo.eps"),
    ),
    (
        "images/ORCID_Logo-eps-converted-to.pdf",
        include_bytes!("../assets/publishers/wiley/images/ORCID_Logo-eps-converted-to.pdf"),
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_profile_carries_the_files_its_class_reads() {
        for name in names() {
            let profile = profile(name).unwrap();
            let files: Vec<&str> = profile.files.iter().map(|(name, _)| *name).collect();

            // A template with placeholders, a class, a bibliography style, and
            // nothing empty.
            assert!(
                profile.template.contains("${title}"),
                "{name}: the template has no ${{title}} placeholder"
            );
            assert!(
                files.iter().any(|file| file.ends_with(".cls")),
                "{name}: no class file in {files:?}"
            );
            assert!(
                files.iter().any(|file| file.ends_with(".bst")),
                "{name}: no bibliography style in {files:?}"
            );
            for (file, contents) in profile.files {
                assert!(!contents.is_empty(), "{name}/{file} is empty");
            }
        }
    }

    #[test]
    fn a_journal_with_no_profile_says_what_there_is() {
        let error = profile("nature").unwrap_err().to_string();
        assert!(error.contains("nature"), "{error}");
        assert!(error.contains("elsevier"), "{error}");
        assert!(error.contains("mdpi"), "{error}");
        assert!(error.contains("springer"), "{error}");
        assert!(error.contains("springer-final"), "{error}");
        assert!(error.contains("wiley"), "{error}");
    }

    #[test]
    fn mdpi_profile_carries_natbib_marker_and_backmatter_hooks() {
        let mdpi = profile("mdpi").unwrap();
        assert_eq!(mdpi.appendix_environment, "mdpiappendices");
        assert!(mdpi.template.contains("natbib"));
        assert!(mdpi.template.contains("${keywords-semicolon}"));
        assert!(mdpi.before_bibliography.contains(r"\funding{${funding}}"));
        assert!(
            mdpi.before_bibliography
                .contains(r"\dataavailability{${data-availability}}")
        );
        assert!(
            mdpi.before_bibliography
                .contains(r"\conflictsofinterest{${conflicts-of-interest}}")
        );
        assert!(mdpi.before_bibliography.contains(r"\reftitle{References}"));
        assert!(mdpi.after_bibliography.contains(r"\PublishersNote{}"));
        assert!(mdpi.after_bibliography.contains(r"\end{adjustwidth}"));
    }

    #[test]
    fn springer_profile_carries_natbib_marker_and_declarations() {
        let springer = profile("springer").unwrap();
        assert_eq!(springer.appendix_environment, "appendices");
        assert!(springer.single_file_submission);
        assert!(springer.template.contains("natbib"));
        assert!(springer.template.contains("${springer-class-options}"));
        assert!(springer.template.contains("${springer-style}"));
        assert!(springer.before_appendices.contains(r"\backmatter"));
        assert!(
            springer
                .before_appendices
                .contains(r"\section*{Declarations}")
        );
        assert_eq!(springer.before_bibliography, r"\clearpage");
    }

    #[test]
    fn the_class_and_package_text_is_what_a_preamble_is_read_for() {
        let wiley = profile("wiley").unwrap();
        let class = wiley
            .files
            .iter()
            .find(|(name, _)| *name == "USG.cls")
            .map(|(_, contents)| String::from_utf8_lossy(contents))
            .unwrap();
        assert!(class.contains("natbib"), "USG.cls should name natbib");
        assert!(
            !class.contains("NJDnatbib}"),
            "the NJDnatbib pulls are repaired"
        );
    }
}
