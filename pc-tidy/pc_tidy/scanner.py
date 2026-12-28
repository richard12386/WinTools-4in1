"""Быстрое сканирование папок, агрегация размеров и двухэтапный поиск дубликатов."""

from __future__ import annotations

import hashlib
import os
import stat
import threading
import time
from collections import defaultdict
from dataclasses import dataclass, field
from typing import Any, Callable

from .config import (
    CATEGORY_COLORS,
    CATEGORY_LABELS,
    DEFAULT_IGNORE_NAMES,
    WINDOWS_SYSTEM_ROOT_DIRS,
    get_category,
    normalize_root_path,
)
from .storage import StateStore

PARTIAL_CHUNK_SIZE = 64 * 1024  # 64 КБ
PARTIAL_THRESHOLD = 3 * PARTIAL_CHUNK_SIZE  # 192 КБ
FULL_CHUNK_SIZE = 1024 * 1024  # 1 МБ
MAX_ERRORS_LOGGED = 200
MAX_REPORT_DUPLICATE_GROUPS = 500
FILE_ATTRIBUTE_HIDDEN = 0x2


def _norm_path(path: str) -> str:
    return os.path.normcase(os.path.normpath(os.path.abspath(path)))


def _is_hidden_entry(name: str, st: os.stat_result | None) -> bool:
    if name.startswith("."):
        return True
    if st is not None:
        attrs = getattr(st, "st_file_attributes", 0)
        if attrs & FILE_ATTRIBUTE_HIDDEN:
            return True
    return False


def _is_junction_safe(path: str) -> bool:
    isjunction = getattr(os.path, "isjunction", None)
    if isjunction is not None:
        try:
            return bool(isjunction(path))
        except OSError:
            return False
    return False


@dataclass(slots=True)
class FileEntry:
    path: str
    name: str
    ext: str
    parent: str
    root: str
    size: int
    mtime: float
    mtime_ns: int
    ctime: float
    category: str
    sha256: str | None = None

    def to_dict(self) -> dict[str, Any]:
        return {
            "path": self.path,
            "name": self.name,
            "ext": self.ext,
            "parent": self.parent,
            "root": self.root,
            "size": self.size,
            "mtime": self.mtime,
            "ctime": self.ctime,
            "category": self.category,
            "category_label": CATEGORY_LABELS.get(self.category, self.category),
        }


@dataclass
class ScanProgress:
    phase: str = "idle"  # idle, walking, hashing_partial, hashing_full, finalizing, done, cancelled, error
    files_scanned: int = 0
    bytes_scanned: int = 0
    dirs_scanned: int = 0
    errors_count: int = 0
    hash_candidates: int = 0
    hashed_files: int = 0
    stage_done: int = 0
    stage_total: int = 0
    hash_bytes_done: int = 0
    hash_bytes_total: int = 0
    hash_bytes_read: int = 0
    cache_hits: int = 0
    duplicates_found_groups: int = 0
    elapsed_sec: float = 0.0
    speed_bps: float = 0.0
    eta_sec: float | None = None
    current_path: str = ""
    current_file_size: int = 0

    def to_dict(self) -> dict[str, Any]:
        return {
            "phase": self.phase,
            "files_scanned": self.files_scanned,
            "bytes_scanned": self.bytes_scanned,
            "dirs_scanned": self.dirs_scanned,
            "errors_count": self.errors_count,
            "hash_candidates": self.hash_candidates,
            "hashed_files": self.hashed_files,
            "stage_done": self.stage_done,
            "stage_total": self.stage_total,
            "hash_bytes_done": self.hash_bytes_done,
            "hash_bytes_total": self.hash_bytes_total,
            "hash_bytes_read": self.hash_bytes_read,
            "cache_hits": self.cache_hits,
            "duplicates_found_groups": self.duplicates_found_groups,
            "elapsed_sec": round(self.elapsed_sec, 1),
            "speed_bps": round(self.speed_bps, 1),
            "eta_sec": round(self.eta_sec, 1) if self.eta_sec is not None else None,
            "current_path": self.current_path,
            "current_file_size": self.current_file_size,
        }


