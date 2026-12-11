//! The `lang=` wrappers: raw LaTeX emitted in place of a code block.
//!
//! Four are left: `rust` and `rust-tiny` for code listings, `tex-listing` for
//! a listing the project keeps as LaTeX, and `tex-table` for a table. They
//! emit a plain `lstlisting` float or a `table` environment.
//!
//! Figures are not here. A figure is a Markdown image -- see
//! `crate::markdown::writer::emit_figure` -- and legacy fenced `figure=`,
//! `figure2=`, `figure4=` and `my-fig` forms are gone.

/// The caption used when the block does not give one.
pub const DEFAULT_CAPTION: &str = "The caption goes here.";

/// The label used when the block does not give one.
pub const DEFAULT_LABEL: &str = "#lst:mycode";

/// A listing float.
fn listing(options: &str, content: &str) -> String {
    format!("\n\\begin{{lstlisting}}[{options}]\n{content}\\end{{lstlisting}}\n")
}

/// Wrap `content` according to the block's `lang`, if it names a wrapper.
pub fn wrap(lang: &str, caption: &str, label: &str, content: &str) -> Option<String> {
    let caption = if caption.is_empty() {
        DEFAULT_CAPTION
    } else {
        caption
    };
    let label = if label.is_empty() {
        DEFAULT_LABEL
    } else {
        label
    };

    let wrapped = match lang {
        "rust" => listing(
            &format!("float=htbp, caption={{{caption}}}, label={{{label}}}"),
            content,
        ),
        "rust-tiny" => listing(
            &format!(
                "basicstyle=\\ttfamily\\tiny, float=htbp, caption={{{caption}}}, label={{{label}}}"
            ),
            content,
        ),
        "tex-listing" => listing(
            &format!("float=htbp, caption={{{caption}}}, label={{{label}}}"),
            content,
        ),
        "tex-table" => format!(
            "\n\\begin{{table}}[!t]\n\\caption{{{caption}}}\n{content}\n\\label{{{label}}}\n\\end{{table}}\n"
        ),
        "tex-table-wide" => format!(
            "\n\\begin{{table*}}[!t]\n\\caption{{{caption}}}\n{content}\n\\label{{{label}}}\n\\end{{table*}}\n"
        ),
        _ => return None,
    };

    Some(wrapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_becomes_a_listing_float() {
        let out = wrap("rust", "A box", "lst:x", "fn main() {}\n").unwrap();
        assert_eq!(
            out,
            "\n\\begin{lstlisting}[float=htbp, caption={A box}, label={lst:x}]\nfn main() {}\n\\end{lstlisting}\n"
        );
    }

    #[test]
    fn tex_table_wraps_content_between_caption_and_label() {
        let out = wrap(
            "tex-table",
            "T",
            "tbl:x",
            "\\begin{tabular}{l}a\\end{tabular}",
        )
        .unwrap();
        assert_eq!(
            out,
            "\n\\begin{table}[!t]\n\\caption{T}\n\\begin{tabular}{l}a\\end{tabular}\n\\label{tbl:x}\n\\end{table}\n"
        );
    }

    #[test]
    fn tex_table_wide_emits_starred_two_column_table_float() {
        let out = wrap(
            "tex-table-wide",
            "Wide T",
            "tbl:wide",
            "\\begin{tabular}{ll}a & b\\end{tabular}",
        )
        .unwrap();
        assert_eq!(
            out,
            "\n\\begin{table*}[!t]\n\\caption{Wide T}\n\\begin{tabular}{ll}a & b\\end{tabular}\n\\label{tbl:wide}\n\\end{table*}\n"
        );
    }

    #[test]
    fn missing_caption_and_label_get_the_lua_defaults() {
        let out = wrap("tex-table", "", "", "body\n").unwrap();
        assert!(out.contains(DEFAULT_CAPTION), "{out}");
        assert!(out.contains(DEFAULT_LABEL), "{out}");
    }

    #[test]
    fn rust_tiny_differs_only_in_the_font_size() {
        let out = wrap("rust-tiny", "T", "l", "x\n").unwrap();
        assert!(out.contains("basicstyle=\\ttfamily\\tiny"), "{out}");
    }

    #[test]
    fn tex_listing_is_a_float_around_the_listing() {
        let out = wrap("tex-listing", "T", "lst:x", "a ┌ b\n").unwrap();
        assert!(out.contains("\\begin{lstlisting}[float=htbp"), "{out}");
        assert!(out.contains("a ┌ b"), "{out}");
    }

    #[test]
    fn an_unknown_language_is_not_wrapped() {
        assert!(wrap("python", "c", "l", "x").is_none());
        assert!(wrap("", "c", "l", "x").is_none());
        // The two wrappers nothing in the corpus used are gone, and so are the
        // fenced figure forms.
        for gone in ["out", "tex-algorithm", "my-fig"] {
            assert!(wrap(gone, "c", "l", "x").is_none(), "{gone}");
        }
    }
}
