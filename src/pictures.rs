//! Pictures of what a reference names, for the editor to show.
//!
//! An equation and a figure are the same problem to an author choosing a label:
//! the label and the heading do not say which one it is, and a picture does. This
//! module is everything the two have in common -- the index the editor reads, the
//! SVG beside it, the white background, the size, and the plumbing that renders
//! several of them at once -- so that `equations.rs` and `figures.rs` are each
//! about their own subject.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::builder::BuildOptions;
use crate::config::Config;

/// How long a service waits for the project's files to settle before rendering.
///
/// A render is work and a writer saves more than once in a while, so the text is
/// given time: a paragraph typed in four saves is one render rather than four.
pub(crate) const SETTLED: Duration = Duration::from_millis(1400);

/// One picture, as the editor reads it.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Entry {
    /// The label a reference names, which is what the editor matches against.
    pub label: String,
    /// The Markdown the equation or figure is written in.
    pub file: String,
    /// The picture, relative to the build directory.
    pub image: String,
    /// A digest of the picture's inputs, so an unchanged one is not drawn twice.
    /// Text rather than a number because a 64-bit digest does not fit the signed
    /// integer TOML has: half of them are larger than it, and a reader is right to
    /// refuse the file.
    pub hash: String,
    /// The picture's own width and height, in points.
    pub width: f64,
    pub height: f64,
}

/// Everything the editor reads at once.
#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Index {
    /// Seconds since the epoch: a reader can tell a stale index from a fresh one.
    pub generated: u64,
    /// The engine the pictures were typeset with, when one was.
    pub engine: String,
    /// The pictures, in document order.
    pub pictures: Vec<Entry>,
}

impl Index {
    /// An index of these pictures, made now.
    pub fn new(engine: &str, pictures: Vec<Entry>) -> Self {
        Index {
            generated: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|since| since.as_secs())
                .unwrap_or(0),
            engine: engine.to_string(),
            pictures,
        }
    }
}

/// A digest of what a picture is made of, as the text the index carries.
pub(crate) fn hash(parts: &[&[u8]]) -> String {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for part in parts {
        part.hash(&mut hasher);
    }
    hasher.finish().to_string()
}

/// The file name each picture is written under.
///
/// `eq:sec2-helmholtz` becomes `sec2-helmholtz.svg`: the namespace goes,
/// because the label says what kind of thing it is and the directory says it
/// again, and anything a filesystem would rather not carry becomes a dash. Two
/// labels that would land on one name are told apart by their own digest, since a
/// shared name would mean a wrong picture.
pub(crate) fn picture_names(labels: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = Vec::with_capacity(labels.len());
    let mut seen: BTreeMap<String, String> = BTreeMap::new();

    for label in labels {
        let mut name = format!("{}.svg", slug(label));

        if seen.get(&name).is_some_and(|first| first != label) {
            name = format!("{}-{:08x}.svg", slug(label), label_hash(label));
        } else {
            seen.insert(name.clone(), label.to_string());
        }

        names.push(name);
    }

    names
}

/// A short digest of a label, to tell two that would share a file name apart.
fn label_hash(label: &str) -> u32 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    label.hash(&mut hasher);
    hasher.finish() as u32
}

/// The readable part of a label, as a file name.
fn slug(label: &str) -> String {
    let name = match label.split_once(':') {
        Some((_, rest)) => rest,
        None => label,
    };
    let mut out = String::with_capacity(name.len());

    for character in name.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
            out.push(character);
        } else {
            out.push('-');
        }
    }

    if out.is_empty() {
        out.push_str("picture");
    }

    out
}

/// How many conversions to run at once: what the machine has, and no more than
/// there is work for.
pub(crate) fn workers(pages: usize) -> usize {
    /// Enough to keep a large machine busy without a fork bomb.
    const MOST: usize = 16;

    let available = std::thread::available_parallelism().map_or(4, |cpus| cpus.get());

    available.clamp(1, MOST).min(pages.max(1))
}

