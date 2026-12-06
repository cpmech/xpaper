#!/usr/bin/env python3
"""Tests for tools/log-summary.py, on logs small enough to read in the test.

Each case exercises a real LaTeX log pattern: `invalid in math mode` warnings
counted apart by macro, a warning whose line number belongs to the document
while `pdftex.def` happens to be open, TeX's mid-word wrapping of a long
warning, and `xpaper`'s own log naming the LaTeX log that has the detail.
"""

import importlib.util
import io
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

TOOL = Path(__file__).resolve().parents[1] / "log-summary.py"
spec = importlib.util.spec_from_file_location("log_summary", TOOL)
log_summary = importlib.util.module_from_spec(spec)
# Register it before executing: `@dataclass` looks its class up in `sys.modules`
# by `__module__`, and a module loaded by hand is not there yet.
sys.modules["log_summary"] = log_summary
spec.loader.exec_module(log_summary)


def write(text: str) -> str:
    handle = tempfile.NamedTemporaryFile("w", suffix=".log", delete=False)
    handle.write(text)
    handle.close()
    return handle.name


ERROR_LOG = """This is pdfTeX, Version 3.141592653-2.6-1.40.26 (TeX Live 2026)
(./section.tex
LaTeX2e <2025-11-01>
! Undefined control sequence.
l.57 ...notations are ${\\mathrm{\\large A}_{e=1}^{nele}(\\cdots)}$
?
Output written on section.pdf (12 pages, 123456 bytes).
"""

WARNING_LOG = """This is pdfTeX, Version 3.141592653-2.6-1.40.26
(./02-matrix-rep.tex
LaTeX Font Warning: Command \\tiny invalid in math mode on input line 1004.
LaTeX Font Warning: Command \\tiny invalid in math mode on input line 1019.
LaTeX Font Warning: Command \\tiny invalid in math mode on input line 1034.
LaTeX Font Warning: Command \\large invalid in math mode on input line 57.
Overfull \\hbox (12.5pt too wide) in paragraph at lines 100--110
Overfull \\hbox (130.3pt too wide) detected at line 435
Output written on paper.pdf (24 pages, 4990138 bytes).
"""

# LaTeX says `on input line 713` while it has a system file open; the line numbers
# the document, and naming pdftex.def sends a reader to the wrong place.
# Long enough to be broken mid-message at TeX's print width, as a real one is:
# the line number ends up in the second half.
WRAPPED = ("LaTeX Warning: Reference `eq:sec02-matrix-tensor4-groups' on page 1 "
           "undefined on input line 36.")

SYSTEM_FILE_LOG = """This is pdfTeX, Version 3.141592653
**section.tex
(/usr/share/texmf-dist/tex/latex/pdftex-def/pdftex.def:713
LaTeX Warning: Reference `eq:x' on page i undefined on input line 713.
))
"""


