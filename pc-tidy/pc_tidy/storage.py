"""SQLite-хранилище кэша хешей и журнала операций (с поддержкой отката)."""

from __future__ import annotations

import os
import sqlite3
import threading
import time
from contextlib import contextmanager
from pathlib import Path
from typing import Any, Iterator

from .config import get_data_dir

_DB_LOCK = threading.RLock()


def _norm_key(path: str) -> str:
    return os.path.normcase(os.path.normpath(os.path.abspath(path)))


class StateStore:
    """Потокобезопасное SQLite-хранилище состояния PC Tidy."""

    def __init__(self, db_path: Path | str | None = None) -> None:
        self.db_path = Path(db_path) if db_path is not None else get_data_dir() / "state.db"
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self._init_schema()

    @contextmanager
    def _connect(self) -> Iterator[sqlite3.Connection]:
        conn = sqlite3.connect(str(self.db_path), timeout=10.0)
        conn.row_factory = sqlite3.Row
        try:
            conn.execute("PRAGMA journal_mode=WAL;")
            conn.execute("PRAGMA busy_timeout=5000;")
            conn.execute("PRAGMA foreign_keys=ON;")
            yield conn
            conn.commit()
        except Exception:
            conn.rollback()
            raise
        finally:
            conn.close()

    def _init_schema(self) -> None:
        with _DB_LOCK, self._connect() as conn:
            conn.executescript(
                """
                CREATE TABLE IF NOT EXISTS hash_cache (
                    path TEXT PRIMARY KEY,
                    size INTEGER NOT NULL,
                    mtime_ns INTEGER NOT NULL,
                    partial_hash TEXT,
                    full_hash TEXT,
                    updated_at REAL NOT NULL
                );

                CREATE TABLE IF NOT EXISTS batches (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    action TEXT NOT NULL,
                    created_at REAL NOT NULL,
                    summary TEXT NOT NULL,
                    undoable INTEGER NOT NULL DEFAULT 1,
                    status TEXT NOT NULL DEFAULT 'completed'
                );

                CREATE TABLE IF NOT EXISTS batch_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    batch_id INTEGER NOT NULL REFERENCES batches(id) ON DELETE CASCADE,
                    op_type TEXT NOT NULL,
                    src_path TEXT NOT NULL,
                    dst_path TEXT,
                    size INTEGER NOT NULL DEFAULT 0,
                    status TEXT NOT NULL DEFAULT 'done',
                    error TEXT
                );

                CREATE INDEX IF NOT EXISTS idx_batch_items_batch_id
                    ON batch_items(batch_id);
                """
            )

    def get_cached_hashes(
        self, entries: list[tuple[str, int, int]]
    ) -> dict[str, tuple[str | None, str | None]]:
        """Возвращает словарь {path: (partial_hash, full_hash)} при совпадении (size, mtime_ns)."""
        if not entries:
            return {}
        result: dict[str, tuple[str | None, str | None]] = {}
        key_to_meta: dict[str, tuple[str, int, int]] = {}
        for path, size, mtime_ns in entries:
            key_to_meta[_norm_key(path)] = (path, size, mtime_ns)

        keys = list(key_to_meta.keys())
        chunk_size = 500
        with _DB_LOCK, self._connect() as conn:
            for i in range(0, len(keys), chunk_size):
                chunk = keys[i : i + chunk_size]
                placeholders = ",".join("?" for _ in chunk)
                rows = conn.execute(
                    f"SELECT path, size, mtime_ns, partial_hash, full_hash "
                    f"FROM hash_cache WHERE path IN ({placeholders})",
                    chunk,
                ).fetchall()
                for row in rows:
                    orig_path, expected_size, expected_mtime_ns = key_to_meta[row["path"]]
                    if (
                        row["size"] == expected_size
                        and row["mtime_ns"] == expected_mtime_ns
                    ):
                        result[orig_path] = (row["partial_hash"], row["full_hash"])
        return result

    def put_cached_hashes(
        self, rows: list[tuple[str, int, int, str | None, str | None]]
    ) -> None:
        """Пакетно сохраняет или обновляет кэш хешей."""
        if not rows:
            return
        now = time.time()
        payload = [
            (_norm_key(path), int(size), int(mtime_ns), partial_hash, full_hash, now)
            for path, size, mtime_ns, partial_hash, full_hash in rows
        ]
        with _DB_LOCK, self._connect() as conn:
            conn.executemany(
                """
                INSERT INTO hash_cache (path, size, mtime_ns, partial_hash, full_hash, updated_at)
                VALUES (?, ?, ?, ?, ?, ?)
                ON CONFLICT(path) DO UPDATE SET
                    size = excluded.size,
                    mtime_ns = excluded.mtime_ns,
                    partial_hash = COALESCE(excluded.partial_hash, hash_cache.partial_hash),
                    full_hash = COALESCE(excluded.full_hash, hash_cache.full_hash),
                    updated_at = excluded.updated_at
                """,
                payload,
            )

    def create_batch(self, action: str, summary: str, undoable: bool = True) -> int:
        now = time.time()
        with _DB_LOCK, self._connect() as conn:
            cur = conn.execute(
                """
                INSERT INTO batches (action, created_at, summary, undoable, status)
                VALUES (?, ?, ?, ?, 'completed')
                """,
                (action, now, summary, 1 if undoable else 0),
            )
            return int(cur.lastrowid)

    def add_batch_items(self, batch_id: int, items: list[dict[str, Any]]) -> None:
        if not items:
            return
        payload = [
            (
                batch_id,
                str(item.get("op_type", "")),
                str(item.get("src_path", "")),
                item.get("dst_path"),
                int(item.get("size", 0)),
                str(item.get("status", "done")),
                item.get("error"),
            )
            for item in items
        ]
        with _DB_LOCK, self._connect() as conn:
            conn.executemany(
                """
                INSERT INTO batch_items (batch_id, op_type, src_path, dst_path, size, status, error)
                VALUES (?, ?, ?, ?, ?, ?, ?)
                """,
                payload,
            )

    def update_batch_status(self, batch_id: int, status: str) -> None:
        with _DB_LOCK, self._connect() as conn:
            conn.execute(
                "UPDATE batches SET status = ? WHERE id = ?",
                (status, int(batch_id)),
            )

    def list_batches(self, limit: int = 50) -> list[dict[str, Any]]:
        with _DB_LOCK, self._connect() as conn:
            rows = conn.execute(
                """
                SELECT
                    b.id, b.action, b.created_at, b.summary, b.undoable, b.status,
                    COUNT(bi.id) AS total_items,
                    SUM(CASE WHEN bi.status = 'done' THEN 1 ELSE 0 END) AS done_items,
                    SUM(CASE WHEN bi.status = 'failed' THEN 1 ELSE 0 END) AS failed_items,
                    COALESCE(SUM(CASE WHEN bi.status = 'done' THEN bi.size ELSE 0 END), 0) AS total_bytes
                FROM batches b
                LEFT JOIN batch_items bi ON bi.batch_id = b.id
                GROUP BY b.id
                ORDER BY b.id DESC
                LIMIT ?
                """,
                (max(1, min(500, int(limit))),),
            ).fetchall()
            return [
                {
                    "id": int(r["id"]),
                    "action": r["action"],
                    "created_at": float(r["created_at"]),
                    "summary": r["summary"],
                    "undoable": bool(r["undoable"]),
                    "status": r["status"],
                    "total_items": int(r["total_items"] or 0),
                    "done_items": int(r["done_items"] or 0),
                    "failed_items": int(r["failed_items"] or 0),
                    "total_bytes": int(r["total_bytes"] or 0),
                }
                for r in rows
            ]

    def get_batch(self, batch_id: int) -> dict[str, Any] | None:
        with _DB_LOCK, self._connect() as conn:
            row = conn.execute(
                "SELECT id, action, created_at, summary, undoable, status FROM batches WHERE id = ?",
                (int(batch_id),),
            ).fetchone()
            if row is None:
                return None
            items = conn.execute(
                """
                SELECT id, batch_id, op_type, src_path, dst_path, size, status, error
                FROM batch_items
                WHERE batch_id = ?
                ORDER BY id ASC
                """,
                (int(batch_id),),
            ).fetchall()
            return {
                "id": int(row["id"]),
                "action": row["action"],
                "created_at": float(row["created_at"]),
                "summary": row["summary"],
                "undoable": bool(row["undoable"]),
                "status": row["status"],
                "items": [
                    {
                        "id": int(it["id"]),
                        "batch_id": int(it["batch_id"]),
                        "op_type": it["op_type"],
                        "src_path": it["src_path"],
                        "dst_path": it["dst_path"],
                        "size": int(it["size"] or 0),
                        "status": it["status"],
                        "error": it["error"],
                    }
                    for it in items
                ],
            }
