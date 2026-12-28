"""Генерация плана сортировки (dry-run), разрешение конфликтов имён и применение."""

from __future__ import annotations

import os
import shutil
import time
import uuid
from datetime import datetime
from pathlib import Path
from typing import Any

from .config import (
    CATEGORY_FOLDERS,
    CATEGORY_LABELS,
    DEFAULT_IGNORE_NAMES,
    get_category,
    is_protected_path,
)
from .storage import StateStore

VALID_STRATEGIES = {"by_type", "by_type_date", "by_date"}


def _norm_key(path: str | Path) -> str:
    return os.path.normcase(os.path.normpath(os.path.abspath(str(path))))


def resolve_collision(dst: Path, reserved: set[str] | None = None) -> tuple[Path, bool]:
    """Если файл dst уже существует или занят в плане, подбирает имя 'stem (N).ext'."""
    reserved_set = reserved if reserved is not None else set()
    key = _norm_key(dst)
    if not dst.exists() and key not in reserved_set:
        reserved_set.add(key)
        return dst, False

    parent = dst.parent
    stem = dst.stem
    suffix = dst.suffix
    counter = 1
    while True:
        candidate = parent / f"{stem} ({counter}){suffix}"
        cand_key = _norm_key(candidate)
        if not candidate.exists() and cand_key not in reserved_set:
            reserved_set.add(cand_key)
            return candidate, True
        counter += 1


def _compute_target_subdir(
    category: str, mtime: float, strategy: str
) -> Path:
    dt = datetime.fromtimestamp(mtime)
    year = f"{dt.year:04d}"
    year_month = f"{dt.year:04d}-{dt.month:02d}"
    folder = CATEGORY_FOLDERS.get(category, CATEGORY_FOLDERS["other"])

    if strategy == "by_type":
        return Path(folder)
    if strategy == "by_type_date":
        return Path(folder) / year_month
    if strategy == "by_date":
        return Path(year) / year_month
    raise ValueError(f"Неизвестная стратегия сортировки: {strategy}")


def _is_hidden_path(path: Path, entry_name: str, st: os.stat_result) -> bool:
    if entry_name.startswith("."):
        return True
    attrs = getattr(st, "st_file_attributes", 0)
    return bool(attrs & 0x2)


def _iter_source_files(
    root: Path,
    recursive: bool,
    ignore_set: set[str],
    ignore_hidden: bool,
) -> list[tuple[Path, os.stat_result]]:
    found: list[tuple[Path, os.stat_result]] = []
    if not root.exists() or not root.is_dir():
        return found

    stack = [root]
    while stack:
        current = stack.pop()
        try:
            with os.scandir(current) as it:
                for entry in it:
                    name = entry.name
                    if name.lower() in ignore_set:
                        continue
                    try:
                        if entry.is_symlink():
                            continue
                        isjunction = getattr(os.path, "isjunction", None)
                        if isjunction and isjunction(entry.path):
                            continue
                        is_dir = entry.is_dir(follow_symlinks=False)
                        st = entry.stat(follow_symlinks=False)
                    except OSError:
                        continue

                    if ignore_hidden and _is_hidden_path(Path(entry.path), name, st):
                        continue

                    if is_dir:
                        if recursive:
                            stack.append(Path(entry.path))
                    elif entry.is_file(follow_symlinks=False):
                        found.append((Path(os.path.normpath(entry.path)), st))
        except OSError:
            continue

    found.sort(key=lambda pair: _norm_key(pair[0]))
    return found


def build_sort_plan(
    roots: list[str],
    strategy: str = "by_type",
    recursive: bool = False,
    target_dir: str | None = None,
    ignore_names: set[str] | list[str] | None = None,
    ignore_hidden: bool = True,
    stale_only_days: int | None = None,
) -> dict[str, Any]:
    """Строит план сортировки файлов без изменения диска (dry-run)."""
    if strategy not in VALID_STRATEGIES:
        raise ValueError(f"Неподдерживаемая стратегия: {strategy}")

    ignore_set = {
        n.lower() for n in (ignore_names if ignore_names is not None else DEFAULT_IGNORE_NAMES)
    }

    target_base: Path | None = None
    if target_dir and target_dir.strip():
        target_base = Path(os.path.normpath(os.path.abspath(target_dir.strip())))
        protected, reason = is_protected_path(target_base)
        if protected:
            raise ValueError(f"Целевая папка защищена: {reason}")

    clean_roots: list[Path] = []
    for r in roots:
        if not r or not r.strip():
            continue
        rp = Path(os.path.normpath(os.path.abspath(r.strip())))
        protected, reason = is_protected_path(rp)
        if protected:
            raise ValueError(f"Исходная папка защищена ({rp}): {reason}")
        if not rp.exists() or not rp.is_dir():
            raise ValueError(f"Папка не найдена: {rp}")
        clean_roots.append(rp)

    if not clean_roots:
        raise ValueError("Не выбрано ни одной папки для сортировки.")

    stale_cutoff = (
        time.time() - stale_only_days * 86400
        if stale_only_days is not None and stale_only_days > 0
        else None
    )

    items: list[dict[str, Any]] = []
    reserved: set[str] = set()
    skipped_already_sorted = 0
    collisions_count = 0
    total_bytes = 0

    for root in clean_roots:
        base_dir = target_base if target_base is not None else root
        candidates = _iter_source_files(root, recursive, ignore_set, ignore_hidden)

        for src_path, st in candidates:
            if stale_cutoff is not None and st.st_mtime > stale_cutoff:
                continue

            ext = src_path.suffix.lower()
            category = get_category(ext)
            rel_subdir = _compute_target_subdir(category, st.st_mtime, strategy)
            desired_dst = base_dir / rel_subdir / src_path.name

            # Уже лежит в нужной папке
            if _norm_key(src_path) == _norm_key(desired_dst):
                skipped_already_sorted += 1
                reserved.add(_norm_key(src_path))
                continue

            final_dst, collided = resolve_collision(desired_dst, reserved)
            if collided:
                collisions_count += 1

            items.append({
                "index": len(items),
                "src": str(src_path),
                "dst": str(final_dst),
                "name": src_path.name,
                "size": int(st.st_size),
                "category": category,
                "category_label": CATEGORY_LABELS.get(category, category),
                "root": str(root),
                "collision_resolved": collided,
            })
            total_bytes += int(st.st_size)

    return {
        "plan_id": uuid.uuid4().hex[:12],
        "strategy": strategy,
        "recursive": bool(recursive),
        "target_dir": str(target_base) if target_base is not None else None,
        "roots": [str(r) for r in clean_roots],
        "items": items,
        "total_files": len(items),
        "total_bytes": total_bytes,
        "skipped_already_sorted": skipped_already_sorted,
        "collisions_count": collisions_count,
    }