class Reading(unittest.TestCase):
    def report(self, text: str):
        return log_summary.parse(write(text))

    def test_an_error_names_its_file_line_and_source(self):
        report = self.report(ERROR_LOG)
        self.assertEqual(len(report.errors), 1)
        self.assertEqual(report.errors[0].kind, "Undefined control sequence.")
        self.assertEqual(report.errors[0].places, ["section.tex:57"])
        self.assertIn("notations are", report.errors[0].source)

    def test_engine_and_output_are_read(self):
        self.assertEqual(self.report(ERROR_LOG).engine, "pdfTeX")
        self.assertEqual(self.report(ERROR_LOG).pages, "12")
        self.assertEqual(self.report(WARNING_LOG).pages, "24")

    def test_warnings_are_counted_apart_by_macro(self):
        warnings = self.report(WARNING_LOG).warnings
        self.assertEqual(warnings["Command \\tiny invalid in math mode"].count, 3)
        self.assertEqual(warnings["Command \\large invalid in math mode"].count, 1)

    def test_a_line_number_belongs_to_the_document(self):
        warnings = self.report(SYSTEM_FILE_LOG).warnings
        place = next(iter(warnings.values())).places
        self.assertEqual(place, ["section.tex:713"])

    def test_overfull_boxes_report_the_worst(self):
        finding = self.report(WARNING_LOG).warnings["Overfull \\hbox (too wide)"]
        self.assertEqual(finding.count, 2)
        self.assertEqual(finding.worst, 130.3)
        self.assertEqual(finding.unit, "pt")
        self.assertEqual(finding.places_sorted(), ["02-matrix-rep.tex:100",
                                                   "02-matrix-rep.tex:435"])

    def test_an_underfull_box_reports_badness(self):
        finding = self.report("Underfull \\hbox (badness 10000) in paragraph at lines 5--9\n").warnings
        self.assertEqual(next(iter(finding.values())).worst, 10000)

    def test_a_wrapped_warning_is_put_back_together(self):
        width = 78
        self.assertGreater(len(WRAPPED), width)          # it has to really wrap
        joined = log_summary.unwrap(["z" * width] * 3 + [WRAPPED[:width], WRAPPED[width:]])
        self.assertEqual(joined[-1], WRAPPED)

    def test_a_wrapped_warning_is_one_kind_not_two(self):
        width = 78
        report = self.report("(./section.tex\n" + "z" * width + "\n" * 2
                             + WRAPPED[:width] + "\n" + WRAPPED[width:] + "\n")
        self.assertEqual(len(report.warnings), 1)
        finding = next(iter(report.warnings.values()))
        self.assertEqual(finding.count, 1)
        # The line number is only in the second half of the wrap: if the halves
        # were not joined, this place would not exist.
        self.assertEqual(finding.places, ["section.tex:36"])

    def test_a_file_path_is_not_part_of_a_warnings_kind(self):
        first = "pdfTeX warning: pdflatex (file ./figs/a.pdf): PDF inclusion: no page group"
        second = "pdfTeX warning: pdflatex (file ./figs/b.pdf): PDF inclusion: no page group"
        report = self.report(f"(./section.tex\n{first}\n{second}\n")
        self.assertEqual(len(report.warnings), 1)
        self.assertEqual(next(iter(report.warnings.values())).count, 2)

    def test_unwrap_stops_where_the_wrapped_message_ends(self):
        # The bug this pins: once a first join happens the accumulated line is
        # long for ever, so testing *it* eats every line that follows.
        width = 78
        joined = log_summary.unwrap(["z" * width] * 3
                                    + [WRAPPED[:width], WRAPPED[width:]]
                                    + ["a short line", "another short line"])
        self.assertEqual(joined[-2:], ["a short line", "another short line"])

    def test_a_wrapper_log_names_the_inner_one(self):
        inner = write("! LaTeX Error: There's no line here to end.\nl.23 \\\\tiny\n")
        wrapper = write(f"xpaper: building\nerror: latexmk failed (see {inner})\n"
                        f"  the first error was: ./paper.lof:23: LaTeX Error: nope\n")
        report = log_summary.parse(wrapper)
        self.assertEqual(len(report.errors), 1)
        self.assertIn("latexmk failed", report.errors[0].kind)
        self.assertIn("paper.lof:23", report.errors[0].source)
        self.assertIn(inner, log_summary.link_inner_logs([wrapper]))


class Printing(unittest.TestCase):
    def run_main(self, *argv) -> tuple[int, str]:
        out = io.StringIO()
        saved = sys.argv
        sys.argv = ["log-summary.py", *argv]
        try:
            with redirect_stdout(out):
                return log_summary.main(), out.getvalue()
        finally:
            sys.argv = saved

    def test_exit_code_is_one_with_an_error_and_zero_without(self):
        broken, clean = write(ERROR_LOG), write(WARNING_LOG)
        self.assertEqual(self.run_main(broken)[0], 1)
        self.assertEqual(self.run_main(clean)[0], 0)
        self.assertEqual(self.run_main(broken, "--exit-zero")[0], 0)

    def test_the_summary_shows_the_worst_box_and_the_places(self):
        _, text = self.run_main(write(WARNING_LOG))
        self.assertIn("worst 130.3pt", text)
        self.assertIn("Command \\tiny invalid in math mode", text)
        self.assertIn("3", text)

    def test_errors_only_hides_the_warnings(self):
        _, text = self.run_main(write(WARNING_LOG), "--errors")
        self.assertNotIn("WARNINGS BY KIND", text)

    def test_json_is_machine_readable(self):
        import json
        _, text = self.run_main(write(ERROR_LOG), "--json")
        payload = json.loads(text)
        self.assertEqual(payload[0]["errors"][0]["error"], "Undefined control sequence.")


if __name__ == "__main__":
    unittest.main(verbosity=2)
