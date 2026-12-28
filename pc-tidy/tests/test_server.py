"""Интеграционные тесты HTTP-сервера: CSRF, Origin, сканирование, сортировка и откат."""

from __future__ import annotations

import json
import os
import re
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from pc_tidy.server import create_server
from pc_tidy.storage import StateStore


class TestServer(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.base = Path(self.tmp.name)
        self.data_dir = self.base / "data"
        self.root = self.base / "scan_root"
        self.root.mkdir(parents=True)
        (self.root / "note.txt").write_text("hello", encoding="utf-8")
        (self.root / "copy.txt").write_text("hello", encoding="utf-8")

        self.env_patch = mock.patch.dict(os.environ, {"PC_TIDY_DATA_DIR": str(self.data_dir)})
        self.env_patch.start()
        self.store = StateStore(self.data_dir / "state.db")
        self.server = create_server("127.0.0.1", 0, store=self.store)
        self.port = self.server.server_address[1]
        self.base_url = f"http://127.0.0.1:{self.port}"
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def tearDown(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.env_patch.stop()
        self.tmp.cleanup()

    def _get(self, path: str) -> tuple[int, str]:
        with urllib.request.urlopen(self.base_url + path, timeout=5) as resp:
            return resp.status, resp.read().decode("utf-8")

    def _post(
        self,
        path: str,
        payload: dict,
        token: str | None = None,
        origin: str | None = None,
    ) -> tuple[int, dict]:
        headers = {"Content-Type": "application/json"}
        if token is not None:
            headers["X-PC-Tidy-Token"] = token
        if origin is not None:
            headers["Origin"] = origin
        req = urllib.request.Request(
            self.base_url + path,
            data=json.dumps(payload).encode("utf-8"),
            headers=headers,
            method="POST",
        )
        try:
            with urllib.request.urlopen(req, timeout=5) as resp:
                return resp.status, json.loads(resp.read().decode("utf-8"))
        except urllib.error.HTTPError as err:
            return err.code, json.loads(err.read().decode("utf-8"))

    def _fetch_csrf(self) -> str:
        status, html = self._get("/")
        self.assertEqual(status, 200)
        m = re.search(r'name="pc-tidy-csrf"\s+content="([a-f0-9]+)"', html)
        self.assertIsNotNone(m)
        return m.group(1)

    def test_csrf_and_origin_protection(self) -> None:
        token = self._fetch_csrf()

        code, _ = self._post("/api/scan/start", {"roots": [str(self.root)]}, token=None)
        self.assertEqual(code, 403)

        code, _ = self._post("/api/scan/start", {"roots": [str(self.root)]}, token="wrong")
        self.assertEqual(code, 403)

        code, _ = self._post(
            "/api/scan/start",
            {"roots": [str(self.root)]},
            token=token,
            origin="http://evil.example.com",
        )
        self.assertEqual(code, 403)

    def test_full_api_flow_scan_sort_undo(self) -> None:
        token = self._fetch_csrf()

        code, data = self._post("/api/scan/start", {"roots": [str(self.root)]}, token=token)
        self.assertEqual(code, 200)
        self.assertTrue(data["started"])

        # Ждём завершения фонового сканирования
        for _ in range(40):
            _, raw = self._get("/api/scan/status")
            st = json.loads(raw)
            if not st["running"]:
                break
            time.sleep(0.05)

        _, raw_rep = self._get("/api/report")
        rep = json.loads(raw_rep)
        self.assertTrue(rep["has_report"])
        self.assertEqual(rep["report"]["summary"]["total_files"], 2)
        self.assertEqual(rep["report"]["summary"]["duplicate_groups"], 1)

        code, plan = self._post(
            "/api/sort/preview",
            {"roots": [str(self.root)], "strategy": "by_type"},
            token=token,
        )
        self.assertEqual(code, 200)
        self.assertEqual(plan["total_files"], 2)

        code, applied = self._post(
            "/api/sort/apply",
            {"items": plan["items"], "roots": [str(self.root)]},
            token=token,
        )
        self.assertEqual(code, 200)
        self.assertEqual(len(applied["moved"]), 2)
        batch_id = applied["batch_id"]

        code, undone = self._post("/api/history/undo", {"batch_id": batch_id}, token=token)
        self.assertEqual(code, 200)
        self.assertEqual(len(undone["reverted"]), 2)
        self.assertTrue((self.root / "note.txt").exists())

    def test_config_exposes_drives_and_all_drives_scope(self) -> None:
        token = self._fetch_csrf()
        status, raw = self._get("/api/config")
        self.assertEqual(status, 200)
        cfg_data = json.loads(raw)
        self.assertIn("drives", cfg_data)
        self.assertTrue(len(cfg_data["drives"]) >= 1)

        with mock.patch("pc_tidy.server.get_all_fixed_drives", return_value=[str(self.root)]):
            code, data = self._post(
                "/api/scan/start",
                {"scope": "all_drives", "find_duplicates": False},
                token=token,
            )
            self.assertEqual(code, 200)
            self.assertEqual(data["roots"], [str(self.root)])
            for _ in range(40):
                _, raw_st = self._get("/api/scan/status")
                if not json.loads(raw_st)["running"]:
                    break
                time.sleep(0.05)
            _, raw_rep = self._get("/api/report")
            rep = json.loads(raw_rep)["report"]
            self.assertEqual(rep["summary"]["total_files"], 2)
            self.assertEqual(rep["summary"]["duplicate_groups"], 0)


if __name__ == "__main__":
    unittest.main()