def _cleanup_empty_parents(dirs: set[str], stop_roots: set[str]) -> list[str]:
    removed: list[str] = []
    # Удаляем снизу вверх (самые глубокие первыми)
    for d in sorted(dirs, key=lambda p: len(Path(p).parts), reverse=True):
        cur = Path(d)
        while True:
            cur_norm = _norm_key(cur)
            if cur_norm in stop_roots:
                break
            protected, _ = is_protected_path(cur)
            if protected or not cur.exists() or not cur.is_dir():
                break
            try:
                if any(cur.iterdir()):
                    break
                cur.rmdir()
                removed.append(str(cur))
                cur = cur.parent
            except OSError:
                break
    return removed


def apply_sort_plan(
    items: list[dict[str, Any]],
    store: StateStore,
    cleanup_empty_dirs: bool = False,
    stop_roots: list[str] | None = None,
) -> dict[str, Any]:
    """Применяет план сортировки и записывает откатываемый пакет в историю."""
    if not items:
        return {
            "batch_id": None,
            "moved": [],
            "failed": [],
            "moved_map": {},
            "removed_dirs": [],
        }

    batch_id = store.create_batch(
        action="sort",
        summary=f"Сортировка файлов: {len(items)} шт.",
        undoable=True,
    )

    moved: list[dict[str, Any]] = []
    moved_map: dict[str, str] = {}
    failed: list[dict[str, str]] = []
    batch_items: list[dict[str, Any]] = []
    source_dirs: set[str] = set()
    stop_root_norms = {_norm_key(r) for r in (stop_roots or [])}

    for entry in items:
        src_str = str(entry.get("src", "")).strip()
        dst_str = str(entry.get("dst", "")).strip()
        if not src_str or not dst_str:
            continue

        src = Path(os.path.normpath(os.path.abspath(src_str)))
        dst = Path(os.path.normpath(os.path.abspath(dst_str)))

        prot_src, reason_src = is_protected_path(src)
        if prot_src:
            failed.append({"src": str(src), "dst": str(dst), "error": reason_src})
            batch_items.append({
                "op_type": "move",
                "src_path": str(src),
                "dst_path": str(dst),
                "size": int(entry.get("size", 0)),
                "status": "failed",
                "error": reason_src,
            })
            continue

        prot_dst, reason_dst = is_protected_path(dst)
        if prot_dst:
            failed.append({"src": str(src), "dst": str(dst), "error": reason_dst})
            batch_items.append({
                "op_type": "move",
                "src_path": str(src),
                "dst_path": str(dst),
                "size": int(entry.get("size", 0)),
                "status": "failed",
                "error": reason_dst,
            })
            continue

        if not src.exists() or not src.is_file():
            err = "Исходный файл не найден."
            failed.append({"src": str(src), "dst": str(dst), "error": err})
            batch_items.append({
                "op_type": "move",
                "src_path": str(src),
                "dst_path": str(dst),
                "size": int(entry.get("size", 0)),
                "status": "failed",
                "error": err,
            })
            continue

        try:
            size = int(src.stat().st_size)
            dst.parent.mkdir(parents=True, exist_ok=True)
            # Защита от гонки: если файл появился на месте назначения после dry-run
            final_dst, _ = resolve_collision(dst)
            if _norm_key(src) == _norm_key(final_dst):
                continue
            source_dirs.add(str(src.parent))
            if entry.get("root"):
                stop_root_norms.add(_norm_key(entry["root"]))

            shutil.move(str(src), str(final_dst))
            moved.append({"src": str(src), "dst": str(final_dst), "size": size})
            moved_map[str(src)] = str(final_dst)
            batch_items.append({
                "op_type": "move",
                "src_path": str(src),
                "dst_path": str(final_dst),
                "size": size,
                "status": "done",
                "error": None,
            })
        except Exception as exc:
            err = str(exc)
            failed.append({"src": str(src), "dst": str(dst), "error": err})
            batch_items.append({
                "op_type": "move",
                "src_path": str(src),
                "dst_path": str(dst),
                "size": int(entry.get("size", 0)),
                "status": "failed",
                "error": err,
            })

    store.add_batch_items(batch_id, batch_items)
    if failed and not moved:
        store.update_batch_status(batch_id, "failed")
    elif failed:
        store.update_batch_status(batch_id, "partial")

    removed_dirs: list[str] = []
    if cleanup_empty_dirs and source_dirs:
        removed_dirs = _cleanup_empty_parents(source_dirs, stop_root_norms)

    return {
        "batch_id": batch_id,
        "moved": moved,
        "failed": failed,
        "moved_map": moved_map,
        "removed_dirs": removed_dirs,
    }
