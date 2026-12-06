#!/usr/bin/env bash
# check-no-book-leaks.bash - fail if any book-related terms leak into xpaper.
#
# Usage:
#   check-no-book-leaks.bash [ROOT]
#
# Scans all non-binary source, asset, test, doc, and script files under ROOT
# (default: repository root) and, when a .git repository is present, scans all
# commit messages and diffs (`git log --all -p`, excluding this script).
#
# Exits 0 when clean, 1 if any forbidden term is found, 2 on usage/setup error.
set -euo pipefail
export LC_ALL=C

self=$(readlink -f -- "${BASH_SOURCE[0]}")
prog=${0##*/}

if [ "$#" -gt 1 ]; then
    printf 'usage: %s [ROOT]\n' "$prog" >&2
    exit 2
fi

if [ "$#" -eq 1 ]; then
    root="$1"
else
    root=$(cd "$(dirname "$self")/.." && pwd)
fi

[ -d "$root" ] || { printf '%s: not a directory: %s\n' "$prog" "$root" >&2; exit 2; }

exec python3 - "$root" "$self" <<'PY'
import os
import re
import subprocess
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve()
self_path = Path(sys.argv[2]).resolve()

SKIP_DIRS = {
    ".git",
    "node_modules",
    "target",
    "build",
    "dist",
    "__pycache__",
}

SKIP_FILES = {
    "Cargo.lock",
    "package-lock.json",
    "check-no-book-leaks.bash",
}

SKIP_VENDORED_EXTS = {".cls", ".sty", ".bst"}

def is_skipped_path(path: Path) -> bool:
    if path.resolve() == self_path:
        return True
    name = path.name
    if name in SKIP_FILES:
        return True
    rel = path.relative_to(root).as_posix()
    if rel.startswith("assets/publishers/") and (
        path.suffix.lower() in SKIP_VENDORED_EXTS or name == "journalnames.tex"
    ):
        return True
    return False

DIRECT_LEAK_RE = re.compile(
    r"(?:"
    r"xbook"
    r"|01-books?"
    r"|02-book"
    r"|springer-book"
    r"|springer\.pdf"
    r"|svmono"
    r"|porous media and structures"
    r"|part[1-9]"
    r"|frontmatter/(?:dedication|foreword|preface|introduction)"
    r"|textext-rerender"
    r"|make-tex-overlay"
    r"|/home/dorival"
    r"|rust_modules"
    r"|pedroso:26:"
    r")",
    re.IGNORECASE,
)

WORD_LEAK_RE = re.compile(r"\b(?:chapters?|books?)\b", re.IGNORECASE)
ALLOWED_WORD_RE = re.compile(
    r"(?:booktabs|@book\{|@inbook\{|@incollection\{|booktitle|book-title|subbook|check-no-book-leaks\.bash)",
    re.IGNORECASE,
)

def line_violations(line: str) -> list[str]:
    hits = [m.group(0) for m in DIRECT_LEAK_RE.finditer(line)]
    cleaned = ALLOWED_WORD_RE.sub("", line)
    hits.extend(m.group(0) for m in WORD_LEAK_RE.finditer(cleaned))
    return hits

def is_binary(data: bytes) -> bool:
    return b"\x00" in data[:8192]

failures: list[str] = []

for dirpath, dirnames, filenames in os.walk(root):
    dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS)
    for filename in sorted(filenames):
        path = Path(dirpath) / filename
        if is_skipped_path(path):
            continue
        try:
            raw = path.read_bytes()
        except OSError as exc:
            failures.append(f"{path.relative_to(root)}: unreadable ({exc})")
            continue
        if is_binary(raw):
            continue
        text = raw.decode("utf-8", errors="replace")
        for lineno, line in enumerate(text.splitlines(), 1):
            hits = line_violations(line)
            if hits:
                rel = path.relative_to(root).as_posix()
                failures.append(f"{rel}:{lineno}: {', '.join(hits)}: {line.strip()[:120]}")

if (root / ".git").exists():
    try:
        log_msg = subprocess.check_output(
            ["git", "-C", str(root), "log", "--all", "--format=%H %B"],
            text=True,
            errors="replace",
        )
        log_diff = subprocess.check_output(
            [
                "git",
                "-C",
                str(root),
                "log",
                "--all",
                "-p",
                "--",
                ".",
                ":(exclude)zscripts/check-no-book-leaks.bash",
                ":(exclude)Cargo.lock",
                ":(exclude,glob)**/package-lock.json",
                ":(exclude,glob)assets/publishers/**/*.cls",
                ":(exclude,glob)assets/publishers/**/*.sty",
                ":(exclude,glob)assets/publishers/**/*.bst",
                ":(exclude,glob)assets/publishers/**/journalnames.tex",
            ],
            text=True,
            errors="replace",
        )
    except subprocess.CalledProcessError as exc:
        failures.append(f"git log failed: {exc}")
    else:
        for source_name, content in (("git-commit", log_msg), ("git-history", log_diff)):
            for lineno, line in enumerate(content.splitlines(), 1):
                hits = line_violations(line)
                if hits:
                    failures.append(f"{source_name}:{lineno}: {', '.join(hits)}: {line.strip()[:120]}")

if failures:
    for item in failures[:100]:
        print(item, file=sys.stderr)
    if len(failures) > 100:
        print(f"... and {len(failures) - 100} more leak(s)", file=sys.stderr)
    print(f"check-no-book-leaks.bash: {len(failures)} leak(s) detected", file=sys.stderr)
    sys.exit(1)

print(f"check-no-book-leaks.bash: clean ({root})")
PY
