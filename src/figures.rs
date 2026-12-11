//! Figure handling: copy a paper's figures into the build directory,
//! converting SVGs to PDF on the way -- and draw them again as pictures, which
//! is what an author choosing a `@Fig:` reference needs to see.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::builder::{self, BuildOptions};
use crate::config::Config;
use crate::discover;
use crate::pictures;

/// Whether `dest` is already at least as new as `src`, and so is what this
/// build would write.
///
/// Converting an SVG costs a process launch, and a section preview converts
/// every one of them again on every save: a destination newer than its source
/// is the conversion this build would produce, so it is left where it is.
fn is_current(src: &Path, dest: &Path) -> bool {
    let modified = |path: &Path| std::fs::metadata(path).and_then(|data| data.modified());

    match (modified(src), modified(dest)) {
        (Ok(source), Ok(destination)) => destination >= source,
        _ => false,
    }
}

/// Convert one file if it is an SVG, otherwise copy it.
fn copy_or_convert(src: &Path, dest: &Path) -> Result<()> {
    let is_svg = src
        .extension()
        .map(|e| e.eq_ignore_ascii_case("svg"))
        .unwrap_or(false);

    if !is_svg {
        if is_current(src, dest) {
            return Ok(());
        }

        std::fs::copy(src, dest)
            .with_context(|| format!("cannot copy {} to {}", src.display(), dest.display()))?;
        return Ok(());
    }

    let pdf = dest.with_extension("pdf");
    if is_current(src, &pdf) {
        return Ok(());
    }

    let status = std::process::Command::new("rsvg-convert")
        .arg(src)
        .arg("-f")
        .arg("pdf")
        .arg("-o")
        .arg(&pdf)
        .status()
        .with_context(|| format!("cannot run rsvg-convert on {}", src.display()))?;

    if !status.success() {
        anyhow::bail!("rsvg-convert failed on {}", src.display());
    }

    Ok(())
}

/// Recursively copy `src` into `dest`, converting SVGs to PDF.
fn copy_tree(src: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest).with_context(|| format!("cannot create {}", dest.display()))?;

    for entry in std::fs::read_dir(src).with_context(|| format!("cannot read {}", src.display()))? {
        let entry = entry?;
        let path = entry.path();
        let target = dest.join(entry.file_name());

        if entry.file_type()?.is_dir() {
            copy_tree(&path, &target)?;
        } else {
            copy_or_convert(&path, &target)?;
        }
    }

    Ok(())
}

/// Stage `figures_dir` under `<build_dir>/<figures_dir>`, converting SVGs to PDF.
pub fn stage_dir(root: &Path, figures_dir: &str, build_dir: &Path) -> Result<()> {
    let src = root.join(figures_dir);
    if src.is_dir() {
        copy_tree(&src, &build_dir.join(figures_dir))?;
    }

    Ok(())
}

/// Recursively copy `src` flat into `dest` (no subdirectories), converting SVGs
/// to PDF and refusing filename collisions across subfolders.
fn copy_tree_flat(src: &Path, dest: &Path, seen: &mut BTreeMap<String, PathBuf>) -> Result<()> {
    std::fs::create_dir_all(dest).with_context(|| format!("cannot create {}", dest.display()))?;

    let mut entries: Vec<_> = std::fs::read_dir(src)
        .with_context(|| format!("cannot read {}", src.display()))?
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("cannot read {}", src.display()))?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            copy_tree_flat(&path, dest, seen)?;
        } else {
            let file_name = entry.file_name();
            let target = dest.join(&file_name);
            let staged_path = if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
            {
                target.with_extension("pdf")
            } else {
                target.clone()
            };
            let staged_name = staged_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Some(prev) = seen.get(&staged_name)
                && prev != &path
            {
                anyhow::bail!(
                    "flat figure filename collision: {} and {} both stage to {}",
                    prev.display(),
                    path.display(),
                    staged_name
                );
            }
            seen.insert(staged_name, path.clone());
            copy_or_convert(&path, &target)?;
        }
    }

    Ok(())
}

