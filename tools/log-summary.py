#!/usr/bin/env python3
r"""Summarize the errors and the warnings in LaTeX build logs.

A LaTeX log is 5000 lines in which four lines matter, and they are not
distinguishable by eye: `! Undefined control sequence.` is an error that stopped
the run, `LaTeX Font Warning: Command \tiny invalid in math mode` is a warning
that did not, `Overfull \hbox (130.3pt too wide)` is not a warning in the
`Warning:` sense but is the one that runs off the page, and everything else is
font loading and package chatter. This reads a log and says:

* which errors there were (the `!` ones), with the file and line they came from
  and the source line itself, since the error message alone rarely names it;
* which warnings, **grouped by kind and counted**, so 31 `\tiny` warnings are one
  line and not 31 -- and so `\tiny` and `\large` stay apart, because which macro
  it was is the whole question;
* how far the overfull and underfull boxes stick out, worst first, because that
  is a measurement and the count is not;
* and, for a failed run, the inner LaTeX log when given `xpaper`'s own log, which
  only says `see <path>`.

Usage:

    python3 tools/log-summary.py build/paper.log
    python3 tools/log-summary.py build/*.log --all          # every occurrence
    python3 tools/log-summary.py build/paper.log --top 10
    python3 tools/log-summary.py --json build/paper.log     # for a script
    python3 tools/log-summary.py                            # build/*.log here

It exits 1 when the log holds an error, so it can gate a build, and 0 otherwise
(`--exit-zero` to always succeed, `--errors` to look at nothing else).
"""

from __future__ import annotations

import argparse
import glob
import json
import re
import sys
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path

# A line of the log that opens a file: `(./02-matrix-rep.tex` or
# `(/usr/share/texmf/.../amsmath.sty`. The last one seen is the file LaTeX was
# reading, which is how a warning's line number is given a file.
OPEN_FILE = re.compile(r"\(([A-Za-z0-9_./+-]+\.(?:tex|md|sty|cls|cfg|def|bbl|ltx))")

ERROR = re.compile(r"^!\s*(.*)$")
SOURCE_LINE = re.compile(r"^l\.(\d+)\s?(.*)$")
LATEX_WARNING = re.compile(r"^LaTeX( Font)? Warning:\s*(.*)$")
PACKAGE_WARNING = re.compile(r"^(?:Package|Class|Module|File)\s+(\S+)\s+Warning:\s*(.*)$")
CONTINUATION = re.compile(r"^\((\S+)\)\s*(.*)$")
BOX = re.compile(r"^(Overfull|Underfull) \\([hv])box \(([^)]*)\)(.*)$")
ENGINE_WARNING = re.compile(r"^(pdfTeX|LuaTeX|LuaHBTeX|xdvipdfmx)\s*[Ww]arning[: ]\s*(.*)$")
OTHER_WARNING = re.compile(r"^(?:Underfull|Overfull)\b|^There were (undefined|multiply-defined)\b")
ENGINE = re.compile(r"^This is (XeTeX|pdfTeX|LuaTeX|LuaHBTeX)")
START_FILE = re.compile(r"^\*\*([A-Za-z0-9_./+-]+\.(?:tex|md))")
OUTPUT = re.compile(r"^Output written on .*?\((\d+) pages?")
NO_OUTPUT = re.compile(r"^No pages of output")
FATAL = re.compile(r"^!\s*==>\s*Fatal error occurred")
INNER_LOG = re.compile(r"\(see\s+([^)]+?)\)")
# `xpaper`'s own log says only this much when a build fails, and the detail it has is
# worth reporting before the inner log is read.
WRAPPER_ERROR = re.compile(r"^error:\s*(.*)$")
FIRST_ERROR = re.compile(r"^\s+the first error was:\s*(.*)$")

# TeX breaks a long message at `max_print_line` and continues it on the next line
# with no marker at all, so one warning arrives as `...undefined o` plus
# `n input line 36.`, and reading it as two warnings invents kinds that differ
# only in where the wrap landed. A line is wrapped when it is as long as the log
# breaks at and the next line starts nothing.
STARTS_NEW = [ERROR, SOURCE_LINE, LATEX_WARNING, PACKAGE_WARNING, BOX, ENGINE_WARNING,
              ENGINE, START_FILE, OUTPUT, NO_OUTPUT, FATAL]
