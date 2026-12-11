//! Command-line tests: what commands and flags `xpaper` accepts and refuses.

use std::path::Path;
use std::process::Command;

fn xpaper() -> Command {
    Command::new(env!("CARGO_BIN_EXE_xpaper"))
}

fn install_stub_latexmk(bin_dir: &Path, args_log: Option<&Path>) {
    std::fs::create_dir_all(bin_dir).unwrap();
    let log_line = match args_log {
        Some(path) => format!("printf '%s\\n' \"$*\" >> '{}'\n", path.display()),
        None => String::new(),
    };
    let script = format!(
        "#!/bin/sh\n\
         {log_line}\
         target=\"\"\n\
         for arg in \"$@\"; do target=\"$arg\"; done\n\
         stem=$(basename \"$target\" .tex)\n\
         printf '%%PDF-1.4\\n%%%%EOF\\n' > \"$stem.pdf\"\n\
         : > \"$stem.log\"\n"
    );
    let path = bin_dir.join("latexmk");
    std::fs::write(&path, script).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        let mut mode = std::fs::metadata(&path).unwrap().permissions();
        mode.set_mode(0o755);
        std::fs::set_permissions(&path, mode).unwrap();
    }
}

fn prepended_path(bin_dir: &Path) -> std::ffi::OsString {
    std::env::join_paths(
        std::iter::once(bin_dir.to_path_buf()).chain(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        )),
    )
    .unwrap()
}

#[test]
fn fast_is_a_preview_option_and_build_does_not_know_it() {
    let output = xpaper().args(["build", "--fast"]).output().unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--fast"), "unexpected error: {stderr}");
}

#[test]
fn watching_the_whole_document_is_refused_the_fast_bargain() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("xpaper.toml"),
        "[project]\ntitle = [\"T\"]\n[[authors]]\nname = \"Ada Lovelace\"\n[paper]\njournal = \"elsevier\"\n",
    )
    .unwrap();

    let output = xpaper()
        .current_dir(dir.path())
        .args(["watch", "--fast"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--section"), "unexpected error: {stderr}");
}

#[test]
fn one_command_draws_the_pictures_and_flags_narrow_it() {
    let help = xpaper().args(["pictures", "--help"]).output().unwrap();
    let text = String::from_utf8_lossy(&help.stdout);

    assert!(help.status.success(), "pictures is a command");
    assert!(text.contains("--equations"));
    assert!(text.contains("--figures"));
    assert!(text.contains("--watch"));

    for gone in ["equations", "figures"] {
        let output = xpaper().args([gone]).output().unwrap();
        assert!(!output.status.success(), "`xpaper {gone}` must be refused");
    }
}

#[test]
fn init_and_tex_only_build_smoke_test_all_four_journals() {
    let tmp = tempfile::tempdir().unwrap();
    for journal in xpaper::publishers::names() {
        let project = tmp.path().join(journal);
        let init_out = xpaper()
            .args(["init", "--journal", journal])
            .arg(&project)
            .env("XDG_CONFIG_HOME", tmp.path().join("empty-xdg"))
            .output()
            .unwrap();
        assert!(
            init_out.status.success(),
            "init failed for {journal}: {}",
            String::from_utf8_lossy(&init_out.stderr)
        );
        assert!(project.join("xpaper.toml").is_file());
        assert!(project.join("01-introduction.md").is_file());

        let build_out = xpaper()
            .current_dir(&project)
            .args(["build", "--tex-only"])
            .output()
            .unwrap();
        assert!(
            build_out.status.success(),
            "tex-only build failed for {journal}: {}",
            String::from_utf8_lossy(&build_out.stderr)
        );
        assert!(project.join("build/paper.tex").is_file());
        assert!(project.join("build/references.bib").is_file());
    }
}

#[test]
fn bib_extract_writes_cited_entries_and_warns_about_missing_keys() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("paper");
    std::fs::create_dir_all(&root).unwrap();

    std::fs::write(
        root.join("xpaper.toml"),
        "[project]\ntitle = [\"Bib Test\"]\n[[authors]]\nname = \"Ada Lovelace\"\n[paper]\njournal = \"elsevier\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("01-intro.md"),
        "# Intro\nSee [@alpha2024; @missing99].\n",
    )
    .unwrap();
    let shared = tmp.path().join("library.bib");
    std::fs::write(
        &shared,
        "@article{alpha2024,\n  author = {Alpha, A.},\n  title = {A Paper},\n  year = {2024},\n}\n\
         @article{unused2023,\n  author = {Unused, U.},\n  title = {Skip},\n  year = {2023},\n}\n",
    )
    .unwrap();

    let output = xpaper()
        .current_dir(&root)
        .arg("bib-extract")
        .arg("--shared")
        .arg(&shared)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bib = std::fs::read_to_string(root.join("references.bib")).unwrap();
    assert!(bib.contains("alpha2024"), "{bib}");
    assert!(!bib.contains("unused2023"), "{bib}");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("missing99"),
        "expected missing warning: {stderr}"
    );
}

