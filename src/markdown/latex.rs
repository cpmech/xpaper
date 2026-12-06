//! Small helpers for emitting LaTeX source text.
//!
//! The functions here are deliberately conservative: they turn plain text into
//! text that is safe to drop into a LaTeX `document` body without changing its
//! meaning. Typographic Unicode punctuation is translated into classic LaTeX
//! ligature syntax (` `` `, `''`, `--`, `---`) because that works with every
//! font setup, including ones that do not load `fontspec`.

/// Escape a run of plain text so that it can be typeset verbatim by LaTeX.
///
/// The full set of LaTeX special characters is handled, along with a number of
/// Unicode punctuation characters that are mapped onto the corresponding LaTeX
/// ligatures. Everything else (accented letters, CJK text, ...) is passed
/// through unchanged, which is appropriate for engines like XeTeX that consume
/// UTF-8 input natively.
///
/// ```text
/// assert_eq!(escape("50% of a_b"), r"50\% of a\_b");
/// assert_eq!(escape("“quoted”"), "``quoted''");
/// ```
pub fn escape(text: &str) -> String {
    escape_between(text, None, None)
}

/// Escape prose, told what surrounds it.
///
/// A quote at either end of `text` has no neighbor here to judge it by, and
/// prose arrives in pieces: the events either side of it are not part of this
/// string. `preceding` is the last character the caller has already emitted
/// -- the `$` that closed a piece of mathematics, say -- and `following` is
/// the first character of what comes next, so a quote at a piece boundary is
/// judged the way the whole sentence would judge it.
pub fn escape_between(text: &str, preceding: Option<char>, following: Option<char>) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut prev: Option<char> = preceding;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        // The caller's character only matters at the end.
        let next = chars.get(i + 1).copied().or(following);
        i += 1;

        match c {
            '\\' => out.push_str(r"\textbackslash{}"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '$' => out.push_str(r"\$"),
            '&' => out.push_str(r"\&"),
            '#' => out.push_str(r"\#"),
            '%' => out.push_str(r"\%"),
            '_' => out.push_str(r"\_"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '|' => out.push_str(r"\textbar{}"),
            '<' => out.push_str(r"\textless{}"),
            '>' => out.push_str(r"\textgreater{}"),
            '"' => {
                // A quote that follows a space, or nothing, and is followed by
                // something other than a space opens; anything else closes.
                // Using only the preceding character would read a closing quote
                // after a word as an opening one.
                let after_open = prev.is_none()
                    || prev.is_some_and(|p| p.is_whitespace() || "([{<“‘-–—/".contains(p));
                let before_space = next.is_none_or(char::is_whitespace);

                out.push_str(if after_open && !before_space {
                    "``"
                } else {
                    "''"
                });
            }
            '.' if next == Some('.') && chars.get(i + 1) == Some(&'.') => {
                out.push_str(r"\ldots{}");
                i += 2;
            }
            '\u{2018}' => out.push('`'),
            '\u{2019}' => out.push('\''),
            '\u{201c}' => out.push_str("``"),
            '\u{201d}' => out.push_str("''"),
            '\u{2013}' => out.push_str("--"),
            '\u{2014}' => out.push_str("---"),
            '\u{2026}' => out.push_str(r"\ldots{}"),
            '\u{00a0}' => out.push('~'),
            '\u{00d7}' => out.push_str(r"\ensuremath{\times}"),
            '\u{2212}' => out.push_str(r"\ensuremath{-}"),
            '\u{00b0}' => out.push_str(r"\ensuremath{{}^{\circ}}"),
            '\u{2022}' => out.push_str(r"\textbullet{}"),
            'š' => out.push_str(r"\v{s}"),
            'Š' => out.push_str(r"\v{S}"),
            'č' => out.push_str(r"\v{c}"),
            'Č' => out.push_str(r"\v{C}"),
            'ž' => out.push_str(r"\v{z}"),
            'Ž' => out.push_str(r"\v{Z}"),
            'ř' => out.push_str(r"\v{r}"),
            'Ř' => out.push_str(r"\v{R}"),
            'ě' => out.push_str(r"\v{e}"),
            'Ě' => out.push_str(r"\v{E}"),
            'ć' => out.push_str(r"\'{c}"),
            'Ć' => out.push_str(r"\'{C}"),
            'ś' => out.push_str(r"\'{s}"),
            'Ś' => out.push_str(r"\'{S}"),
            'ń' => out.push_str(r"\'{n}"),
            'Ń' => out.push_str(r"\'{N}"),
            'ł' => out.push_str(r"\l{}"),
            'Ł' => out.push_str(r"\L{}"),
            '\r' => {}
            _ => out.push(c),
        }

        prev = Some(c);
    }

    out
}

