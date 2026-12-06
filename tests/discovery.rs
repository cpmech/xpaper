//! Paper section and appendix discovery tests.

use std::path::Path;

use xpaper::config::Config;
use xpaper::discover;

fn write(path: &Path, contents: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

fn fixture(contents: &str) -> (tempfile::TempDir, Config) {
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("xpaper.toml");
    write(&config_path, contents);
    let config = Config::load(&config_path).unwrap();
    (dir, config)
}

#[test]
fn discovers_a_papers_numbered_sections_in_order() {
    let (dir, config) = fixture(
        r#"
[project]
title = ["A Paper"]

[[authors]]
name = "Ada Lovelace"

[paper]
journal = "elsevier"
appendix-from = 9
"#,
    );
    let root = dir.path();

    write(&root.join("01-intro.md"), "# Intro\n");
    write(&root.join("02-body.md"), "# Body\n");
    write(&root.join("09-appendix.md"), "# Appendix\n");
    write(&root.join("10-ten.md"), "# Ten\n");
    // Unnumbered files at the root are ignored.
    write(&root.join("README.md"), "# Read me\n");
    write(&root.join("z-temp.md"), "# Notes\n");
    write(&root.join("notes.txt"), "not markdown\n");

    let paper = discover::discover(root, &config).unwrap();

    assert_eq!(paper.sections.len(), 2);
    assert_eq!(paper.sections[0].tex_name, "01-intro.tex");
    assert_eq!(paper.sections[1].tex_name, "02-body.tex");
    assert_eq!(paper.appendices.len(), 2);
    assert_eq!(paper.appendices[0].tex_name, "09-appendix.tex");
    assert_eq!(paper.appendices[1].tex_name, "10-ten.tex");
}

#[test]
fn a_paper_without_appendix_from_puts_everything_in_sections() {
    let (dir, config) = fixture(
        r#"
[project]
title = ["A Paper"]

[paper]
journal = "wiley"
"#,
    );
    let root = dir.path();

    write(&root.join("10-conclusion.md"), "# Conclusion\n");
    write(&root.join("02-method.md"), "# Method\n");
    write(&root.join("01-intro.md"), "# Intro\n");

    let paper = discover::discover(root, &config).unwrap();
    assert_eq!(paper.sections.len(), 3);
    assert_eq!(paper.sections[0].number, 1);
    assert_eq!(paper.sections[1].number, 2);
    assert_eq!(paper.sections[2].number, 10);
    assert!(paper.appendices.is_empty());
}

#[test]
fn a_paper_with_no_numbered_sections_is_an_error() {
    let (dir, config) = fixture(
        r#"
[project]
title = ["A Paper"]

[paper]
journal = "elsevier"
"#,
    );
    let root = dir.path();
    write(&root.join("README.md"), "# Read me\n");

    let error = discover::discover(root, &config).unwrap_err();
    assert!(
        format!("{error}").contains("numbered sections"),
        "unexpected error: {error}"
    );
}