#[test]
fn a_section_preview_lands_beside_xpaper_toml_and_not_overwriting_paper_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let args_log = root.join("latexmk.args");
    install_stub_latexmk(&root.join("bin"), Some(&args_log));

    std::fs::write(
        root.join("xpaper.toml"),
        "[project]\ntitle = [\"A Paper\"]\n\
         [[authors]]\nname = \"Ada Lovelace\"\n\
         [paper]\njournal = \"elsevier\"\n",
    )
    .unwrap();
    std::fs::write(root.join("01-intro.md"), "# Intro {#sec:intro}\n\nText.\n").unwrap();
    std::fs::write(
        root.join("02-method.md"),
        "# Method {#sec:method}\n\nMore.\n",
    )
    .unwrap();

    let path = prepended_path(&root.join("bin"));
    let output = xpaper()
        .current_dir(root)
        .env("PATH", &path)
        .args(["section", "1"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "section preview failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(root.join("section.pdf").is_file());
    assert!(root.join("build/section.pdf").is_file());
    assert_eq!(
        std::fs::read(root.join("section.pdf")).unwrap(),
        std::fs::read(root.join("build/section.pdf")).unwrap()
    );
    assert!(!root.join("paper.pdf").exists());

    // Now run full `build` and verify `paper.pdf` lands and `-bibtex` ran.
    let build_out = xpaper()
        .current_dir(root)
        .env("PATH", &path)
        .arg("build")
        .output()
        .unwrap();
    assert!(
        build_out.status.success(),
        "paper build failed: {}",
        String::from_utf8_lossy(&build_out.stderr)
    );
    assert!(root.join("paper.pdf").is_file());

    let logged = std::fs::read_to_string(&args_log).unwrap();
    assert!(logged.contains("-bibtex"), "{logged}");
}

#[test]
fn local_references_bib_is_ignored_unless_local_bib_flag_is_passed() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("paper");
    let xdg_data = tmp.path().join("xdg-data");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(xdg_data.join("xpaper")).unwrap();

    std::fs::write(
        root.join("xpaper.toml"),
        "[project]\ntitle = [\"Bib Flag\"]\n[[authors]]\nname = \"Ada Lovelace\"\n[paper]\njournal = \"elsevier\"\n",
    )
    .unwrap();
    std::fs::write(root.join("01-intro.md"), "# Intro\nSee [@key2026].\n").unwrap();
    std::fs::write(
        root.join("references.bib"),
        "@article{key2026,\n  title = {From Local File},\n}\n",
    )
    .unwrap();
    std::fs::write(
        xdg_data.join("xpaper/references.bib"),
        "@article{key2026,\n  title = {From Shared Library},\n}\n",
    )
    .unwrap();

    // Without `--local-bib`, `<root>/references.bib` is ignored and shared is staged.
    let default_out = xpaper()
        .current_dir(&root)
        .env("XDG_DATA_HOME", &xdg_data)
        .args(["build", "--tex-only"])
        .output()
        .unwrap();
    assert!(
        default_out.status.success(),
        "{}",
        String::from_utf8_lossy(&default_out.stderr)
    );
    let staged_default = std::fs::read_to_string(root.join("build/references.bib")).unwrap();
    assert!(
        staged_default.contains("From Shared Library"),
        "{staged_default}"
    );
    assert!(
        !staged_default.contains("From Local File"),
        "{staged_default}"
    );

    // With `--local-bib`, `<root>/references.bib` is staged.
    let local_out = xpaper()
        .current_dir(&root)
        .env("XDG_DATA_HOME", &xdg_data)
        .args(["build", "--tex-only", "--local-bib"])
        .output()
        .unwrap();
    assert!(
        local_out.status.success(),
        "{}",
        String::from_utf8_lossy(&local_out.stderr)
    );
    let staged_local = std::fs::read_to_string(root.join("build/references.bib")).unwrap();
    assert!(staged_local.contains("From Local File"), "{staged_local}");
    assert!(
        !staged_local.contains("From Shared Library"),
        "{staged_local}"
    );

    // Passing `--local-bib` when `<root>/references.bib` is missing fails cleanly.
    std::fs::remove_file(root.join("references.bib")).unwrap();
    let missing_out = xpaper()
        .current_dir(&root)
        .env("XDG_DATA_HOME", &xdg_data)
        .args(["build", "--tex-only", "--local-bib"])
        .output()
        .unwrap();
    assert!(!missing_out.status.success());
    let stderr = String::from_utf8_lossy(&missing_out.stderr);
    assert!(stderr.contains("--local-bib"), "{stderr}");
}