STARTS_NEW_ANY = re.compile(r"^(?:!|l\.\d|\(|\[|\s*$|LaTeX Font Info|Package \S+ Info)")

# What is a number in a warning is a detail in one place and noise in another: a
# page number and a line number are noise (they say where, not what), while the
# macro in `Command \tiny invalid` is the whole point, so it is left alone.
NOISE = [
    # The backtick form first: `mathtools' also contains a plain quote, and
    # matching that first swallows the sentence between them.
    (re.compile(r"`[^']*'"), "…"),
    (re.compile(r"'[A-Za-z0-9:._+-]*'"), "…"),
    (re.compile(r"\([^)]*pt[^)]*\)"), "(size)"),
    # `(file ./figs_ch05/some-figure.pdf)`: which file is a place, not a kind, and
    # leaving it in makes one warning into as many kinds as there are figures.
    (re.compile(r"\(file [^)]*\)"), "(file …)"),
    (re.compile(r"\b\d+(?:\.\d+)?\b"), "N"),
    (re.compile(r"\s+on (?:input )?line N\.?$"), ""),
    (re.compile(r"\s+on page N\.?$"), ""),
    (re.compile(r"\s+"), " "),
]


def kind_of(text: str) -> str:
    """The warning's identity, with the details that vary taken out."""
    for pattern, replacement in NOISE:
        text = pattern.sub(replacement, text)
    return text.strip()


@dataclass
class Finding:
    """One error or one kind of warning."""

    kind: str
    count: int = 0
    places: list[str] = field(default_factory=list)
    source: str = ""            # the source line of an error
    amounts: list[float] = field(default_factory=list)
    unit: str = ""              # what the amounts are: "pt" or "badness"

    def add(self, place: str, amount: float | None = None, source: str = ""):
        self.count += 1
        if place and place not in self.places:
            self.places.append(place)
        if amount is not None:
            self.amounts.append(amount)
        if source and not self.source:
            self.source = source

    @property
    def worst(self) -> float | None:
        return max(self.amounts) if self.amounts else None

    def places_sorted(self) -> list[str]:
        """By file, then by line -- the log's own order says nothing to a reader."""
        def key(place: str):
            file, _, line = place.rpartition(":")
            return (file, int(line)) if line.isdigit() else (place, 0)
        return sorted(self.places, key=key)


@dataclass
class Report:
    path: str
    engine: str = ""
    pages: str = ""
    complete: bool = False
    inner: list[str] = field(default_factory=list)
    errors: list[Finding] = field(default_factory=list)
    warnings: dict[str, Finding] = field(default_factory=dict)

    def warn(self, kind: str) -> Finding:
        return self.warnings.setdefault(kind, Finding(kind))


def read_lines(path: str) -> list[str]:
    try:
        return Path(path).read_text(errors="replace").splitlines()
    except OSError as error:
        print(f"cannot read {path}: {error}", file=sys.stderr)
        return []


def place_in(current: str, document: str, message: str) -> str:
    """Where a warning was: its own line number if it has one, else the file.

    A line number in the message is the only trustworthy place, and it numbers a
    line of the *document* -- LaTeX says `on input line 713` while it happens to
    have `pdftex.def` open, and naming that file sends a reader to the wrong
    place. Failing a line number, the file LaTeX was reading is right for a
    document and misleading for a system or generated one, so only a document is
    named.
    """
    line = re.search(r"on input line (\d+)", message) or re.search(r"at line (\d+)", message)
    if line:
        where = document or current
        return f"{where}:{line.group(1)}" if where else f"line {line.group(1)}"
    return document if document else ""


def starts_new(line: str) -> bool:
    """Whether a line begins a new entry rather than continuing the last one."""
    if STARTS_NEW_ANY.match(line):
        return True
    return any(pattern.match(line) for pattern in STARTS_NEW)


def wrap_width(lines: list[str]) -> int:
    """The column the log breaks its long lines at (`max_print_line`)."""
    lengths = Counter(len(line) for line in lines if len(line) >= 70)
    if not lengths:
        return 79
    width, times = lengths.most_common(1)[0]
    return width if times >= 3 else 79