/// Convert each item, several at a time.
///
/// Each conversion launches one short-lived `pdftocairo` process over independent
/// files, so running them in parallel avoids sequential waiting.
pub(crate) fn each<T, F>(items: &[T], workers: usize, job: F) -> Result<()>
where
    T: Sync,
    F: Fn(&T) -> Result<()> + Sync,
{
    if items.is_empty() {
        return Ok(());
    }

    let chunk = items.len().div_ceil(workers);
    // Borrowed rather than moved: a worker only calls it, and a reference to it
    // is `Send` exactly when the job is `Sync`.
    let job = &job;

    std::thread::scope(|scope| -> Result<()> {
        let mut running = Vec::new();

        for part in items.chunks(chunk) {
            running.push(scope.spawn(move || -> Result<()> {
                for item in part {
                    job(item)?;
                }
                Ok(())
            }));
        }

        for worker in running {
            match worker.join() {
                Ok(result) => result?,
                // A panic in a worker is not a partial picture to be passed over.
                Err(_) => bail!("a thread drawing the pictures panicked"),
            }
        }

        Ok(())
    })
}

/// One page of a PDF, as an SVG, on the page's own background.
pub(crate) fn convert(pdf: &Path, page: usize, svg: &Path) -> Result<()> {
    let status = Command::new("pdftocairo")
        .arg("-svg")
        .arg("-f")
        .arg(page.to_string())
        .arg("-l")
        .arg(page.to_string())
        .arg(pdf)
        .arg(svg)
        .status()
        .context("cannot run pdftocairo; is poppler installed?")?;

    if !status.success() {
        bail!("pdftocairo could not draw page {page} of {}", pdf.display());
    }

    let text =
        std::fs::read_to_string(svg).with_context(|| format!("cannot read {}", svg.display()))?;
    std::fs::write(svg, with_background(&text))
        .with_context(|| format!("cannot write {}", svg.display()))?;

    Ok(())
}

/// The picture on the page's own background.
///
/// `pdftocairo` writes the drawing and nothing behind it, so a picture is
/// transparent: in a dark editor the mathematics is black on dark and cannot be
/// read. This is what the page the picture was cut from has behind it.
fn with_background(svg: &str) -> String {
    const BACKGROUND: &str =
        "<rect x=\"0\" y=\"0\" width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>";

    if svg.contains(BACKGROUND) {
        return svg.to_string();
    }

    // Immediately after the root element's opening tag, so it is behind
    // everything else that follows.
    let Some(root) = svg.find("<svg") else {
        return svg.to_string();
    };
    let Some(end) = svg[root..].find('>') else {
        return svg.to_string();
    };
    let at = root + end + 1;

    let mut out = String::with_capacity(svg.len() + BACKGROUND.len() + 1);
    out.push_str(&svg[..at]);
    out.push('\n');
    out.push_str(BACKGROUND);
    out.push_str(&svg[at..]);
    out
}

/// The width and height an SVG declares, in points.
pub(crate) fn picture_size(svg: &Path) -> Option<(f64, f64)> {
    let text = std::fs::read_to_string(svg).ok()?;
    let head = &text[..text.len().min(400)];
    Some((attribute(head, "width")?, attribute(head, "height")?))
}

/// The number in `name="12.3pt"`.
fn attribute(head: &str, name: &str) -> Option<f64> {
    let at = head.find(&format!("{name}=\""))? + name.len() + 2;
    let rest = &head[at..];
    let end = rest.find('"')?;
    rest[..end].trim_end_matches("pt").parse().ok()
}

/// The index a previous run left, by label, if it is still readable.
pub(crate) fn read_index(path: &Path) -> BTreeMap<String, Entry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(index) = toml::from_str::<Index>(&text) else {
        return BTreeMap::new();
    };

    index
        .pictures
        .into_iter()
        .map(|entry| (entry.label.clone(), entry))
        .collect()
}

