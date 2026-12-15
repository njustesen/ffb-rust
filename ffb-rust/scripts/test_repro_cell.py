"""Tests for repro_cell.revision_lines: run.cmd carries the oracle point.

    python -I scripts/test_repro_cell.py
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import repro_cell  # noqa: E402


class RevisionLines(unittest.TestCase):
    def test_the_flag_sets_the_revision(self):
        self.assertEqual(repro_cell.revision_lines("u14head", {}), ["set FFB_SERVER_REVISION=u14head"])

    def test_the_flag_wins_over_the_environment(self):
        env = {"FFB_SERVER_REVISION": "0909"}
        self.assertEqual(repro_cell.revision_lines("u14head", env), ["set FFB_SERVER_REVISION=u14head"])

    def test_base_clears_an_inherited_revision(self):
        env = {"FFB_SERVER_REVISION": "u14head"}
        self.assertEqual(repro_cell.revision_lines("base", env), ["set FFB_SERVER_REVISION="])

    def test_the_environment_carries_over_without_the_flag(self):
        env = {"FFB_SERVER_REVISION": "u14head"}
        self.assertEqual(repro_cell.revision_lines(None, env), ["set FFB_SERVER_REVISION=u14head"])

    def test_nothing_is_written_without_flag_or_environment(self):
        self.assertEqual(repro_cell.revision_lines(None, {}), [])
        self.assertEqual(repro_cell.revision_lines(None, {"FFB_SERVER_REVISION": ""}), [])


if __name__ == "__main__":
    unittest.main()