def unwrap(lines: list[str]) -> list[str]:
    """Put back together the messages TeX broke mid-word.

    The length that says "this was wrapped" is the length of the line just
    appended, not of what has accumulated: after a first join the accumulated
    line stays long, and testing that swallows every line that follows -- which
    turned one wrapped `pdfTeX warning` into a warning running on through page
    markers and figure inclusions.
    """
    width = wrap_width(lines)
    out: list[str] = []
    index = 0
    while index < len(lines):
        line = lines[index]
        while (len(lines[index]) >= width - 1 and index + 1 < len(lines)
               and not starts_new(lines[index + 1])):
            index += 1
            line += lines[index]
        out.append(line)
        index += 1
    return out


def join_continuations(lines: list[str], index: int, package: str) -> tuple[str, int]:
    """A package warning is often four lines, prefixed `(package name)`.

    Taking the first line alone reports `Using \\overbracket and \\underbracket
    from` -- a warning truncated mid-sentence, which reads like a different
    warning. The continuation lines carry the text after `(name)`.
    """
    parts = []
    cursor = index + 1
    while cursor < len(lines):
        continuation = CONTINUATION.match(lines[cursor])
        if not continuation or continuation.group(1) != package:
            break
        parts.append(continuation.group(2).strip())
        cursor += 1
    return " ".join(p for p in parts if p), cursor - index - 1


def parse(path: str) -> Report:
    """Everything the report needs, in one pass over the log."""
    report = Report(path)
    lines = unwrap(read_lines(path))
    current = ""
    document = ""
    index = 0
    while index < len(lines):
        line = lines[index]
        index += 1
        opened = OPEN_FILE.search(line)
        if opened:
            current = opened.group(1)
            if current.startswith("./"):
                current = current[2:]
            # A document is a relative `.tex`; `/usr/share/.../hyperref.sty` is
            # not one, and neither is a generated `paper.bbl`.
            if current.endswith((".tex", ".md")) and not current.startswith("/"):
                document = current
        started = START_FILE.match(line)
        if started:
            current = document = started.group(1)

        engine = ENGINE.match(line)
        if engine:
            report.engine = engine.group(1)
        written = OUTPUT.search(line)
        if written:
            report.pages = written.group(1)
            report.complete = True
        if NO_OUTPUT.match(line):
            report.pages = "none"
        if "PDF statistics" in line or FATAL.match(line):
            report.complete = True
        report.inner += INNER_LOG.findall(line)

        wrapper = WRAPPER_ERROR.match(line)
        if wrapper:
            finding = Finding(kind_of(wrapper.group(1).strip()))
            finding.add("")
            report.errors.append(finding)
            continue
        first = FIRST_ERROR.match(line)
        if first and report.errors:
            report.errors[-1].source = first.group(1).strip()
            continue

        if FATAL.match(line):
            finding = Finding(kind_of(line.lstrip("! ").strip()))
            finding.add(current)
            report.errors.append(finding)
            continue

        error = ERROR.match(line)
        if error:
            finding = Finding(kind_of(error.group(1).strip()))
            # The offending source line follows the error as `l.57 <text>`, and
            # without it the message names no place a reader can go to.
            for following in lines[index:index + 8]:
                source_line = SOURCE_LINE.match(following)
                if source_line:
                    finding.add(f"{current}:{source_line.group(1)}", source=source_line.group(2).strip())
                    break
            if not finding.places:
                finding.add(current)
            report.errors.append(finding)
            continue

        box = BOX.match(line)
        if box:
            fill, axis, detail, rest = box.groups()
            underfull = fill == "Underfull"
            finding = report.warn(f"{fill} \\{axis}box ({'badness' if underfull else 'too wide'})")
            finding.unit = "badness" if underfull else "pt"
            measure = re.search(r"badness (\d+)|([\d.]+)pt", detail)
            amount = None
            if measure:
                amount = float(measure.group(1) or measure.group(2))
            where = re.search(r"at lines? (\d+)", rest)
            finding.add(place_in(current, document, "")
                        + (f":{where.group(1)}" if where and (document or current) else ""),
                        amount=amount)
            continue

        warning = LATEX_WARNING.match(line)
        if warning:
            report.warn(kind_of(warning.group(2).strip())).add(place_in(current, document, warning.group(2)))
            continue
        warning = PACKAGE_WARNING.match(line)
        if warning:
            package, message = warning.groups()
            more, consumed = join_continuations(lines, index - 1, package)
            index += consumed
            full = (message + " " + more).strip()
            report.warn(kind_of(f"{package}: {full}")).add(place_in(current, document, full))
            continue
        warning = ENGINE_WARNING.match(line)
        if warning:
            report.warn(kind_of(warning.group(2).strip())).add(place_in(current, document, warning.group(2)))
            continue
        if OTHER_WARNING.match(line):
            report.warn(kind_of(line.strip())).add(place_in(current, document, line))
    return report


