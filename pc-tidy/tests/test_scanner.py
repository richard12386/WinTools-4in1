"""Тесты сканера, дедупликации, кэша хешей и мутаций в памяти."""

from __future__ import annotations

import os
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from pc_tidy import scanner
from pc_tidy.storage import StateStore


class TestScanner(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.base = Path(self.tmp.name)
        self.data_dir = self.base / "data"
        self.root = self.base / "root"
        self.root.mkdir(parents=True)
        self.env_patch = mock.patch.dict(os.environ, {"PC_TIDY_DATA_DIR": str(self.data_dir)})
        self.env_patch.start()
        self.store = StateStore(self.data_dir / "state.db")

    def tearDown(self) -> None:
        self.env_patch.stop()
        self.tmp.cleanup()

    def test_scan_categories_ages_and_empty(self) -> None:
        (self.root / "photo.jpg").write_bytes(b"imgdata")
        (self.root / "empty.txt").write_bytes(b"")
        sub = self.root / "sub"
        sub.mkdir()
        old_file = sub / "old.pdf"
        old_file.write_bytes(b"pdf-content" * 10)
        old_ts = time.time() - 200 * 86400
        os.utime(old_file, (old_ts, old_ts))
        (self.root / "empty_dir").mkdir()

        res = scanner.scan_roots([str(self.root)], store=self.store, stale_days=90)
        report = res.to_report_dict()

        self.assertEqual(report["summary"]["total_files"], 3)
        self.assertEqual(report["summary"]["empty_files_count"], 1)
        self.assertEqual(report["summary"]["empty_dirs_count"], 1)
        self.assertEqual(report["summary"]["stale_files_count"], 1)
        self.assertEqual(report["summary"]["duplicate_groups"], 0)

        cat_keys = {c["key"] for c in report["categories"]}
        self.assertEqual(cat_keys, {"images", "documents"})
        self.assertTrue(any(f["name"] == "sub" for f in report["top_folders"]))

    def test_two_stage_duplicates_and_cache(self) -> None:
        # Создаём файлы > 192 КБ, чтобы задействовать стадию partial hash
        payload = (b"A" * 1024 + b"B" * 1024) * 120  # 240 КБ
        diff_mid = payload[:120000] + b"Z" + payload[120001:]

        f1 = self.root / "a.bin"
        f2 = self.root / "b.bin"
        f3 = self.root / "c_diff.bin"
        f1.write_bytes(payload)
        f2.write_bytes(payload)
        f3.write_bytes(diff_mid)

        res1 = scanner.scan_roots([str(self.root)], store=self.store)
        self.assertEqual(len(res1.duplicates), 1)
        self.assertEqual(res1.duplicates[0]["count"], 2)
        self.assertEqual(res1.duplicates[0]["wasted_bytes"], len(payload))

        # Повторное сканирование должно взять хеши из кэша SQLite без повторного вычисления
        with mock.patch("pc_tidy.scanner.compute_full_sha256") as mock_full:
            res2 = scanner.scan_roots([str(self.root)], store=self.store)
            self.assertEqual(len(res2.duplicates), 1)
            mock_full.assert_not_called()

    def test_apply_mutation_updates_duplicates(self) -> None:
        data = b"duplicate-small"
        f1 = self.root / "1.txt"
        f2 = self.root / "2.txt"
        f1.write_bytes(data)
        f2.write_bytes(data)

        res = scanner.scan_roots([str(self.root)], store=self.store)
        self.assertEqual(len(res.duplicates), 1)

        res.apply_mutation(deleted_paths=[str(f2)])
        self.assertEqual(len(res.duplicates), 0)
        self.assertEqual(len(res.files), 1)

        new_path = str(self.root / "renamed.txt")
        res.apply_mutation(moved_map={str(f1): new_path})
        self.assertEqual(res.files[0].name, "renamed.txt")
        self.assertEqual(res.files[0].path, new_path)

    def test_query_files_filters(self) -> None:
        (self.root / "big.zip").write_bytes(b"x" * 2048)
        (self.root / "small.txt").write_bytes(b"hi")
        (self.root / "zero.log").write_bytes(b"")

        res = scanner.scan_roots([str(self.root)], store=self.store)
        only_archives = res.query_files(category="archives")
        self.assertEqual(only_archives["total"], 1)
        self.assertEqual(only_archives["items"][0]["name"], "big.zip")

        only_empty = res.query_files(empty_only=True)
        self.assertEqual(only_empty["total"], 1)
        self.assertEqual(only_empty["items"][0]["name"], "zero.log")

        by_search = res.query_files(q="small")
        self.assertEqual(by_search["total"], 1)

    def test_whole_pc_options_and_drive_list(self) -> None:
        from pc_tidy.config import list_drives, normalize_root_path

        self.assertEqual(normalize_root_path("c:"), "C:\\")
        drives = list_drives()
        self.assertTrue(len(drives) >= 1)
        self.assertIn("total_bytes", drives[0])

        # Проверяем find_duplicates=False и min_dup_size
        (self.root / "d1.bin").write_bytes(b"a" * 50)
        (self.root / "d2.bin").write_bytes(b"a" * 50)
        (self.root / "big1.bin").write_bytes(b"b" * 500)
        (self.root / "big2.bin").write_bytes(b"b" * 500)

        res_no_dupes = scanner.scan_roots(
            [str(self.root)], store=self.store, find_duplicates=False
        )
        self.assertEqual(len(res_no_dupes.duplicates), 0)

        res_min_size = scanner.scan_roots(
            [str(self.root)], store=self.store, min_dup_size=200
        )
        self.assertEqual(len(res_min_size.duplicates), 1)
        self.assertEqual(res_min_size.duplicates[0]["size"], 500)

        # Проверяем пропуск SystemRoot при skip_windows_dir=True
        fake_win = self.root / "Windows"
        fake_win.mkdir()
        (fake_win / "sys.dll").write_bytes(b"dll")
        with mock.patch.dict(os.environ, {"SystemRoot": str(fake_win)}):
            res_skip = scanner.scan_roots(
                [str(self.root)], store=self.store, skip_windows_dir=True
            )
            self.assertFalse(any(f.name == "sys.dll" for f in res_skip.files))
            res_inc = scanner.scan_roots(
                [str(self.root)], store=self.store, skip_windows_dir=False
            )
            self.assertTrue(any(f.name == "sys.dll" for f in res_inc.files))

    def test_detailed_progress_phases_bytes_and_cache(self) -> None:
        # Создаём два одинаковых файла > 192 КБ (по 240 КБ), чтобы прошли partial + full
        payload = (b"X" * 1024 + b"Y" * 1024) * 120
        (self.root / "big1.bin").write_bytes(payload)
        (self.root / "big2.bin").write_bytes(payload)

        events1: list[scanner.ScanProgress] = []
        res1 = scanner.scan_roots(
            [str(self.root)],
            store=self.store,
            progress_callback=lambda p: events1.append(p),
        )
        self.assertEqual(len(res1.duplicates), 1)

        phases1 = [e.phase for e in events1]
        self.assertIn("hashing_partial", phases1)
        self.assertIn("hashing_full", phases1)
        self.assertIn("finalizing", phases1)
        self.assertEqual(phases1[-1], "done")

        partial_last = [e for e in events1 if e.phase == "hashing_partial"][-1]
        self.assertEqual(partial_last.stage_done, 2)
        self.assertEqual(partial_last.stage_total, 2)

        full_last = [e for e in events1 if e.phase == "hashing_full"][-1]
        self.assertEqual(full_last.stage_done, 2)
        self.assertEqual(full_last.stage_total, 2)
        self.assertEqual(full_last.hash_bytes_done, len(payload) * 2)
        self.assertEqual(full_last.hash_bytes_total, len(payload) * 2)
        self.assertEqual(full_last.duplicates_found_groups, 1)

        # Повторное сканирование должно показать попадания в кэш
        events2: list[scanner.ScanProgress] = []
        scanner.scan_roots(
            [str(self.root)],
            store=self.store,
            progress_callback=lambda p: events2.append(p),
        )
        full_last2 = [e for e in events2 if e.phase == "hashing_full"][-1]
        self.assertEqual(full_last2.cache_hits, 2)
        self.assertEqual(full_last2.hash_bytes_read, 0)


if __name__ == "__main__":
    unittest.main()