/// Escape a run of source code for use inside `\texttt{...}`.
///
/// In addition to the normal escaping, spaces are turned into explicit `\ `
/// because LaTeX collapses runs of whitespace inside most commands.
///
/// ```text
/// assert_eq!(escape_code("x = a_b"), r"x\ =\ a\_b");
/// ```
pub fn escape_code(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);

    for c in text.chars() {
        match c {
            ' ' => out.push_str(r"\ "),
            '\t' => out.push_str(r"\ \ \ "),
            '\n' | '\r' => out.push(' '),
            '\\' => out.push_str(r"\textbackslash{}"),
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            '$' => out.push_str(r"\$"),
            '&' => out.push_str(r"\&"),
            '#' => out.push_str(r"\#"),
            '%' => out.push_str(r"\%"),
            '_' => out.push_str(r"\_"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '|' => out.push_str(r"\textbar{}"),
            '<' => out.push_str(r"\textless{}"),
            '>' => out.push_str(r"\textgreater{}"),
            _ => out.push(c),
        }
    }

    out
}

/// Escape a URL for use as the first argument of `\href{...}{...}`.
///
/// Only the characters that genuinely break TeX macro arguments are handled;
/// everything else must survive to be interpreted by the PDF viewer.
///
/// ```text
/// assert_eq!(escape_url("https://x.org/a%20b#frag"), r"https://x.org/a\%20b\#frag");
/// ```
pub fn escape_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len() + 4);

    for c in url.chars() {
        match c {
            '%' => out.push_str(r"\%"),
            '#' => out.push_str(r"\#"),
            '\n' | '\r' => {}
            _ => out.push(c),
        }
    }

    out
}

/// Escape a file path for use in an argument such as `\includegraphics{...}`.
///
/// Underscores and other characters that are special in text mode must survive
/// untouched here, because they are part of the file name on disk. Only the
/// characters that would confuse TeX's argument scanner are neutralized.
///
/// ```text
/// assert_eq!(escape_path("fig/my_plot.png"), "fig/my_plot.png");
/// assert_eq!(escape_path("odd%name.png"), r"odd\%name.png");
/// ```
pub fn escape_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 4);

    for c in path.chars() {
        match c {
            '%' => out.push_str(r"\%"),
            '#' => out.push_str(r"\#"),
            '\n' | '\r' => {}
            _ => out.push(c),
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specials_are_escaped() {
        assert_eq!(
            escape(r"\ { } $ & # % _ ~ ^ |"),
            r"\textbackslash{} \{ \} \$ \& \# \% \_ \textasciitilde{} \textasciicircum{} \textbar{}"
        );
    }

    #[test]
    fn angle_brackets_are_escaped() {
        assert_eq!(escape("a < b > c"), r"a \textless{} b \textgreater{} c");
    }

    #[test]
    fn unicode_punctuation_is_mapped() {
        assert_eq!(escape("a\u{2013}b"), "a--b");
        assert_eq!(escape("a\u{2014}b"), "a---b");
        assert_eq!(escape("wait\u{2026}"), r"wait\ldots{}");
        assert_eq!(escape("10\u{00d7}4"), r"10\ensuremath{\times}4");
        assert_eq!(escape("a\u{00a0}b"), "a~b");
    }

    #[test]
    fn quotes_are_directional() {
        assert_eq!(escape(r#"He said "hi""#), "He said ``hi''");
        assert_eq!(escape(r#"("x")"#), "(``x'')");
        // A quote in the middle of a word is a closing quote.
        assert_eq!(escape("a\"b"), "a''b");
    }

    #[test]
    fn code_escapes_spaces() {
        assert_eq!(escape_code("a b"), r"a\ b");
        assert_eq!(escape_code("a\tb"), r"a\ \ \ b");
    }

    #[test]
    fn urls_only_escape_what_breaks() {
        assert_eq!(
            escape_url("https://example.org/?a=1&b=2"),
            "https://example.org/?a=1&b=2"
        );
    }

    #[test]
    fn a_quote_opens_after_a_space_and_closes_after_a_word() {
        assert_eq!(
            escape(r#"He said "hello" loudly."#),
            r"He said ``hello'' loudly."
        );
        // A quote right after a word closes, even though the character before
        // it is not a space -- the old rule read this as an opening one.
        assert_eq!(escape(r#"a "b" c"#), r"a ``b'' c");
    }

    #[test]
    fn a_closing_quote_after_an_inline_span_closes() {
        // Prose arrives in pieces: the mathematics of `"$k$",` is rendered
        // before the text that follows it, so the quote begins its own piece
        // with nothing to its left. The caller passes what was there.
        assert_eq!(escape_between("\",", Some('$'), None), "'',");
        assert_eq!(escape_between("\"x\"", None, None), "``x''");
    }

    #[test]
    fn an_apostrophe_is_not_a_quote() {
        assert_eq!(escape("Bratu's problem"), "Bratu's problem");
        assert_eq!(escape("the solver's own"), "the solver's own");
    }

    #[test]
    fn three_dots_become_an_ellipsis() {
        assert_eq!(escape("and so on..."), r"and so on\ldots{}");
        // Two dots are not three.
        assert_eq!(escape("hmm.."), "hmm..");
    }
}