/// Write an index so that a reader sees either the old one or the new one.
///
/// The editor may read it at any moment, and half a file is not a smaller index:
/// it is a parse error at best and a truncated one at worst.
pub(crate) fn write_index(path: &Path, index: &Index) -> Result<()> {
    let text = toml::to_string(index).context("cannot write the picture index")?;
    let temporary = path.with_extension("toml.tmp");
    std::fs::write(&temporary, text)
        .with_context(|| format!("cannot write {}", temporary.display()))?;
    std::fs::rename(&temporary, path).with_context(|| format!("cannot write {}", path.display()))
}

/// Which pictures a run draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Only the equations.
    Equations,
    /// Only the figures.
    Figures,
    /// Both, which is what the editor shows.
    Both,
}

impl Kind {
    /// The kind the two flags ask for.
    ///
    /// Neither flag, or both of them, is both kinds: `--equations` and
    /// `--figures` narrow a run, and asking for both narrows nothing. Naming
    /// the two together is therefore allowed rather than refused -- a script
    /// that builds its arguments from flags should not have to know that.
    pub fn from_flags(equations: bool, figures: bool) -> Self {
        match (equations, figures) {
            (true, false) => Kind::Equations,
            (false, true) => Kind::Figures,
            _ => Kind::Both,
        }
    }
}

/// Draw the pictures of one kind, and return the indexes written.
pub fn run_kind(
    root: &Path,
    config: &Config,
    options: &BuildOptions,
    kind: Kind,
) -> Result<Vec<PathBuf>> {
    match kind {
        Kind::Equations => Ok(vec![crate::equations::run(root, config, options)?]),
        Kind::Figures => Ok(vec![crate::figures::draw(root, config, options)?]),
        Kind::Both => run(root, config, options),
    }
}

/// Draw both kinds of picture, and return the two indexes.
///
/// The equations first: they are the slower half, and an author waiting on them
/// would rather see them finished than wait for the figures behind them.
pub fn run(root: &Path, config: &Config, options: &BuildOptions) -> Result<Vec<PathBuf>> {
    let equations = crate::equations::run(root, config, options)?;
    let figures = crate::figures::draw(root, config, options)?;

    Ok(vec![equations, figures])
}

/// Draw now, and again whenever the project's files change.
///
/// This is the service the editor may leave running: the pictures are then
/// already there when a label is being chosen.
pub fn watch(root: &Path, config: &Config, options: &BuildOptions) -> Result<()> {
    watch_with(root, config, options, |root, config, options| {
        run(root, config, options).map(|_| ())
    })
}

/// Draw one kind now, and again whenever the project's files change.
///
/// One kind at a time is the same poller and the same settling: narrowing the
/// run must not change when it runs, or a watcher and a one-off would no longer
/// mean the same thing.
pub fn watch_kind(root: &Path, config: &Config, options: &BuildOptions, kind: Kind) -> Result<()> {
    watch_with(root, config, options, |root, config, options| {
        run_kind(root, config, options, kind).map(|_| ())
    })
}

