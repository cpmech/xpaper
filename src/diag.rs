//! Diagnostics: turning engine noise into something readable.

/// Substrings that mark a `latexmk` stderr line as noise rather than a problem.
pub const IGNORED_NOISE: &[&str] = &[
    "paper.bbl",
    "Missing bbl file",
    "paper.toc",
    "paper.lof",
    "paper.lot",
    "====Undefined refs and citations",
    "see log file",
    "Using biber",
    "Unused global option",
    "amssymb",
    "fixltx2e",
    "etex Warning",
    "Label(s) may have changed",
    "Latexmk: Important warning:",
    "(\\end occurred when \\iftrue on line",
    "(\\end occurred when \\ifx on line",
    "Using bibtex",
    "Latexmk: Sometimes, the -f option can be used to get latexmk",
    "to try to force complete processing",
    "error, and then rerun latexmk",
    "it is best to clean out generated files",
    "But normally, you will need to correct",
    "latexmk after you've corrected",
];

/// Drop the known-noise lines from `latexmk` stderr, keeping everything else.
pub fn filter_noise(stderr: &str, ignored: &[&str]) -> String {
    stderr
        .lines()
        .filter(|line| !ignored.iter().any(|needle| line.contains(needle)))
        .collect::<Vec<_>>()
        .join("\n")
}
