import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
FIX = os.path.join(HERE, "..", "fixtures")
sys.path.insert(0, HERE)

import parse_stream  # noqa: E402
import report  # noqa: E402


def load(name):
    with open(os.path.join(FIX, name)) as f:
        return [json.loads(line) for line in f if line.startswith("{")]


class ParseStream(unittest.TestCase):
    def test_counts_tool_calls_by_name_and_dedupes_repeats(self):
        s = parse_stream.summarize(load("stream-gui.jsonl"))
        self.assertEqual(s["tool_calls"], 4)
        self.assertEqual(s["tool_calls_by_name"], {"Bash": 1, "mcp__gui-ssh__click": 1, "mcp__gui-ssh__screenshot": 2})
        self.assertEqual(s["tool_errors"], 1)

    def test_reads_result_fields(self):
        s = parse_stream.summarize(load("stream-gui.jsonl"))
        self.assertTrue(s["result_present"])
        self.assertEqual((s["turns"], s["cost_usd"], s["agent_duration_ms"]), (5, 0.31, 42000))
        self.assertEqual(s["model"], "claude-sonnet-5-5")

    def test_killed_run_has_no_result(self):
        s = parse_stream.summarize(load("stream-timeout.jsonl"))
        self.assertFalse(s["result_present"])
        self.assertEqual(s["tool_calls"], 1)
        self.assertIsNone(s["turns"])

    def test_cli_redacts_token_and_drops_image_data(self):
        with tempfile.TemporaryDirectory() as d:
            out = os.path.join(d, "t.jsonl")
            env = {**os.environ, "GUI_SSH_TOKEN": "SECRETTOKEN"}
            with open(os.path.join(FIX, "stream-gui.jsonl")) as stdin:
                p = subprocess.run([sys.executable, "-I", os.path.join(HERE, "parse_stream.py"), "--out", out],
                                   stdin=stdin, capture_output=True, text=True, env=env, check=True)
            with open(out) as f:
                saved = f.read()
        self.assertNotIn("SECRETTOKEN", saved)
        self.assertNotIn("SECRETTOKEN", p.stdout)
        self.assertNotIn("AAAAAAAA", saved)
        self.assertIn("<redacted>", saved)
        self.assertEqual(json.loads(p.stdout)["tool_calls"], 4)


class Report(unittest.TestCase):
    def test_agent_table(self):
        rec = {"mode": "agent", "run_id": "r1", "label": "before", "model": "m", "ssh_shell": False, "host": "h",
               "task": "wallpaper", "passed": True, "wall_s": 61.4, "tool_calls": 3,
               "tool_calls_by_name": {"mcp__gui-ssh__click": 2, "mcp__gui-ssh__screenshot": 1}, "turns": 4,
               "cost_usd": 0.1234, "tool_errors": 0, "timed_out": False, "restore_ok": True}
        md = report.render([rec, {**rec, "task": "x", "passed": False, "timed_out": True}])
        self.assertIn("Pass rate 1/2", md)
        self.assertIn("| wallpaper | pass | 61 | 3 | click 2, screenshot 1 | 4 | 0.12 | - |", md)
        self.assertIn("timed out", md)


if __name__ == "__main__":
    unittest.main()
