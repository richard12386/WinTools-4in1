"""Тесты CLI-команд PC Tidy."""

from __future__ import annotations

import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from pc_tidy.cli import main


class TestCLI(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.base = Path(self.tmp.name)
        self.data_dir = self.base / "data"
        self.root = self.base / "files"
        self.root.mkdir(parents=True)
        (self.root / "a.txt").write_text("same", encoding="utf-8")
        (self.root / "b.txt").write_text("same", encoding="utf-8")
        (self.root / "img.jpg").write_bytes(b"jpgdata")
        self.env_patch = mock.patch.dict(os.environ, {"PC_TIDY_DATA_DIR": str(self.data_dir)})
        self.env_patch.start()

    def tearDown(self) -> None:
        self.env_patch.stop()
        self.tmp.cleanup()

    def _run_cli(self, argv: list[str]) -> tuple[int, str]:
        buf = io.StringIO()
        with redirect_stdout(buf):
            code = main(argv)
        return code, buf.getvalue()

    def test_scan_dupes_large_stale(self) -> None:
        code, out = self._run_cli(["scan", "--roots", str(self.root), "--json"])
        self.assertEqual(code, 0)
        data = json.loads(out)
        self.assertEqual(data["summary"]["total_files"], 3)
        self.assertEqual(data["summary"]["duplicate_groups"], 1)

        code, out = self._run_cli(["dupes", "--roots", str(self.root), "--json"])
        self.assertEqual(code, 0)
        groups = json.loads(out)
        self.assertEqual(len(groups), 1)

        code, out = self._run_cli(["large", "--roots", str(self.root), "--top", "5", "--json"])
        self.assertEqual(code, 0)
        self.assertEqual(len(json.loads(out)["files"]), 3)

        code, out = self._run_cli(["stale", "--roots", str(self.root), "--days", "1", "--json"])
        self.assertEqual(code, 0)
        self.assertIsInstance(json.loads(out), list)

    def test_sort_dry_run_apply_and_undo(self) -> None:
        code, out = self._run_cli(["sort", "--root", str(self.root), "--json"])
        self.assertEqual(code, 0)
        plan = json.loads(out)
        self.assertEqual(plan["total_files"], 3)
        self.assertTrue((self.root / "a.txt").exists())

        code, out = self._run_cli(["sort", "--root", str(self.root), "--apply", "--yes", "--json"])
        self.assertEqual(code, 0)
        res = json.loads(out)
        self.assertEqual(len(res["moved"]), 3)
        self.assertFalse((self.root / "a.txt").exists())

        code, out = self._run_cli(["undo", str(res["batch_id"])])
        self.assertEqual(code, 0)
        self.assertTrue((self.root / "a.txt").exists())

    def test_whole_pc_cli_flag(self) -> None:
        with mock.patch("pc_tidy.cli.get_all_fixed_drives", return_value=[str(self.root)]):
            code, out = self._run_cli(["scan", "--whole-pc", "--no-dupes", "--json"])
            self.assertEqual(code, 0)
            data = json.loads(out)
            self.assertEqual(data["summary"]["total_files"], 3)
            self.assertEqual(data["summary"]["duplicate_groups"], 0)

    def test_serve_desktop_ready_and_stdin_eof_exit(self) -> None:
        import subprocess

        env = os.environ.copy()
        env["PC_TIDY_DATA_DIR"] = str(self.data_dir)
        env["PYTHONUTF8"] = "1"
        env["PYTHONPATH"] = str(Path(__file__).resolve().parent.parent)
        proc = subprocess.Popen(
            [sys.executable, "-u", "-m", "pc_tidy", "serve", "--port", "0", "--no-open", "--desktop"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            env=env,
        )
        try:
            ready_line = proc.stdout.readline().strip()
            self.assertTrue(ready_line.startswith("PC_TIDY_READY http://127.0.0.1:"), ready_line)
            proc.stdin.close()
            rc = proc.wait(timeout=5)
            self.assertEqual(rc, 0)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=3)


if __name__ == "__main__":
    unittest.main()