/// Strip directory prefixes from every `\includegraphics[...]{path}` argument
/// so all figure references are flat filenames (zero `/` slashes).
pub fn flatten_includegraphics_paths(tex: &str) -> String {
    const COMMAND: &str = "\\includegraphics";

    let mut out = String::with_capacity(tex.len());
    let mut rest = tex;

    while let Some(at) = rest.find(COMMAND) {
        let after_cmd = at + COMMAND.len();
        out.push_str(&rest[..after_cmd]);
        let tail = &rest[after_cmd..];

        // Skip leading whitespace before optional `[...]` or `{...}`.
        let ws_len = tail.len() - tail.trim_start().len();
        out.push_str(&tail[..ws_len]);
        let mut cursor = &tail[ws_len..];

        // Optional `[...]` block (a `]` inside `{...}` does not close it).
        if cursor.starts_with('[') {
            let mut brackets = 0usize;
            let mut braces = 0usize;
            let mut end = None;
            for (index, ch) in cursor.char_indices() {
                match ch {
                    '{' => braces += 1,
                    '}' => braces = braces.saturating_sub(1),
                    '[' if braces == 0 => brackets += 1,
                    ']' if braces == 0 => {
                        brackets = brackets.saturating_sub(1);
                        if brackets == 0 {
                            end = Some(index);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(end) = end {
                out.push_str(&cursor[..=end]);
                cursor = &cursor[end + 1..];
                let ws_len2 = cursor.len() - cursor.trim_start().len();
                out.push_str(&cursor[..ws_len2]);
                cursor = &cursor[ws_len2..];
            } else {
                rest = cursor;
                continue;
            }
        }

        // Braced `{path}` argument.
        if let Some(inner) = cursor.strip_prefix('{') {
            let mut depth = 1usize;
            let mut end = None;
            for (index, ch) in inner.char_indices() {
                match ch {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(index);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(end) = end {
                let path = &inner[..end];
                let flat = path.rsplit('/').next().unwrap_or(path);
                out.push('{');
                out.push_str(flat);
                out.push('}');
                rest = &inner[end + 1..];
                continue;
            }
        }

        rest = cursor;
    }

    out.push_str(rest);
    out
}

/// Stage figures flat at the root of `build_dir` and strip subfolder prefixes
/// from `\includegraphics` arguments in `tex`.
pub fn stage_flat(root: &Path, tex: &Path, figures_dir: &str, build_dir: &Path) -> Result<()> {
    let text =
        std::fs::read_to_string(tex).with_context(|| format!("cannot read {}", tex.display()))?;
    let flattened = flatten_includegraphics_paths(&text);
    std::fs::write(tex, flattened).with_context(|| format!("cannot write {}", tex.display()))?;

    let src = root.join(figures_dir);
    if src.is_dir() {
        let mut seen = BTreeMap::new();
        copy_tree_flat(&src, build_dir, &mut seen)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_figure_that_is_already_converted_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("plot.svg");
        let converted = dir.path().join("plot.pdf");

        std::fs::write(&source, "<svg/>").unwrap();
        // Nothing to reuse yet: the conversion has not happened.
        assert!(!is_current(&source, &converted));

        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(&converted, "%PDF").unwrap();
        // The conversion is newer than its source, so this build would write
        // what is already there.
        assert!(is_current(&source, &converted));

        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(&source, "<svg>edited</svg>").unwrap();
        // The source moved on: it is converted again.
        assert!(!is_current(&source, &converted));
    }

    #[test]
    fn flatten_includegraphics_strips_subfolders_without_touching_prose() {
        let tex = concat!(
            "All figures/diagrams are shown below.\n",
            "\\includegraphics[width=0.9\\linewidth,alt={A [nested] plot}]{figures/fig01_domain.pdf}\n",
            "\\pandocbounded{\\includegraphics[keepaspectratio]{figures/sub/fig02_mesh.pdf}}\n",
            "\\includegraphics{already_flat.pdf}\n",
        );
        let flat = flatten_includegraphics_paths(tex);
        assert!(flat.contains("All figures/diagrams are shown below."));
        assert!(flat.contains(
            "\\includegraphics[width=0.9\\linewidth,alt={A [nested] plot}]{fig01_domain.pdf}"
        ));
        assert!(
            flat.contains("\\pandocbounded{\\includegraphics[keepaspectratio]{fig02_mesh.pdf}}")
        );
        assert!(flat.contains("\\includegraphics{already_flat.pdf}"));
    }
}

/// Where the pictures of the figures live, inside the build directory.
pub const DIR: &str = "figures";

/// The index the editor reads, inside the build directory.
pub const INDEX: &str = "figures.toml";

/// One labeled figure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Figure {
    /// The label a reference names, e.g. `fig:levi-civita-permutations`.
    pub label: String,
    /// The image, as the generated LaTeX names it: relative to the build
    /// directory, and possibly without an extension, which LaTeX fills in.
    pub image: String,
    /// The Markdown it was written in, relative to the project root.
    pub file: String,
}

/// Draw every labeled figure of the project, and write the index.
///
/// Returns the index, which is the file the editor watches for.
///
/// There is no typesetting here, and that is the whole difference from an
/// equation: the images are already in the build directory, converted by the
/// conversion stage of a build, so a picture is one `pdftocairo` and nothing
/// else -- except where the image was not a PDF to begin with, and is already
/// the picture (see [`picture_of`]).
pub fn draw(root: &Path, config: &Config, options: &BuildOptions) -> Result<PathBuf> {
    let build_dir = builder::resolve_build_dir(root, config, options)?;

    // The images and the generated LaTeX both come from the conversion stage.
    let tex_only = BuildOptions {
        tex_only: true,
        ..options.clone()
    };
    builder::run(root, config, &tex_only)?;

    let figures = collect_document(root, config, &build_dir)?;
    let index_path = build_dir.join(INDEX);
    let previous = pictures::read_index(&index_path);
    let dir = build_dir.join(DIR);
    let labels: Vec<&str> = figures.iter().map(|figure| figure.label.as_str()).collect();
    let names = pictures::picture_names(&labels);

    // The picture is a function of the image's bytes, so that is what the digest
    // covers: a figure redrawn the same way is not drawn again, and one whose
    // source changed is.
    let mut cropped = Vec::new();
    let mut copied = Vec::new();
    let mut entries = Vec::new();

    for (position, figure) in figures.iter().enumerate() {
        let source = build_dir.join(&figure.image);
        let bytes =
            std::fs::read(&source).with_context(|| format!("cannot read {}", source.display()))?;
        let hash = pictures::hash(&[figure.image.as_bytes(), &bytes]);
        let picture = picture_of(&source, &names[position]);
        let image = format!("{DIR}/{}", picture.image);
        let path = build_dir.join(&image);
        let known = previous
            .get(&figure.label)
            .filter(|entry| entry.hash == hash && path.is_file());

        if known.is_none() {
            if picture.crop {
                cropped.push((source, path));
            } else {
                copied.push((source, path));
            }
        }

        // A copied image is drawn at its own size, so the index states none and
        // the editor shows it as it is.
        let (width, height) = match known {
            Some(entry) if picture.crop => (entry.width, entry.height),
            _ => (0.0, 0.0),
        };
        entries.push(pictures::Entry {
            label: figure.label.clone(),
            file: figure.file.clone(),
            image,
            hash,
            width,
            height,
        });
    }

    let changed = cropped.len() + copied.len();

    if changed == 0 {
        println!("note: {} figure(s) already up to date", entries.len());
    } else {
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("cannot create {}", dir.display()))?;

        let workers = pictures::workers(changed);
        println!("... drawing {changed} picture(s), {workers} at a time ...");
        // One page: a figure's image is one picture, and a document's page count
        // is not what an author is choosing between.
        pictures::each(&cropped, workers, |(source, svg)| {
            pictures::convert(source, 1, svg)
        })?;

        // An image that is already a picture is not redrawn, only put beside the
        // others where the index and the editor expect it.
        for (source, picture) in &copied {
            std::fs::copy(source, picture).with_context(|| {
                format!("cannot copy {} to {}", source.display(), picture.display())
            })?;
        }

        for entry in &mut entries {
            let path = build_dir.join(&entry.image);
            if !is_svg(&path) {
                continue;
            }
            if let Some((width, height)) = pictures::picture_size(&path) {
                entry.width = width;
                entry.height = height;
            }
        }
        println!("note: drew {changed} of {} figure(s)", entries.len());
    }

    let index = pictures::Index::new("", entries);
    pictures::write_index(&index_path, &index)?;

    Ok(index_path)
}

/// A figure's picture: the name it is written under in the build directory's
/// `figures/`, and whether it has to be cropped out of the image.
struct Picture {
    /// The name, relative to the build directory.
    image: String,
    /// Whether `pdftocairo` makes it from a PDF, rather than it being the image.
    crop: bool,
}

/// What a figure's picture is.
///
/// A PDF is cropped to an SVG, which is what `pdftocairo` makes and what the
/// editor draws. An image LaTeX included as it is -- a PNG or a JPEG, which the
/// build copies rather than converts -- is already a picture: `pdftocairo` reads
/// only PDF and PostScript, so it is copied as it is and keeps its own format,
/// and `name` (which says `.svg`, because that is what a cropped picture is)
/// only gives it the stem.
fn picture_of(source: &Path, name: &str) -> Picture {
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|extension| is_raster(extension));

    match extension {
        Some(extension) => Picture {
            image: Path::new(name)
                .with_extension(extension)
                .display()
                .to_string(),
            crop: false,
        },
        None => Picture {
            image: name.to_string(),
            crop: true,
        },
    }
}

/// The image formats the build leaves as they are, and an editor draws itself.
///
/// Everything else is a PDF here: an SVG was converted on its way into the build
/// directory, and the engine is what fills in an extension left off.
fn is_raster(extension: &str) -> bool {
    matches!(extension, "png" | "jpg" | "jpeg" | "gif" | "webp")
}

/// Whether a picture is the SVG `pdftocairo` wrote.
fn is_svg(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
}

/// Every labeled figure the project's generated LaTeX holds, in document order.
fn collect_document(root: &Path, config: &Config, build_dir: &Path) -> Result<Vec<Figure>> {
    let paper = discover::discover(root, config)?;
    let sources: Vec<(PathBuf, PathBuf)> = paper
        .sections
        .iter()
        .chain(paper.appendices.iter())
        .map(|section| (build_dir.join(&section.tex_name), section.markdown.clone()))
        .collect();

    let mut figures = Vec::new();

    for (tex, markdown) in sources {
        let text = std::fs::read_to_string(&tex)
            .with_context(|| format!("cannot read {}; run a build first", tex.display()))?;
        let file = markdown
            .strip_prefix(root)
            .unwrap_or(&markdown)
            .display()
            .to_string();

        for (label, named) in collect(&text) {
            let Some(image) = image_in(build_dir, &named) else {
                // A figure whose image is not there is the document's problem,
                // and saying so beats drawing nothing without a word.
                println!("note: {label} names {named}, which is not in the build directory");
                continue;
            };

            figures.push(Figure {
                label,
                image,
                file: file.clone(),
            });
        }
    }

    Ok(figures)
}

/// The labeled figures in one generated `.tex` file, in order.
///
/// The writer puts one `figure` environment around each labeled figure, with
/// the image and then the caption and the label, so this reads `xpaper`'s own
/// output. The image is the last brace group of the line that names it: the
/// options before it carry braces of their own (an `alt=` text may).
pub fn collect(tex: &str) -> Vec<(String, String)> {
    const PAIRS: [(&str, &str); 2] = [
        ("\\begin{figure}", "\\end{figure}"),
        ("\\begin{figure*}", "\\end{figure*}"),
    ];

    let mut figures = Vec::new();
    let mut rest = tex;

    while let Some((start, open, close)) = PAIRS
        .iter()
        .filter_map(|&(open, close)| rest.find(open).map(|at| (at, open, close)))
        .min_by_key(|&(at, _, _)| at)
    {
        let after = &rest[start + open.len()..];
        let Some(end) = after.find(close) else {
            break;
        };
        let block = &after[..end];

        let label = block.find("\\label{fig:").and_then(|at| {
            let rest = &block[at + "\\label{".len()..];
            rest.find('}').map(|end| rest[..end].to_string())
        });
        let image = includegraphics_argument(block).map(str::to_string);

        if let (Some(label), Some(image)) = (label, image) {
            figures.push((label, image));
        }

        rest = &after[end + close.len()..];
    }

    figures
}

/// The image an `\includegraphics` in a block names.
///
/// Not the last brace group on a line: the writer wraps an image that states no
/// size of its own in `\pandocbounded{...}`, and an `alt=` text inside the option
/// block may carry braces of its own, so the argument has to be found by counting
/// them.
fn includegraphics_argument(block: &str) -> Option<&str> {
    const COMMAND: &str = "\\includegraphics";

    let at = block.find(COMMAND)? + COMMAND.len();
    let rest = block[at..].trim_start();

    // The optional block first: a `]` inside a brace group does not close it.
    let rest = if rest.starts_with('[') {
        let mut brackets = 0usize;
        let mut braces = 0usize;
        let mut end = None;

        for (index, character) in rest.char_indices() {
            match character {
                '{' => braces += 1,
                '}' => braces = braces.saturating_sub(1),
                '[' => brackets += 1,
                ']' => {
                    brackets -= 1;
                    if brackets == 0 {
                        end = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }

        &rest[end? + 1..]
    } else {
        rest
    };

    // Then the path, as the first brace group after it.
    let rest = rest.trim_start().strip_prefix('{')?;
    let mut depth = 1usize;

    for (index, character) in rest.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[..index]);
                }
            }
            _ => {}
        }
    }

    None
}

/// The image a name refers to, with the extension LaTeX would fill in.
///
/// `figures/hardening-softening-1d` is a `.pdf` on disk: the writer leaves
/// the extension off when the source had none, and the engine is what finds it.
/// This does the same, in the order pdfLaTeX looks.
fn image_in(build_dir: &Path, named: &str) -> Option<String> {
    const EXTENSIONS: &[&str] = &["", ".pdf", ".png", ".jpg", ".jpeg", ".svg"];

    for extension in EXTENSIONS {
        let candidate = format!("{named}{extension}");
        if build_dir.join(&candidate).is_file() {
            return Some(candidate);
        }
    }

    None
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn a_labeled_figure_is_read_from_the_writers_own_output() {
        // What the writer emits, including an option block whose `alt=` text
        // carries braces and a path without an extension.
        let tex = concat!(
            "\\begin{figure}\n",
            "    \\centering\n",
            "    \\includegraphics[width=2.29in,alt={A plot of $y=x^2$.}]{figures/plot}\n",
            "    \\caption{A plot.}\n",
            "    \\label{fig:plot}\n",
            "    \\end{figure}\n",
            // An image with no size of its own is wrapped by the writer, and its
            // path is then followed by two closing braces rather than one.
            "\\begin{figure}\n",
            "    \\centering\n",
            "    \\pandocbounded{\\includegraphics[keepaspectratio,alt={A system, [bracketed].}]{figures/system}}\n",
            "    \\caption{A system.}\n",
            "    \\label{fig:system}\n",
            "    \\end{figure}\n",
            "\\begin{figure}\n",
            "    \\includegraphics{a.png}\n",
            "    \\end{figure}\n",
        );

        assert_eq!(
            collect(tex),
            vec![
                ("fig:plot".to_string(), "figures/plot".to_string()),
                ("fig:system".to_string(), "figures/system".to_string()),
            ]
        );
    }

    #[test]
    fn the_extension_latex_would_fill_in_is_found() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("plot.pdf"), "%PDF").unwrap();
        std::fs::write(dir.path().join("photo.jpg"), "jpeg").unwrap();

        // Named without an extension, as the writer leaves it.
        assert_eq!(image_in(dir.path(), "plot"), Some("plot.pdf".to_string()));
        // Named as it is, and found as it is.
        assert_eq!(
            image_in(dir.path(), "photo.jpg"),
            Some("photo.jpg".to_string())
        );
        assert_eq!(image_in(dir.path(), "missing"), None);
    }

    #[test]
    fn a_pdf_is_cropped_and_a_raster_is_its_own_picture() {
        let pdf = picture_of(Path::new("figures/plot.pdf"), "figures/plot.svg");
        assert_eq!(pdf.image, "figures/plot.svg");
        assert!(pdf.crop);

        // An image the build left alone is copied, and keeps its own extension:
        // `pdftocairo` could not read it, and there is nothing to crop.
        let png = picture_of(Path::new("figures/panels.PNG"), "figures/panels.svg");
        assert_eq!(png.image, "figures/panels.png");
        assert!(!png.crop);

        // A name LaTeX left without an extension is the PDF the engine found.
        let bare = picture_of(Path::new("figures/plot"), "figures/plot.svg");
        assert_eq!(bare.image, "figures/plot.svg");
        assert!(bare.crop);
    }
}
