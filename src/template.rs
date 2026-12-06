//! Filling templates in.
//!
//! Publisher templates are ordinary LaTeX with `${name}` placeholders. Dollar
//! signs are not used bare because LaTeX spends them on mathematics, so a
//! placeholder is always the `${...}` form; anything else is left alone.

use std::collections::BTreeMap;

use anyhow::{Result, bail};

/// Does this look like a variable name rather than stray LaTeX?
fn is_variable_name(name: &str) -> bool {
    !name.is_empty()
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Replace every `${name}` in `template` with its value.
///
/// An unknown or malformed placeholder is an error rather than a silent
/// passthrough, so a typo shows up as a build failure naming the variable.
pub fn render(template: &str, values: &BTreeMap<String, String>) -> Result<String> {
    let mut rendered = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(start) = rest.find("${") {
        let (before, tail) = rest.split_at(start);
        rendered.push_str(before);

        let after = &tail[2..];
        let Some(end) = after.find('}') else {
            bail!("a `${{` in the template is never closed");
        };

        let name = &after[..end];
        if !is_variable_name(name) {
            bail!(
                "`${{{name}}}` does not look like a variable name; \
                 templates use `${{name}}` and LaTeX mathematics stays as `$...$`"
            );
        }

        match values.get(name) {
            Some(value) => rendered.push_str(value),
            None => {
                let known: Vec<&str> = values.keys().map(String::as_str).collect();
                bail!(
                    "the template asks for `${{{name}}}` but nothing defines it; \
                     known variables: {}",
                    if known.is_empty() {
                        "(none)".to_string()
                    } else {
                        known.join(", ")
                    }
                );
            }
        }

        rest = &after[end + 1..];
    }

    rendered.push_str(rest);
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("title".to_string(), "A Title".to_string()),
            ("short-title".to_string(), "Short".to_string()),
        ])
    }

    #[test]
    fn substitutes_placeholders() {
        let out = render(r"\title{${title}} \shorttitle{${short-title}}", &values()).unwrap();
        assert_eq!(out, r"\title{A Title} \shorttitle{Short}");
    }

    #[test]
    fn leaves_mathematics_alone() {
        let out = render(r"$x$ and $\sigma_{ij}$ and $$a = b$$", &values()).unwrap();
        assert_eq!(out, r"$x$ and $\sigma_{ij}$ and $$a = b$$");
    }

    #[test]
    fn refuses_an_unknown_variable() {
        let error = render(r"\title{${titel}}", &values()).unwrap_err();
        let text = format!("{error}");
        assert!(text.contains("titel"), "{text}");
        assert!(
            text.contains("title"),
            "should list the known names: {text}"
        );
    }

    #[test]
    fn refuses_something_that_is_not_a_variable_name() {
        assert!(render(r"${Not a var}", &values()).is_err());
        assert!(render(r"${Uppercase}", &values()).is_err());
    }

    #[test]
    fn refuses_an_unclosed_placeholder() {
        assert!(render(r"${title", &values()).is_err());
    }

    #[test]
    fn substitutes_values_verbatim() {
        // A value containing braces or dollars must not be rescanned.
        let map = BTreeMap::from([("body".to_string(), r"$\frac{a}{{b}}$".to_string())]);
        assert_eq!(render("${body}", &map).unwrap(), r"$\frac{a}{{b}}$");
    }
}
