//! Rebuilding whenever the project's files change.
//!
//! This polls modification times rather than watching the filesystem for
//! events: one thread, no dependency, and it behaves the same on every
//! platform. A second of latency is not noticeable next to a build.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;

use crate::config::Config;

/// How often to look for changes.
const INTERVAL: Duration = Duration::from_millis(700);

/// Directories never worth watching.
const IGNORED: &[&str] = &[".git", "target", "node_modules", "__pycache__"];

/// Build, then rebuild whenever a file under `root` changes.
///
/// A failed build is reported and then waited through, not fatal: the point is
/// to keep trying as the text is edited.
pub fn run(root: &Path, config: &Config, build: impl FnMut() -> Result<()>) -> Result<()> {
    run_settled(root, config, Duration::ZERO, build)
}

/// Build, then rebuild once a change has been quiet for `settled`.
///
/// A watcher whose build is expensive wants the quiet. Without it, a save made
/// while a build is running starts another build as soon as the first ends, and
/// a paragraph typed in four saves is four builds -- which for the equations is
/// four engine passes over the whole document. Nothing is lost by waiting: the
/// build reads the files as they are when it starts.
pub fn run_settled(
    root: &Path,
    config: &Config,
    settled: Duration,
    mut build: impl FnMut() -> Result<()>,
) -> Result<()> {
    // The root is resolved once, because the walk builds every path from it and
    // the build directory is compared against those paths. `xpaper pictures
    // --watch` is run *in* the project directory, so its root is `.`, while a
    // build directory that exists resolves to an absolute path -- and a watcher
    // that cannot match the two watches the pictures it just drew. Two of them
    // then redraw for each other without end; one of them rebuilds whenever any
    // other command touches the build directory.
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let build_dir = resolve_build_dir(&root, config);

    println!("watching {} (ctrl-c to stop)", root.display());
    if let Some(dir) = &build_dir {
        println!("  ignoring {}", dir.display());
    }

    loop {
        if let Err(error) = build() {
            eprintln!("error: {error:#}");
        }

        let mut seen = snapshot(&root, build_dir.as_deref())?;

        if let Some(path) = wait_for_change(&root, build_dir.as_deref(), &mut seen, settled)? {
            println!("... {path} changed, rebuilding ...");
        }
    }
}

/// What the watcher should do with what it has seen.
///
/// Kept apart from the loop so the decision can be tested without waiting for a
/// clock: `quiet_for` is how long nothing has changed since the last change.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    /// Keep polling.
    Wait,
    /// Quiet for long enough: build.
    Rebuild(String),
}

fn next(changed: Option<&str>, quiet_for: Option<Duration>, settled: Duration) -> Next {
    match (changed, quiet_for) {
        (Some(path), _) if settled.is_zero() => Next::Rebuild(path.to_string()),
        (Some(path), Some(quiet)) if quiet >= settled => Next::Rebuild(path.to_string()),
        _ => Next::Wait,
    }
}

/// Wait until something has changed, and then until it has stopped changing.
fn wait_for_change(
    root: &Path,
    build_dir: Option<&Path>,
    seen: &mut BTreeMap<PathBuf, SystemTime>,
    settled: Duration,
) -> Result<Option<String>> {
    let mut changed: Option<String> = None;
    let mut quiet_since: Option<Instant> = None;

    loop {
        std::thread::sleep(INTERVAL);
        let now = snapshot(root, build_dir)?;

        if let Some(path) = first_difference(seen, &now) {
            changed = Some(path);
            quiet_since = Some(Instant::now());
        }
        *seen = now;

        let quiet_for = quiet_since.map(|since| since.elapsed());
        match next(changed.as_deref(), quiet_for, settled) {
            Next::Rebuild(path) => return Ok(Some(path)),
            Next::Wait => {}
        }
    }
}

/// Where the project builds, resolved, so it can be skipped.
fn resolve_build_dir(root: &Path, config: &Config) -> Option<PathBuf> {
    let dir = config.build_dir();
    let dir = if dir.is_absolute() {
        dir.clone()
    } else {
        root.join(dir)
    };

    Some(dir.canonicalize().unwrap_or(dir))
}

/// The modification time of every file under `root`, except the build.
fn snapshot(root: &Path, build_dir: Option<&Path>) -> Result<BTreeMap<PathBuf, SystemTime>> {
    // Resolved here as well as in `run_settled`, because the two have to agree
    // wherever the walk is started from: a root reached through a symlink spells
    // every path differently from the build directory it resolves to.
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut files = BTreeMap::new();
    collect(&root, build_dir, &mut files)?;
    Ok(files)
}

/// Whether a walked path is the build directory, however each one is spelled.
///
/// A symlink is resolved because `build/` is sometimes one, to keep the
/// artifacts off the project's disk, and the walk then says `build/…` where the
/// build directory resolved to its target. Only a symlink is resolved: every
/// other path says what it is.
fn is_build_dir(path: &Path, build: &Path, symlink: bool) -> bool {
    path == build || (symlink && path.canonicalize().is_ok_and(|resolved| resolved == build))
}

