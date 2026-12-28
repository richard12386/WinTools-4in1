"""Тесты файловых действий, защиты системных путей, отката и структуры SHFILEOPSTRUCTW."""

from __future__ import annotations

import ctypes
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from pc_tidy import actions
from pc_tidy.config import is_protected_path
from pc_tidy.storage import StateStore


class TestActions(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.base = Path(self.tmp.name)
        self.data_dir = self.base / "data"
        self.work = self.base / "work"
        self.work.mkdir(parents=True)
        self.env_patch = mock.patch.dict(os.environ, {"PC_TIDY_DATA_DIR": str(self.data_dir)})
        self.env_patch.start()
        self.store = StateStore(self.data_dir / "state.db")

    def tearDown(self) -> None:
        self.env_patch.stop()
        self.tmp.cleanup()

    def test_shfileopstructw_alignment(self) -> None:
        if struct.calcsize("P") == 8:
            # На 64-bit Windows (без _pack_=1): HWND(8)+UINT(4)+pad(4)+pFrom(8)+pTo(8)+WORD(2)+pad(2)+BOOL(4)+hNameMappings(8)+LPCWSTR(8) = 56
            self.assertEqual(ctypes.sizeof(actions.SHFILEOPSTRUCTW), 56)
        else:
            self.assertEqual(ctypes.sizeof(actions.SHFILEOPSTRUCTW), 30)

    def test_protected_paths(self) -> None:
        self.assertTrue(is_protected_path(r"C:\\")[0])
        self.assertTrue(is_protected_path(r"C:\Windows")[0])
        self.assertTrue(is_protected_path(r"C:\Windows\System32\cmd.exe")[0])
        self.assertTrue(is_protected_path(Path.home())[0])
        self.assertTrue(is_protected_path(self.data_dir)[0])
        self.assertTrue(is_protected_path(self.data_dir / "state.db")[0])
        self.assertFalse(is_protected_path(self.work / "ok.txt")[0])

    def test_rename_and_undo(self) -> None:
        f = self.work / "old.txt"
        f.write_text("привет", encoding="utf-8")

        with self.assertRaises(ValueError):
            actions.rename_path(str(f), "bad/name.txt", self.store)

        res = actions.rename_path(str(f), "новый.txt", self.store)
        new_f = self.work / "новый.txt"
        self.assertFalse(f.exists())
        self.assertTrue(new_f.exists())

        undo_res = actions.undo_batch(res["batch_id"], self.store)
        self.assertEqual(len(undo_res["reverted"]), 1)
        self.assertTrue(f.exists())
        self.assertFalse(new_f.exists())

    def test_move_collision_and_undo(self) -> None:
        dst_dir = self.work / "target"
        dst_dir.mkdir()
        (dst_dir / "a.txt").write_text("existing", encoding="utf-8")

        src = self.work / "a.txt"
        src.write_text("moving", encoding="utf-8")

        res = actions.move_paths([str(src)], str(dst_dir), self.store)
        self.assertEqual(len(res["moved"]), 1)
        moved_dst = Path(res["moved"][0]["dst"])
        self.assertEqual(moved_dst.name, "a (1).txt")
        self.assertTrue(moved_dst.exists())

        actions.undo_batch(res["batch_id"], self.store)
        self.assertTrue(src.exists())
        self.assertFalse(moved_dst.exists())

    def test_delete_permanent_and_mocked_recycle(self) -> None:
        f_perm = self.work / "perm.txt"
        f_perm.write_bytes(b"12345")
        res_perm = actions.delete_paths([str(f_perm)], mode="permanent", store=self.store)
        self.assertEqual(res_perm["deleted"], [str(f_perm)])
        self.assertEqual(res_perm["freed_bytes"], 5)
        self.assertFalse(f_perm.exists())

        f_rec = self.work / "rec.txt"
        f_rec.write_bytes(b"abc")
        with mock.patch("pc_tidy.actions.send_to_recycle_bin") as mock_recycle:
            res_rec = actions.delete_paths([str(f_rec)], mode="recycle", store=self.store)
            mock_recycle.assert_called_once()
            self.assertEqual(res_rec["deleted"], [str(f_rec)])
            self.assertEqual(len(res_rec["failed"]), 0)

        with self.assertRaises(ValueError):
            actions.undo_batch(res_perm["batch_id"], self.store)


if __name__ == "__main__":
    unittest.main()