/// Draw now, and again whenever the project's files change, whatever the caller draws.
///
/// The two callers above narrow *what* is drawn, not *when*: the poller and the
/// settling are this one function, so a one-kind run and a both-kinds run watch
/// the same files and react at the same moment.
pub(crate) fn watch_with<F>(
    root: &Path,
    config: &Config,
    options: &BuildOptions,
    mut draw: F,
) -> Result<()>
where
    F: FnMut(&Path, &Config, &BuildOptions) -> Result<()>,
{
    let mut first = true;

    crate::watch::run_settled(root, config, SETTLED, || {
        // `--clean` is a one-off. Emptying the build directory before every
        // render would throw away every picture that had not changed, which is
        // the point of the digests.
        let options = BuildOptions {
            clean: first && options.clean,
            ..options.clone()
        };
        first = false;

        draw(root, config, &options)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neither_flag_or_both_draws_every_picture() {
        // `--equations --figures` narrows nothing, so it is the default rather
        // than a conflict: a script must not have to know that.
        assert_eq!(Kind::from_flags(false, false), Kind::Both);
        assert_eq!(Kind::from_flags(true, true), Kind::Both);
        assert_eq!(Kind::from_flags(true, false), Kind::Equations);
        assert_eq!(Kind::from_flags(false, true), Kind::Figures);
    }

    #[test]
    fn a_picture_name_keeps_the_label_readable() {
        assert_eq!(slug("eq:sec2-helmholtz"), "sec2-helmholtz");
        assert_eq!(
            slug("fig:levi-civita-permutations"),
            "levi-civita-permutations"
        );
        assert_eq!(slug("eq:a:b c"), "a-b-c");
        assert_eq!(slug("eq:"), "picture");
    }

    #[test]
    fn labels_that_would_share_a_picture_do_not() {
        // `eq:a:b` and `eq:a-b` both slug to `a-b`, and a shared name would show
        // one picture for the other.
        let names = picture_names(&["eq:a:b", "eq:a-b"]);

        assert_eq!(names.len(), 2);
        assert_ne!(names[0], names[1]);
    }

    #[test]
    fn a_picture_carries_its_own_background() {
        // `pdftocairo` leaves the picture transparent, which in a dark editor is
        // black drawing on dark.
        let svg = "<svg width=\"10pt\" height=\"2pt\"><defs><path id=\"g\"/></defs><use href=\"#g\"/></svg>";
        let painted = with_background(svg);

        assert!(painted.contains("fill=\"#ffffff\""));
        assert!(
            painted.find("#ffffff").unwrap() < painted.find("<use").unwrap(),
            "the background has to be behind the drawing"
        );
        // Painting it twice would not be a different picture, but it would be a
        // bigger file, and the check is also what keeps a rerun idempotent.
        assert_eq!(with_background(&painted), painted);
    }

    #[test]
    fn the_size_of_a_picture_is_read_from_the_svg() {
        let dir = tempfile::tempdir().unwrap();
        let svg = dir.path().join("e.svg");
        std::fs::write(
            &svg,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"335.64pt\" height=\"28.19pt\" \
             viewBox=\"0 0 335.64 28.19\">\n</svg>\n",
        )
        .unwrap();

        assert_eq!(picture_size(&svg), Some((335.64, 28.19)));
    }

    #[test]
    fn conversions_are_shared_out_but_never_more_than_there_is_work_for() {
        // One picture is one conversion, however many cores the machine has, and
        // a large document does not start more processes than the cap allows.
        assert_eq!(workers(1), 1);
        assert!(workers(3) <= 3);
        assert!(workers(10_000) <= 16);
        assert!(workers(10_000) >= 1);
    }

    #[test]
    fn a_written_index_can_be_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("equations.toml");
        let index = Index::new(
            "xelatex",
            vec![Entry {
                label: "eq:x".to_string(),
                file: "ch/01.md".to_string(),
                image: "equations/x.svg".to_string(),
                // Past TOML's signed 64-bit integer: written as a number it
                // would be a file the editor's parser refuses.
                hash: u64::MAX.to_string(),
                width: 10.0,
                height: 2.5,
            }],
        );

        write_index(&path, &index).unwrap();
        let read = read_index(&path);

        assert_eq!(read["eq:x"].hash, u64::MAX.to_string());
        assert_eq!(read["eq:x"].width, 10.0);
        assert!(!path.with_extension("toml.tmp").exists());
    }

    #[test]
    fn a_digest_is_text_because_a_number_would_not_fit() {
        // The point of the text: the editor's TOML parser refuses an integer past
        // a signed 64-bit one, and a `u64` digest is half the time past it.
        assert!(hash(&[b"a", b"b"]).parse::<u64>().is_ok());
        assert_eq!(hash(&[b"a", b"b"]), hash(&[b"a", b"b"]));
        assert_ne!(hash(&[b"a", b"b"]), hash(&[b"a", b"c"]));
    }
}