fn collect(
    dir: &Path,
    build_dir: Option<&Path>,
    files: &mut BTreeMap<PathBuf, SystemTime>,
) -> Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        // A directory that vanished mid-walk is not worth failing over.
        Err(_) => return Ok(()),
    };

    for entry in entries {
        let entry = entry?;
        let path = entry.path();

        if IGNORED
            .iter()
            .any(|name| path.file_name().is_some_and(|file| file == *name))
        {
            continue;
        }

        if build_dir.is_some_and(|build| {
            is_build_dir(
                &path,
                build,
                entry.file_type().is_ok_and(|kind| kind.is_symlink()),
            )
        }) {
            continue;
        }

        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };

        if metadata.is_dir() {
            collect(&path, build_dir, files)?;
        } else if let Ok(modified) = metadata.modified() {
            files.insert(path, modified);
        }
    }

    Ok(())
}

/// The first file that appeared, vanished or was written since `before`.
fn first_difference(
    before: &BTreeMap<PathBuf, SystemTime>,
    after: &BTreeMap<PathBuf, SystemTime>,
) -> Option<String> {
    for (path, time) in after {
        match before.get(path) {
            Some(previous) if previous == time => {}
            _ => return Some(path.display().to_string()),
        }
    }

    for path in before.keys() {
        if !after.contains_key(path) {
            return Some(path.display().to_string());
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_a_new_file_and_a_touched_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.md"), "one").unwrap();

        let before = snapshot(root, None).unwrap();

        let other = snapshot(root, None).unwrap();
        assert!(first_difference(&before, &other).is_none());

        std::fs::write(root.join("b.md"), "two").unwrap();
        let added = snapshot(root, None).unwrap();
        assert!(first_difference(&before, &added).is_some());

        // A rewrite moves the modification time on.
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(root.join("a.md"), "one again, longer").unwrap();
        let touched = snapshot(root, None).unwrap();
        assert!(first_difference(&added, &touched).is_some());
    }

    #[test]
    fn ignores_the_build_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let build = root.join("build");
        std::fs::create_dir_all(&build).unwrap();
        std::fs::write(build.join("paper.pdf"), "not really a pdf").unwrap();
        std::fs::write(root.join("a.md"), "text").unwrap();

        let files = snapshot(root, Some(&build)).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files.contains_key(&root.join("a.md")));
    }

    #[test]
    fn ignores_the_build_directory_however_the_root_was_given() {
        // `xpaper pictures --watch` runs *in* the project directory, so the root
        // is `.`, while a build directory that exists resolves to an absolute
        // path. A project reached through a symlink spells the difference the
        // same way, and it can be written down: `link` is outside the project, so
        // the walk cannot see it.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("real");
        std::fs::create_dir_all(root.join("build")).unwrap();
        std::fs::write(root.join("build/paper.pdf"), "not really a pdf").unwrap();
        std::fs::write(root.join("a.md"), "text").unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&root, &link).unwrap();

        let build = root.join("build").canonicalize().unwrap();
        let files = snapshot(&link, Some(&build)).unwrap();

        assert_eq!(
            files.len(),
            1,
            "only a.md, but the walk found {:?}",
            files.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn ignores_a_build_directory_that_is_a_symlink() {
        // Keeping `build/` on another disk is a symlink, and the walk then says
        // `build/…` where the resolved build directory says `artifacts/…`.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("artifacts")).unwrap();
        std::fs::write(root.join("artifacts/paper.pdf"), "not really a pdf").unwrap();
        std::fs::write(root.join("a.md"), "text").unwrap();
        std::os::unix::fs::symlink(root.join("artifacts"), root.join("build")).unwrap();

        let build = root.join("build").canonicalize().unwrap();
        let files = snapshot(root, Some(&build)).unwrap();

        assert_eq!(
            files.len(),
            1,
            "only a.md, but the walk found {:?}",
            files.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn notices_a_removed_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("gone.md"), "x").unwrap();

        let before = snapshot(root, None).unwrap();
        std::fs::remove_file(root.join("gone.md")).unwrap();
        let after = snapshot(root, None).unwrap();

        assert!(first_difference(&before, &after).is_some());
    }

    #[test]
    fn a_burst_of_saves_is_one_build() {
        let settled = Duration::from_millis(1400);

        // Nothing changed: nothing to build, however long the quiet.
        assert_eq!(
            next(None, Some(Duration::from_secs(60)), settled),
            Next::Wait
        );

        // A change builds at once when no quiet was asked for, matching `xpaper watch`.
        assert_eq!(
            next(Some("a.md"), Some(Duration::ZERO), Duration::ZERO),
            Next::Rebuild("a.md".to_string())
        );

        // With a settle time, the same change waits, and a second save starts
        // the wait again -- which is the loop's doing, and the reason a
        // paragraph typed in four saves is four waits and one build.
        assert_eq!(
            next(Some("a.md"), Some(Duration::ZERO), settled),
            Next::Wait
        );
        assert_eq!(
            next(Some("a.md"), Some(Duration::from_millis(700)), settled),
            Next::Wait
        );
        assert_eq!(
            next(Some("a.md"), Some(settled), settled),
            Next::Rebuild("a.md".to_string())
        );
    }
}
