//! Rewriting image extensions so the LaTeX names the file that exists.
//!
//! A figure is converted to PDF, and `\includegraphics` has to name the
//! converted file: an `.svg` destination becomes `.pdf`. Left alone, the
//! dialect's own form for an SVG is `\includesvg`, which needs the `svg`
//! package and Inkscape. This is what the `handle-svg.lua` filter did.
//!
//! Only image destinations are touched, and never inside a code span.

/// Does this destination name an SVG?
fn is_svg(dest: &str) -> bool {
    dest.len() >= 4 && dest[dest.len() - 4..].eq_ignore_ascii_case(".svg")
}

/// Rewrite the path inside an image destination, keeping any title intact.
fn rewrite_destination(destination: &str) -> String {
    let trimmed = destination.trim_start();
    let leading = &destination[..destination.len() - trimmed.len()];

    // `<path with spaces>` form.
    if let Some(rest) = trimmed.strip_prefix('<')
        && let Some((path, tail)) = rest.split_once('>')
    {
        {
            let path = if is_svg(path) {
                format!("{}.pdf", &path[..path.len() - 4])
            } else {
                path.to_string()
            };
            return format!("{leading}<{path}>{tail}");
        }
    }

    // `path "title"` form.
    let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let (path, tail) = trimmed.split_at(end);

    if is_svg(path) {
        format!("{leading}{}.pdf{tail}", &path[..path.len() - 4])
    } else {
        destination.to_string()
    }
}

/// Rewrite `.svg` image destinations in a run of prose.
pub fn rewrite(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_code = false;

    while i < chars.len() {
        // Track code spans so that `![](x.svg)` inside one is left alone.
        if chars[i] == '`' {
            let run = chars[i..].iter().take_while(|c| **c == '`').count();
            for _ in 0..run {
                out.push('`');
            }
            i += run;
            in_code = !in_code;
            continue;
        }

        // An image: `![alt](destination)`.
        if !in_code && chars[i] == '!' && chars.get(i + 1) == Some(&'[') {
            out.push('!');
            out.push('[');
            let mut j = i + 2;
            let mut depth = 1;

            while j < chars.len() {
                let c = chars[j];
                out.push(c);
                if c == '[' {
                    depth += 1;
                } else if c == ']' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                j += 1;
            }

            if chars.get(j + 1) == Some(&'(') {
                out.push('(');
                let mut k = j + 2;
                let mut depth = 1;
                let mut destination = String::new();

                while k < chars.len() {
                    let c = chars[k];
                    if c == '(' {
                        depth += 1;
                    } else if c == ')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    destination.push(c);
                    k += 1;
                }

                out.push_str(&rewrite_destination(&destination));
                if k < chars.len() {
                    out.push(')');
                    i = k + 1;
                    continue;
                }
            }

            i = j + 1;
            continue;
        }

        out.push(chars[i]);
        i += 1;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_svg_images() {
        assert_eq!(
            rewrite("![A plot](figures/plot.svg)"),
            "![A plot](figures/plot.pdf)"
        );
    }

    #[test]
    fn keeps_attributes_and_case() {
        assert_eq!(
            rewrite("![x](fig/plot.SVG){#fig:x width=50%}"),
            "![x](fig/plot.pdf){#fig:x width=50%}"
        );
    }

    #[test]
    fn leaves_other_images_alone() {
        assert_eq!(rewrite("![x](fig/plot.png)"), "![x](fig/plot.png)");
        assert_eq!(rewrite("![x](fig/no-extension)"), "![x](fig/no-extension)");
    }

    #[test]
    fn keeps_a_title() {
        assert_eq!(
            rewrite("![x](fig/plot.svg \"The title\")"),
            "![x](fig/plot.pdf \"The title\")"
        );
    }

    #[test]
    fn handles_the_angle_bracket_form() {
        assert_eq!(
            rewrite("![x](<fig/my plot.svg>)"),
            "![x](<fig/my plot.pdf>)"
        );
    }

    #[test]
    fn does_not_touch_links_or_code_spans() {
        assert_eq!(rewrite("[a link](fig/plot.svg)"), "[a link](fig/plot.svg)");
        assert_eq!(rewrite("`![](a.svg)`"), "`![](a.svg)`");
    }

    #[test]
    fn handles_several_images() {
        assert_eq!(
            rewrite("![a](a.svg) and ![b](b.svg)"),
            "![a](a.pdf) and ![b](b.pdf)"
        );
    }
}
