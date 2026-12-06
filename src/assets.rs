//! Assets that `xpaper` ships with and writes into each build directory.
//!
//! `commands.tex` and `listings-rust.tex` are bundled directly in the binary so
//! every paper can `\input` them without keeping duplicate copies. Paper-specific
//! macros belong in an optional `macros.tex` beside `xpaper.toml`, and citations
//! come from the paper's `references.bib` (managed by [`crate::bib`]).

use std::borrow::Cow;

/// The listing template, with `@NAME@` placeholders for the keyword classes.
pub const LISTINGS_RUST_TEMPLATE: &str = include_str!("../assets/listings-rust.tex");

/// The mathematics commands every project's preamble inputs.
pub const COMMANDS_TEX: &str = include_str!("../assets/commands.tex");

/// The placeholders, and the lists that replace them.
fn substitutions() -> [(&'static str, String); 5] {
    [
        ("@RUST_FUNCTIONS@", crate::listings::FUNCTIONS.join(",")),
        ("@RUST_METHODS@", crate::listings::METHODS.join(",")),
        ("@RUST_TYPES@", crate::listings::TYPES.join(",")),
        ("@RUST_VARIABLES@", crate::listings::VARIABLES.join(",")),
        ("@RUST_BUILTINS@", crate::listings::BUILTINS.join(",")),
    ]
}

/// Fill the listing template in with the vocabulary the tool ships.
pub fn listings_rust() -> String {
    let mut text = LISTINGS_RUST_TEMPLATE.to_string();
    for (placeholder, value) in substitutions() {
        text = text.replace(placeholder, &value);
    }
    text
}

/// The assets to write into a build directory, as `(file name, contents)`.
pub fn bundled() -> Vec<(&'static str, Cow<'static, [u8]>)> {
    vec![
        (
            "listings-rust.tex",
            Cow::Owned(listings_rust().into_bytes()),
        ),
        ("commands.tex", Cow::Borrowed(COMMANDS_TEX.as_bytes())),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_placeholder_in_the_template_is_substituted() {
        let rendered = listings_rust();

        for (placeholder, _) in substitutions() {
            assert!(
                LISTINGS_RUST_TEMPLATE.contains(placeholder),
                "{placeholder} is no longer in the template"
            );
            assert!(
                !rendered.contains(placeholder),
                "{placeholder} was left unsubstituted"
            );
        }
    }

    #[test]
    fn keyword_lists_are_substituted_as_literals() {
        let rendered = listings_rust();

        assert!(
            rendered.contains("morekeywords=[4]{Tensor1,Tensor2"),
            "{rendered}"
        );
        assert!(
            rendered.contains(&format!(
                "morekeywords=[2]{{{},",
                crate::listings::FUNCTIONS[0]
            )),
            "{rendered}"
        );
    }

    #[test]
    fn the_shared_assets_are_bundled_for_every_project() {
        let bundled = bundled();
        let names: Vec<&str> = bundled.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["listings-rust.tex", "commands.tex"]);
        assert!(COMMANDS_TEX.contains(r"\newcommand"), "{COMMANDS_TEX}");
    }

    #[test]
    fn the_tools_vocabulary_reaches_the_template() {
        let rendered = listings_rust();
        assert!(rendered.contains("println"), "{rendered}");
        assert!(rendered.contains(crate::listings::TYPES[0]), "{rendered}");
    }
}