def compute_partial_hash(path: str, size: int) -> str:
    """Читает первые, средние и последние 64 КБ и возвращает blake2b-хеш."""
    h = hashlib.blake2b(digest_size=16)
    with open(path, "rb") as f:
        h.update(f.read(PARTIAL_CHUNK_SIZE))
        mid = max(0, (size - PARTIAL_CHUNK_SIZE) // 2)
        f.seek(mid)
        h.update(f.read(PARTIAL_CHUNK_SIZE))
        tail = max(0, size - PARTIAL_CHUNK_SIZE)
        f.seek(tail)
        h.update(f.read(PARTIAL_CHUNK_SIZE))
    return h.hexdigest()


def compute_full_sha256(
    path: str,
    cancel_event: threading.Event | None = None,
    on_chunk: Callable[[int], None] | None = None,
) -> str | None:
    """Вычисляет полный SHA-256 файла чанками по 1 МБ. Возвращает None при отмене."""
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while True:
            if cancel_event is not None and cancel_event.is_set():
                return None
            chunk = f.read(FULL_CHUNK_SIZE)
            if not chunk:
                break
            h.update(chunk)
            if on_chunk is not None:
                on_chunk(len(chunk))
    return h.hexdigest()


@dataclass
class ScanResult:
    scanned_at: float
    duration_sec: float
    roots: list[str]
    files: list[FileEntry] = field(default_factory=list)
    empty_dirs: list[str] = field(default_factory=list)
    errors: list[dict[str, str]] = field(default_factory=list)
    duplicates: list[dict[str, Any]] = field(default_factory=list)
    stale_days: int = 90
    cancelled: bool = False
    _cached_top_folders: list[dict[str, Any]] | None = field(default=None, repr=False)

    def _compute_folder_sizes(self) -> list[dict[str, Any]]:
        if self._cached_top_folders is not None:
            return self._cached_top_folders
        totals: dict[str, int] = defaultdict(int)
        counts: dict[str, int] = defaultdict(int)
        root_norms = {_norm_path(r) for r in self.roots}

        for entry in self.files:
            parent = entry.parent
            root_norm = _norm_path(entry.root)
            cur = parent
            while True:
                totals[cur] += entry.size
                counts[cur] += 1
                cur_norm = _norm_path(cur)
                if cur_norm == root_norm or cur_norm in root_norms:
                    break
                nxt = os.path.dirname(cur)
                if nxt == cur or not nxt:
                    break
                cur = nxt

        items = [
            {"path": path, "name": os.path.basename(path) or path, "size": size, "count": counts[path]}
            for path, size in totals.items()
        ]
        items.sort(key=lambda x: x["size"], reverse=True)
        self._cached_top_folders = items[:30]
        return self._cached_top_folders

    def _recompute_duplicates_from_files(self) -> None:
        by_hash: dict[str, list[FileEntry]] = defaultdict(list)
        for entry in self.files:
            if entry.sha256 and entry.size > 0:
                by_hash[entry.sha256].append(entry)

        groups: list[dict[str, Any]] = []
        for digest, entries in by_hash.items():
            if len(entries) < 2:
                continue
            entries.sort(key=lambda e: (e.mtime, e.path.lower()))
            file_size = entries[0].size
            wasted = file_size * (len(entries) - 1)
            groups.append({
                "hash": digest,
                "size": file_size,
                "count": len(entries),
                "wasted_bytes": wasted,
                "files": [
                    {
                        "path": e.path,
                        "name": e.name,
                        "parent": e.parent,
                        "root": e.root,
                        "mtime": e.mtime,
                        "size": e.size,
                        "category": e.category,
                        "category_label": CATEGORY_LABELS.get(e.category, e.category),
                    }
                    for e in entries
                ],
            })
        groups.sort(key=lambda g: g["wasted_bytes"], reverse=True)
        self.duplicates = groups

    def apply_mutation(
        self,
        deleted_paths: list[str] | set[str] | None = None,
        moved_map: dict[str, str] | None = None,
    ) -> None:
        """Обновляет результаты сканирования в памяти после удаления/перемещения/отката."""
        deleted_norm = {_norm_path(p) for p in (deleted_paths or ())}
        moved_norm = {
            _norm_path(src): os.path.normpath(dst)
            for src, dst in (moved_map or {}).items()
        }

        if not deleted_norm and not moved_norm:
            return

        new_files: list[FileEntry] = []
        for entry in self.files:
            p_norm = _norm_path(entry.path)
            if p_norm in deleted_norm:
                continue
            if p_norm in moved_norm:
                new_path = moved_norm[p_norm]
                new_name = os.path.basename(new_path)
                new_ext = os.path.splitext(new_name)[1].lower()
                entry.path = new_path
                entry.name = new_name
                entry.ext = new_ext
                entry.parent = os.path.dirname(new_path)
                entry.category = get_category(new_ext)
            new_files.append(entry)

        self.files = new_files
        self._cached_top_folders = None
        if deleted_norm:
            self.empty_dirs = [d for d in self.empty_dirs if _norm_path(d) not in deleted_norm]
        self._recompute_duplicates_from_files()

    def to_report_dict(self, stale_days: int | None = None) -> dict[str, Any]:
        days = stale_days if stale_days is not None else self.stale_days
        now = time.time()
        stale_cutoff = now - days * 86400

        total_bytes = 0
        empty_files_count = 0
        stale_files_count = 0
        stale_bytes = 0

        cat_bytes: dict[str, int] = defaultdict(int)
        cat_counts: dict[str, int] = defaultdict(int)

        buckets = [
            {"key": "lt7", "label": "< 7 дн.", "max_days": 7, "count": 0, "bytes": 0},
            {"key": "d7_30", "label": "7–30 дн.", "max_days": 30, "count": 0, "bytes": 0},
            {"key": "d30_90", "label": "30–90 дн.", "max_days": 90, "count": 0, "bytes": 0},
            {"key": "d90_365", "label": "90–365 дн.", "max_days": 365, "count": 0, "bytes": 0},
            {"key": "gt365", "label": "> 1 года", "max_days": None, "count": 0, "bytes": 0},
        ]

        for entry in self.files:
            total_bytes += entry.size
            cat_bytes[entry.category] += entry.size
            cat_counts[entry.category] += 1

            if entry.size == 0:
                empty_files_count += 1
            if entry.mtime <= stale_cutoff:
                stale_files_count += 1
                stale_bytes += entry.size

            age_days = max(0.0, (now - entry.mtime) / 86400.0)
            for b in buckets:
                if b["max_days"] is None or age_days < b["max_days"]:
                    b["count"] += 1
                    b["bytes"] += entry.size
                    break

        categories: list[dict[str, Any]] = []
        for cat_key, size in sorted(cat_bytes.items(), key=lambda x: x[1], reverse=True):
            categories.append({
                "key": cat_key,
                "label": CATEGORY_LABELS.get(cat_key, cat_key),
                "color": CATEGORY_COLORS.get(cat_key, "#94a3b8"),
                "bytes": size,
                "count": cat_counts[cat_key],
                "share": round((size / total_bytes) * 100, 1) if total_bytes > 0 else 0.0,
            })

        dup_wasted_bytes = sum(g["wasted_bytes"] for g in self.duplicates)
        dup_extra_files = sum(g["count"] - 1 for g in self.duplicates)

        top_files = [
            e.to_dict()
            for e in sorted(self.files, key=lambda x: x.size, reverse=True)[:25]
        ]
        top_folders = self._compute_folder_sizes()

        return {
            "scanned_at": self.scanned_at,
            "duration_sec": round(self.duration_sec, 2),
            "roots": self.roots,
            "cancelled": self.cancelled,
            "stale_days": days,
            "summary": {
                "total_files": len(self.files),
                "total_bytes": total_bytes,
                "duplicate_groups": len(self.duplicates),
                "duplicate_extra_files": dup_extra_files,
                "duplicate_wasted_bytes": dup_wasted_bytes,
                "stale_files_count": stale_files_count,
                "stale_bytes": stale_bytes,
                "empty_files_count": empty_files_count,
                "empty_dirs_count": len(self.empty_dirs),
                "errors_count": len(self.errors),
            },
            "categories": categories,
            "age_buckets": [
                {"key": b["key"], "label": b["label"], "count": b["count"], "bytes": b["bytes"]}
                for b in buckets
            ],
            "top_folders": top_folders,
            "top_files": top_files,
            "duplicates": self.duplicates[:MAX_REPORT_DUPLICATE_GROUPS],
            "duplicates_truncated": len(self.duplicates) > MAX_REPORT_DUPLICATE_GROUPS,
            "empty_dirs": self.empty_dirs[:100],
            "errors": self.errors,
        }

    def query_files(
        self,
        q: str = "",
        root: str = "",
        category: str = "",
        min_size: int = 0,
        min_age_days: int = 0,
        empty_only: bool = False,
        sort_by: str = "size",
        sort_dir: str = "desc",
        page: int = 1,
        page_size: int = 50,
    ) -> dict[str, Any]:
        q_low = q.strip().lower()
        root_norm = _norm_path(root) if root.strip() else ""
        cat_clean = category.strip().lower()
        now = time.time()
        age_cutoff = (now - min_age_days * 86400) if min_age_days > 0 else None

        filtered: list[FileEntry] = []
        for entry in self.files:
            if q_low and q_low not in entry.name.lower() and q_low not in entry.path.lower():
                continue
            if root_norm and _norm_path(entry.root) != root_norm:
                continue
            if cat_clean and entry.category != cat_clean:
                continue
            if empty_only:
                if entry.size != 0:
                    continue
            elif min_size > 0 and entry.size < min_size:
                continue
            if age_cutoff is not None and entry.mtime > age_cutoff:
                continue
            filtered.append(entry)

        reverse = sort_dir.lower() != "asc"
        if sort_by == "name":
            filtered.sort(key=lambda e: e.name.lower(), reverse=reverse)
        elif sort_by == "mtime":
            filtered.sort(key=lambda e: e.mtime, reverse=reverse)
        elif sort_by == "category":
            filtered.sort(key=lambda e: (e.category, e.name.lower()), reverse=reverse)
        elif sort_by == "path":
            filtered.sort(key=lambda e: e.path.lower(), reverse=reverse)
        else:
            filtered.sort(key=lambda e: e.size, reverse=reverse)

        total = len(filtered)
        page_size = max(10, min(500, int(page_size)))
        total_pages = max(1, (total + page_size - 1) // page_size)
        page = max(1, min(total_pages, int(page)))
        start = (page - 1) * page_size
        end = start + page_size

        return {
            "total": total,
            "total_bytes": sum(e.size for e in filtered),
            "page": page,
            "page_size": page_size,
            "total_pages": total_pages,
            "items": [e.to_dict() for e in filtered[start:end]],
        }


def scan_roots(
    roots: list[str],
    store: StateStore | None = None,
    ignore_names: set[str] | list[str] | None = None,
    ignore_hidden: bool = True,
    stale_days: int = 90,
    skip_windows_dir: bool = True,
    find_duplicates: bool = True,
    min_dup_size: int = 0,
    cancel_event: threading.Event | None = None,
    progress_callback: Callable[[ScanProgress], None] | None = None,
) -> ScanResult:
    """Сканирует указанные папки или диски и (опционально) выполняет поиск дубликатов."""
    started = time.time()
    progress = ScanProgress(phase="walking")
    ignore_set = {
        name.lower() for name in (ignore_names if ignore_names is not None else DEFAULT_IGNORE_NAMES)
    }

    sys_root_norm = _norm_path(os.environ.get("SystemRoot") or r"C:\Windows")

    normalized_roots: list[str] = []
    seen_roots: set[str] = set()
    for r in roots:
        if not r or not str(r).strip():
            continue
        abs_r = normalize_root_path(str(r))
        norm_r = os.path.normcase(abs_r)
        if norm_r not in seen_roots:
            seen_roots.add(norm_r)
            normalized_roots.append(abs_r)

    files: list[FileEntry] = []
    seen_files: set[str] = set()
    empty_dirs: list[str] = []
    errors: list[dict[str, str]] = []
    last_emit = 0.0

    def emit(force: bool = False) -> None:
        nonlocal last_emit
        if progress_callback is None:
            return
        now = time.monotonic()
        if force or (now - last_emit) >= 0.12:
            last_emit = now
            progress.elapsed_sec = max(0.0, time.time() - started)
            progress_callback(ScanProgress(**progress.to_dict()))

    def log_error(path: str, exc: Exception) -> None:
        progress.errors_count += 1
        if len(errors) < MAX_ERRORS_LOGGED:
            errors.append({"path": path, "error": str(exc)})

    emit(force=True)

    # Этап 1: быстрый итеративный обход через os.scandir
    for root in normalized_roots:
        if cancel_event is not None and cancel_event.is_set():
            break
        if not os.path.exists(root):
            log_error(root, FileNotFoundError("Папка или диск не найдены"))
            continue
        if not os.path.isdir(root):
            log_error(root, NotADirectoryError("Указанный путь не является папкой"))
            continue

        root_is_drive = os.path.dirname(root) == root
        stack: list[str] = [root]
        while stack:
            if cancel_event is not None and cancel_event.is_set():
                break
            current_dir = stack.pop()
            progress.dirs_scanned += 1
            progress.current_path = current_dir
            has_visible_child = False
            at_drive_root = root_is_drive and (_norm_path(current_dir) == _norm_path(root))

            try:
                with os.scandir(current_dir) as it:
                    for entry in it:
                        if cancel_event is not None and cancel_event.is_set():
                            break
                        name = entry.name
                        name_low = name.lower()

                        if name_low in ignore_set:
                            has_visible_child = True
                            continue

                        if skip_windows_dir and at_drive_root and name_low in WINDOWS_SYSTEM_ROOT_DIRS:
                            has_visible_child = True
                            continue

                        try:
                            if entry.is_symlink() or _is_junction_safe(entry.path):
                                continue
                            is_dir = entry.is_dir(follow_symlinks=False)
                            if is_dir and skip_windows_dir and _norm_path(entry.path) == sys_root_norm:
                                has_visible_child = True
                                continue
                            st = entry.stat(follow_symlinks=False)
                        except OSError as exc:
                            log_error(entry.path, exc)
                            continue

                        if ignore_hidden and _is_hidden_entry(name, st):
                            has_visible_child = True
                            continue

                        has_visible_child = True
                        if is_dir:
                            stack.append(entry.path)
                        elif stat.S_ISREG(st.st_mode):
                            full_path = os.path.normpath(entry.path)
                            p_norm = os.path.normcase(full_path)
                            if p_norm in seen_files:
                                continue
                            seen_files.add(p_norm)

                            ext = os.path.splitext(name)[1].lower()
                            fe = FileEntry(
                                path=full_path,
                                name=name,
                                ext=ext,
                                parent=os.path.normpath(current_dir),
                                root=root,
                                size=int(st.st_size),
                                mtime=float(st.st_mtime),
                                mtime_ns=int(st.st_mtime_ns),
                                ctime=float(st.st_ctime),
                                category=get_category(ext),
                            )
                            files.append(fe)
                            progress.files_scanned += 1
                            progress.bytes_scanned += fe.size
                            emit()
            except OSError as exc:
                log_error(current_dir, exc)
                continue

            if not has_visible_child and _norm_path(current_dir) != _norm_path(root):
                empty_dirs.append(os.path.normpath(current_dir))

    cancelled = cancel_event is not None and cancel_event.is_set()

    # Этап 2: двухэтапное хеширование дубликатов
    duplicates: list[dict[str, Any]] = []
    min_size_threshold = max(1, int(min_dup_size))
    if not cancelled and find_duplicates:
        by_size: dict[int, list[FileEntry]] = defaultdict(list)
        for fe in files:
            if fe.size >= min_size_threshold:
                by_size[fe.size].append(fe)

        size_candidates: list[FileEntry] = []
        for group in by_size.values():
            if len(group) >= 2:
                size_candidates.extend(group)

        cached: dict[str, tuple[str | None, str | None]] = {}
        if store is not None and size_candidates:
            cached = store.get_cached_hashes(
                [(fe.path, fe.size, fe.mtime_ns) for fe in size_candidates]
            )

        cache_updates: dict[str, tuple[str, int, int, str | None, str | None]] = {}

        # Стадия 2a: быстрая фильтрация частичным хешем для файлов > 192 КБ
        partial_groups: dict[tuple[int, str], list[FileEntry]] = defaultdict(list)
        small_candidates: list[FileEntry] = []
        large_candidates: list[FileEntry] = []

        for fe in size_candidates:
            if fe.size <= PARTIAL_THRESHOLD:
                small_candidates.append(fe)
            else:
                large_candidates.append(fe)

        if large_candidates:
            partial_started = time.monotonic()
            progress.phase = "hashing_partial"
            progress.stage_done = 0
            progress.stage_total = len(large_candidates)
            progress.hash_candidates = len(large_candidates)
            progress.hashed_files = 0
            progress.cache_hits = 0
            progress.speed_bps = 0.0
            progress.eta_sec = None
            progress.current_file_size = 0
            emit(force=True)

            disk_checked = 0
            disk_to_check = sum(
                1 for fe in large_candidates
                if not cached.get(fe.path, (None, None))[0]
                and not cached.get(fe.path, (None, None))[1]
            )

            for fe in large_candidates:
                if cancel_event is not None and cancel_event.is_set():
                    cancelled = True
                    break

                cached_partial, cached_full = cached.get(fe.path, (None, None))
                if cached_full:
                    fe.sha256 = cached_full
                    progress.cache_hits += 1
                    partial_groups[(fe.size, cached_partial or f"full:{cached_full}")].append(fe)
                elif cached_partial:
                    progress.cache_hits += 1
                    partial_groups[(fe.size, cached_partial)].append(fe)
                else:
                    progress.current_path = fe.path
                    progress.current_file_size = fe.size
                    try:
                        p_hash = compute_partial_hash(fe.path, fe.size)
                        cache_updates[fe.path] = (fe.path, fe.size, fe.mtime_ns, p_hash, None)
                        partial_groups[(fe.size, p_hash)].append(fe)
                    except OSError as exc:
                        log_error(fe.path, exc)
                    disk_checked += 1
                    stage_elapsed = time.monotonic() - partial_started
                    if stage_elapsed >= 0.25 and disk_checked > 0:
                        rate = disk_checked / stage_elapsed
                        rem = max(0, disk_to_check - disk_checked)
                        progress.eta_sec = rem / rate if rate > 0 else None

                progress.stage_done += 1
                progress.hashed_files = progress.stage_done
                emit()
            emit(force=True)

        # Стадия 2b: полная сверка SHA-256 только для совпавших кандидатов
        if not cancelled:
            full_candidates: list[FileEntry] = list(small_candidates)
            for group in partial_groups.values():
                if len(group) >= 2:
                    full_candidates.extend(group)

            if full_candidates:
                full_started = time.monotonic()
                total_full_bytes = sum(fe.size for fe in full_candidates)
                bytes_to_read_total = sum(
                    fe.size for fe in full_candidates
                    if fe.sha256 is None and not cached.get(fe.path, (None, None))[1]
                )

                progress.phase = "hashing_full"
                progress.stage_done = 0
                progress.stage_total = len(full_candidates)
                progress.hash_candidates = len(full_candidates)
                progress.hashed_files = 0
                progress.hash_bytes_done = 0
                progress.hash_bytes_total = total_full_bytes
                progress.hash_bytes_read = 0
                progress.cache_hits = 0
                progress.duplicates_found_groups = 0
                progress.speed_bps = 0.0
                progress.eta_sec = None
                progress.current_file_size = 0
                emit(force=True)

                live_hash_counts: dict[str, int] = defaultdict(int)

                def _on_chunk(chunk_len: int) -> None:
                    progress.hash_bytes_done += chunk_len
                    progress.hash_bytes_read += chunk_len
                    stage_elapsed = time.monotonic() - full_started
                    if stage_elapsed >= 0.25 and progress.hash_bytes_read > 0:
                        bps = progress.hash_bytes_read / stage_elapsed
                        progress.speed_bps = bps
                        rem_bytes = max(0, bytes_to_read_total - progress.hash_bytes_read)
                        progress.eta_sec = rem_bytes / bps if bps > 0 else None
                    emit()

                for fe in full_candidates:
                    if cancel_event is not None and cancel_event.is_set():
                        cancelled = True
                        break

                    if fe.sha256 is not None:
                        progress.cache_hits += 1
                        progress.hash_bytes_done += fe.size
                    else:
                        cached_partial, cached_full = cached.get(fe.path, (None, None))
                        if cached_full:
                            fe.sha256 = cached_full
                            progress.cache_hits += 1
                            progress.hash_bytes_done += fe.size
                        else:
                            progress.current_path = fe.path
                            progress.current_file_size = fe.size
                            emit()
                            before_read = progress.hash_bytes_done
                            try:
                                digest = compute_full_sha256(
                                    fe.path,
                                    cancel_event=cancel_event,
                                    on_chunk=_on_chunk,
                                )
                            except OSError as exc:
                                log_error(fe.path, exc)
                                progress.hash_bytes_done = max(
                                    progress.hash_bytes_done, before_read + fe.size
                                )
                                progress.stage_done += 1
                                progress.hashed_files = progress.stage_done
                                emit()
                                continue
                            if digest is None:
                                cancelled = True
                                break
                            fe.sha256 = digest
                            prev = cache_updates.get(fe.path)
                            p_hash = prev[3] if prev else cached_partial
                            cache_updates[fe.path] = (
                                fe.path,
                                fe.size,
                                fe.mtime_ns,
                                p_hash,
                                digest,
                            )

                    if fe.sha256:
                        live_hash_counts[fe.sha256] += 1
                        if live_hash_counts[fe.sha256] == 2:
                            progress.duplicates_found_groups += 1

                    progress.stage_done += 1
                    progress.hashed_files = progress.stage_done
                    emit()
                emit(force=True)

        if store is not None and cache_updates:
            progress.phase = "finalizing"
            progress.current_path = "Сохранение кэша хешей…"
            progress.current_file_size = 0
            emit(force=True)
            try:
                store.put_cached_hashes(list(cache_updates.values()))
            except Exception as exc:
                log_error(str(store.db_path), exc)

    if not cancelled:
        progress.phase = "finalizing"
        progress.current_path = "Формирование сводки…"
        progress.current_file_size = 0
        emit(force=True)

    duration = time.time() - started
    result = ScanResult(
        scanned_at=time.time(),
        duration_sec=duration,
        roots=normalized_roots,
        files=files,
        empty_dirs=empty_dirs,
        errors=errors,
        duplicates=duplicates,
        stale_days=stale_days,
        cancelled=cancelled,
    )
    if not cancelled:
        result._recompute_duplicates_from_files()

    progress.phase = "cancelled" if cancelled else "done"
    progress.current_path = ""
    progress.current_file_size = 0
    progress.eta_sec = 0.0
    emit(force=True)
    return result
