"""Тесты сортировщика (dry-run, стратегии, конфликты, применение и очистка папок)."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from datetime import datetime
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from pc_tidy.organizer import apply_sort_plan, build_sort_plan
from pc_tidy.storage import StateStore


class TestOrganizer(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.base = Path(self.tmp.name)
        self.data_dir = self.base / "data"
        self.root = self.base / "downloads"
        self.root.mkdir(parents=True)
        self.env_patch = mock.patch.dict(os.environ, {"PC_TIDY_DATA_DIR": str(self.data_dir)})
        self.env_patch.start()
        self.store = StateStore(self.data_dir / "state.db")

    def tearDown(self) -> None:
        self.env_patch.stop()
        self.tmp.cleanup()

    def test_by_type_and_collision_resolution(self) -> None:
        (self.root / "pic.png").write_bytes(b"123")
        img_dir = self.root / "Изображения"
        img_dir.mkdir()
        (img_dir / "pic.png").write_bytes(b"existing")

        plan = build_sort_plan([str(self.root)], strategy="by_type", recursive=False)
        self.assertEqual(plan["total_files"], 1)
        self.assertEqual(plan["collisions_count"], 1)
        item = plan["items"][0]
        self.assertTrue(item["collision_resolved"])
        self.assertEqual(Path(item["dst"]).name, "pic (1).png")

        res = apply_sort_plan(plan["items"], self.store)
        self.assertEqual(len(res["moved"]), 1)
        self.assertEqual(len(res["failed"]), 0)
        self.assertTrue((img_dir / "pic.png").exists())
        self.assertTrue((img_dir / "pic (1).png").exists())

    def test_by_type_date_and_by_date(self) -> None:
        f = self.root / "doc.pdf"
        f.write_bytes(b"pdf")
        fixed_ts = datetime(2025, 4, 15, 12, 0).timestamp()
        os.utime(f, (fixed_ts, fixed_ts))

        p1 = build_sort_plan([str(self.root)], strategy="by_type_date")
        self.assertTrue(p1["items"][0]["dst"].endswith(str(Path("Документы") / "2025-04" / "doc.pdf")))

        p2 = build_sort_plan([str(self.root)], strategy="by_date")
        self.assertTrue(p2["items"][0]["dst"].endswith(str(Path("2025") / "2025-04" / "doc.pdf")))

    def test_recursive_and_cleanup_empty(self) -> None:
        sub = self.root / "nested" / "deep"
        sub.mkdir(parents=True)
        (sub / "song.mp3").write_bytes(b"audio")

        plan_flat = build_sort_plan([str(self.root)], strategy="by_type", recursive=False)
        self.assertEqual(plan_flat["total_files"], 0)

        plan_rec = build_sort_plan([str(self.root)], strategy="by_type", recursive=True)
        self.assertEqual(plan_rec["total_files"], 1)

        res = apply_sort_plan(
            plan_rec["items"],
            self.store,
            cleanup_empty_dirs=True,
            stop_roots=[str(self.root)],
        )
        self.assertEqual(len(res["moved"]), 1)
        self.assertFalse(sub.exists())
        self.assertTrue(self.root.exists())

    def test_protected_root_rejected(self) -> None:
        with self.assertRaises(ValueError):
            build_sort_plan([r"C:\Windows"], strategy="by_type")


if __name__ == "__main__":
    unittest.main()