def render(report: Report, top: int, everything: bool, warnings_only: bool, no_errors: bool) -> str:
    out: list[str] = []
    head = [f"{report.path}"]
    if report.engine:
        head.append(f"engine {report.engine}")
    if report.pages:
        head.append(f"output {report.pages} pages")
    errors = len(report.errors)
    warnings = sum(f.count for f in report.warnings.values())
    head += [f"errors {errors}", f"warnings {warnings}"]
    out.append("   ".join(head))
    for inner in report.inner:
        there = "" if Path(inner).is_file() else " (not there)"
        out.append(f"   names a further log: {inner}{there}")
    if not report.complete:
        # A preview log is rewritten as the document is edited and saved, so it
        # can be read mid-write, and a log with no end of run has less in it than
        # the whole run had.
        out.append("   note: this log has no end of run in it (still being written?)")

    if not warnings_only:
        for finding in report.errors:
            out.append("")
            out.append(f"  ERROR  {finding.kind}")
            for place in finding.places:
                out.append(f"         at {place}")
            if finding.source:
                out.append(f"           {finding.source[:110]}")

    if report.warnings and not no_errors:
        out.append("")
        out.append(f"  WARNINGS BY KIND ({warnings})")
        for finding in sorted(report.warnings.values(), key=lambda f: -f.count):
            worst = ""
            if finding.worst is not None:
                worst = (f"  worst {finding.worst:g} badness" if finding.unit == "badness"
                         else f"  worst {finding.worst:g}pt")
            out.append(f"    {finding.count:5d}  {finding.kind}{worst}")
            places = finding.places_sorted()
            shown = places if everything else places[:top]
            if shown:
                out.append(f"           {', '.join(shown)}" + ("" if everything or len(shown) == len(places)
                                                             else f"  (+{len(places) - len(shown)} more)"))
    return "\n".join(out)


def as_json(report: Report) -> dict:
    return {
        "path": report.path,
        "engine": report.engine,
        "pages": report.pages,
        "inner": report.inner,
        "errors": [{"error": f.kind, "places": f.places, "source": f.source} for f in report.errors],
        "warnings": [
            {"kind": f.kind, "count": f.count, "places": f.places,
             **({"worst_pt": f.worst} if f.worst is not None else {})}
            for f in sorted(report.warnings.values(), key=lambda f: -f.count)
        ],
    }


def find_logs() -> list[str]:
    found: list[str] = []
    for pattern in ("build/*.log", "*.log"):
        found += sorted(glob.glob(pattern))
    return found


def link_inner_logs(paths: list[str]) -> list[str]:
    """Follow the `see <log>` in a wrapper log, once, so both are reported."""
    out = list(paths)
    for path in list(paths):
        for line in read_lines(path):
            for candidate in INNER_LOG.findall(line):
                if candidate not in out and Path(candidate).is_file():
                    out.append(candidate)
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("logs", nargs="*", help="logs to read (default: build/*.log, *.log)")
    parser.add_argument("--top", type=int, default=3, help="places shown per warning kind")
    parser.add_argument("--all", action="store_true", help="show every place, not the first --top")
    parser.add_argument("--errors", action="store_true", help="only the errors")
    parser.add_argument("--warnings", action="store_true", help="only the warnings")
    parser.add_argument("--no-follow", action="store_true", help="do not read a named inner log")
    parser.add_argument("--exit-zero", action="store_true", help="succeed even with errors")
    parser.add_argument("--json", action="store_true", help="machine-readable output")
    options = parser.parse_args()

    paths = options.logs or find_logs()
    if not paths:
        print("no logs given and none found in build/*.log or *.log", file=sys.stderr)
        return 2
    if not options.no_follow:
        paths = link_inner_logs(paths)

    reports = [parse(path) for path in paths]
    if options.json:
        print(json.dumps([as_json(r) for r in reports], indent=2))
    else:
        for index, report in enumerate(reports):
            if index:
                print()
            print(render(report, options.top, options.all, options.warnings, options.errors))
    return 1 if any(r.errors for r in reports) and not options.exit_zero else 0


if __name__ == "__main__":
    sys.exit(main())
