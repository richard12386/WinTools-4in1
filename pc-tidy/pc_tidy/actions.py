"""Файловые операции: удаление (Корзина / навсегда), переименование, перемещение, откат и Проводник."""

from __future__ import annotations

import ctypes
import os
import shutil
import struct
import subprocess
from ctypes import wintypes
from pathlib import Path
from typing import Any

from .config import is_protected_path
from .organizer import resolve_collision
from .storage import StateStore

FO_DELETE = 3
FOF_SILENT = 0x0004
FOF_NOCONFIRMATION = 0x0010
FOF_ALLOWUNDO = 0x0040
FOF_NOERRORUI = 0x0400

INVALID_WINDOWS_CHARS = set('<>:"/\\|?*')


class _SHFILEOPSTRUCTW_Base(ctypes.Structure):
    _fields_ = [
        ("hwnd", wintypes.HWND),
        ("wFunc", wintypes.UINT),
        ("pFrom", ctypes.c_void_p),
        ("pTo", ctypes.c_void_p),
        ("fFlags", wintypes.WORD),
        ("fAnyOperationsAborted", wintypes.BOOL),
        ("hNameMappings", ctypes.c_void_p),
        ("lpszProgressTitle", wintypes.LPCWSTR),
    ]


# CRITICAL: В ShellAPI.h упаковка 1 байт используется ТОЛЬКО на 32-bit Windows.
# На 64-bit Windows применяется стандартное выравнивание!
if struct.calcsize("P") == 4:
    class SHFILEOPSTRUCTW(ctypes.Structure):
        _pack_ = 1
        _fields_ = _SHFILEOPSTRUCTW_Base._fields_
else:
    SHFILEOPSTRUCTW = _SHFILEOPSTRUCTW_Base


def send_to_recycle_bin(path: Path | str) -> None:
    """Отправляет файл или папку в Корзину Windows через SHFileOperationW."""
    if os.name != "nt":
        raise OSError("Отправка в Корзину через SHFileOperationW поддерживается только на Windows.")

    norm = os.path.normpath(os.path.abspath(str(path)))
    if not os.path.exists(norm):
        raise FileNotFoundError(f"Путь не найден: {norm}")

    buf = ctypes.create_unicode_buffer(norm + "\0\0")
    op = SHFILEOPSTRUCTW()
    op.hwnd = None
    op.wFunc = FO_DELETE
    op.pFrom = ctypes.addressof(buf)
    op.pTo = None
    op.fFlags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI
    op.fAnyOperationsAborted = False
    op.hNameMappings = None
    op.lpszProgressTitle = None

    shell32 = ctypes.windll.shell32
    shell32.SHFileOperationW.argtypes = [ctypes.POINTER(SHFILEOPSTRUCTW)]
    shell32.SHFileOperationW.restype = ctypes.c_int

    rc = shell32.SHFileOperationW(ctypes.byref(op))
    if rc != 0:
        raise OSError(rc, f"SHFileOperationW завершился с кодом {rc} для {norm}")
    if op.fAnyOperationsAborted:
        raise OSError(f"Операция удаления в Корзину была прервана: {norm}")


def _get_path_size(path: Path) -> int:
    try:
        if path.is_file() or path.is_symlink():
            return int(path.stat().st_size)
        total = 0
        for root, _dirs, files in os.walk(path):
            for fname in files:
                try:
                    total += os.path.getsize(os.path.join(root, fname))
                except OSError:
                    pass
        return total
    except OSError:
        return 0


def delete_paths(
    paths: list[str],
    mode: str,
    store: StateStore,
) -> dict[str, Any]:
    """Удаляет указанные файлы/папки в Корзину ('recycle') или навсегда ('permanent')."""
    if mode not in {"recycle", "permanent"}:
        raise ValueError("Режим удаления должен быть 'recycle' или 'permanent'.")

    unique_paths: list[Path] = []
    seen: set[str] = set()
    for p in paths:
        if not p or not str(p).strip():
            continue
        abs_p = Path(os.path.normpath(os.path.abspath(str(p).strip())))
        key = os.path.normcase(str(abs_p))
        if key not in seen:
            seen.add(key)
            unique_paths.append(abs_p)

    if not unique_paths:
        raise ValueError("Не указаны пути для удаления.")

    deleted: list[str] = []
    failed: list[dict[str, str]] = []
    freed_bytes = 0
    batch_items: list[dict[str, Any]] = []

    action_label = "в Корзину" if mode == "recycle" else "навсегда"
    batch_id = store.create_batch(
        action=f"delete_{mode}",
        summary=f"Удаление ({action_label}): {len(unique_paths)} шт.",
        undoable=False,
    )

    for path in unique_paths:
        protected, reason = is_protected_path(path)
        if protected:
            failed.append({"path": str(path), "error": reason})
            batch_items.append({
                "op_type": f"delete_{mode}",
                "src_path": str(path),
                "dst_path": None,
                "size": 0,
                "status": "failed",
                "error": reason,
            })
            continue

        if not path.exists() and not path.is_symlink():
            err = "Файл или папка не найдены."
            failed.append({"path": str(path), "error": err})
            batch_items.append({
                "op_type": f"delete_{mode}",
                "src_path": str(path),
                "dst_path": None,
                "size": 0,
                "status": "failed",
                "error": err,
            })
            continue

        size = _get_path_size(path)
        try:
            if mode == "recycle":
                send_to_recycle_bin(path)
            else:
                if path.is_dir() and not path.is_symlink():
                    shutil.rmtree(path)
                else:
                    os.remove(path)
            deleted.append(str(path))
            freed_bytes += size
            batch_items.append({
                "op_type": f"delete_{mode}",
                "src_path": str(path),
                "dst_path": None,
                "size": size,
                "status": "done",
                "error": None,
            })
        except Exception as exc:
            err = str(exc)
            failed.append({"path": str(path), "error": err})
            batch_items.append({
                "op_type": f"delete_{mode}",
                "src_path": str(path),
                "dst_path": None,
                "size": size,
                "status": "failed",
                "error": err,
            })

    store.add_batch_items(batch_id, batch_items)
    if failed and not deleted:
        store.update_batch_status(batch_id, "failed")
    elif failed:
        store.update_batch_status(batch_id, "partial")

    return {
        "batch_id": batch_id,
        "mode": mode,
        "deleted": deleted,
        "failed": failed,
        "freed_bytes": freed_bytes,
    }


def _validate_filename(new_name: str) -> str:
    cleaned = new_name.strip()
    if not cleaned:
        raise ValueError("Новое имя не может быть пустым.")
    if cleaned in {".", ".."} or ".." in cleaned and (os.sep in cleaned or "/" in cleaned):
        raise ValueError("Недопустимое имя файла.")
    if any(ch in INVALID_WINDOWS_CHARS for ch in cleaned):
        raise ValueError('Имя содержит запрещённые символы Windows (< > : " / \\ | ? *).')
    if cleaned.endswith(".") or cleaned.endswith(" "):
        raise ValueError("Имя не должно заканчиваться точкой или пробелом.")
    return cleaned


def rename_path(path: str, new_name: str, store: StateStore) -> dict[str, Any]:
    """Переименовывает файл или папку и записывает откатываемый пакет."""
    clean_name = _validate_filename(new_name)
    src = Path(os.path.normpath(os.path.abspath(str(path))))

    protected, reason = is_protected_path(src)
    if protected:
        raise ValueError(reason)
    if not src.exists():
        raise FileNotFoundError(f"Путь не найден: {src}")

    dst = src.parent / clean_name
    prot_dst, reason_dst = is_protected_path(dst)
    if prot_dst:
        raise ValueError(reason_dst)

    same_case_insensitive = (
        os.path.normcase(str(src)) == os.path.normcase(str(dst))
    )
    if dst.exists() and not same_case_insensitive:
        raise FileExistsError(f"Файл с именем «{clean_name}» уже существует.")

    if str(src) == str(dst):
        return {"batch_id": None, "src": str(src), "dst": str(dst)}

    size = _get_path_size(src)
    src.rename(dst)

    batch_id = store.create_batch(
        action="rename",
        summary=f"Переименование: {src.name} → {dst.name}",
        undoable=True,
    )
    store.add_batch_items(
        batch_id,
        [
            {
                "op_type": "rename",
                "src_path": str(src),
                "dst_path": str(dst),
                "size": size,
                "status": "done",
                "error": None,
            }
        ],
    )
    return {"batch_id": batch_id, "src": str(src), "dst": str(dst), "size": size}


def move_paths(
    paths: list[str],
    destination_dir: str,
    store: StateStore,
    resolve_collisions: bool = True,
) -> dict[str, Any]:
    """Перемещает выбранные файлы/папки в указанную директорию."""
    if not destination_dir or not destination_dir.strip():
        raise ValueError("Не указана папка назначения.")

    dst_dir = Path(os.path.normpath(os.path.abspath(destination_dir.strip())))
    prot_dir, reason_dir = is_protected_path(dst_dir)
    if prot_dir:
        raise ValueError(f"Папка назначения защищена: {reason_dir}")

    unique_srcs: list[Path] = []
    seen: set[str] = set()
    for p in paths:
        if not p or not str(p).strip():
            continue
        sp = Path(os.path.normpath(os.path.abspath(str(p).strip())))
        key = os.path.normcase(str(sp))
        if key not in seen:
            seen.add(key)
            unique_srcs.append(sp)

    if not unique_srcs:
        raise ValueError("Не указаны файлы для перемещения.")

    dst_dir.mkdir(parents=True, exist_ok=True)
    batch_id = store.create_batch(
        action="move",
        summary=f"Перемещение: {len(unique_srcs)} шт. → {dst_dir.name or dst_dir}",
        undoable=True,
    )

    moved: list[dict[str, Any]] = []
    moved_map: dict[str, str] = {}
    failed: list[dict[str, str]] = []
    batch_items: list[dict[str, Any]] = []
    reserved: set[str] = set()

    for src in unique_srcs:
        protected, reason = is_protected_path(src)
        if protected:
            failed.append({"path": str(src), "error": reason})
            batch_items.append({
                "op_type": "move",
                "src_path": str(src),
                "dst_path": None,
                "size": 0,
                "status": "failed",
                "error": reason,
            })
            continue
        if not src.exists():
            err = "Файл или папка не найдены."
            failed.append({"path": str(src), "error": err})
            batch_items.append({
                "op_type": "move",
                "src_path": str(src),
                "dst_path": None,
                "size": 0,
                "status": "failed",
                "error": err,
            })
            continue

        desired = dst_dir / src.name
        if os.path.normcase(str(src)) == os.path.normcase(str(desired)):
            continue

        if resolve_collisions:
            final_dst, _ = resolve_collision(desired, reserved)
        else:
            if desired.exists():
                err = f"Файл уже существует: {desired}"
                failed.append({"path": str(src), "error": err})
                batch_items.append({
                    "op_type": "move",
                    "src_path": str(src),
                    "dst_path": str(desired),
                    "size": _get_path_size(src),
                    "status": "failed",
                    "error": err,
                })
                continue
            final_dst = desired

        size = _get_path_size(src)
        try:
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
            failed.append({"path": str(src), "error": err})
            batch_items.append({
                "op_type": "move",
                "src_path": str(src),
                "dst_path": str(final_dst),
                "size": size,
                "status": "failed",
                "error": err,
            })

    store.add_batch_items(batch_id, batch_items)
    if failed and not moved:
        store.update_batch_status(batch_id, "failed")
    elif failed:
        store.update_batch_status(batch_id, "partial")

    return {
        "batch_id": batch_id,
        "moved": moved,
        "moved_map": moved_map,
        "failed": failed,
    }


def undo_batch(batch_id: int, store: StateStore) -> dict[str, Any]:
    """Откатывает пакет операций (sort/move/rename) в обратном порядке."""
    batch = store.get_batch(batch_id)
    if batch is None:
        raise ValueError(f"Операция #{batch_id} не найдена.")
    if not batch["undoable"]:
        raise ValueError("Эту операцию нельзя откатить (удаление необратимо).")
    if batch["status"] == "reverted":
        raise ValueError("Эта операция уже была откачена.")

    reverted: list[dict[str, str]] = []
    moved_map: dict[str, str] = {}
    failed: list[dict[str, str]] = []
    maybe_empty_dirs: set[str] = set()

    done_items = [
        it for it in batch["items"]
        if it["status"] == "done" and it["dst_path"]
    ]

    for item in reversed(done_items):
        orig_src = Path(os.path.normpath(os.path.abspath(item["src_path"])))
        cur_dst = Path(os.path.normpath(os.path.abspath(item["dst_path"])))

        if not cur_dst.exists():
            failed.append({
                "src": str(cur_dst),
                "dst": str(orig_src),
                "error": "Файл больше не находится по целевому пути.",
            })
            continue

        same_ci = os.path.normcase(str(orig_src)) == os.path.normcase(str(cur_dst))
        if orig_src.exists() and not same_ci:
            failed.append({
                "src": str(cur_dst),
                "dst": str(orig_src),
                "error": "Исходный путь уже занят другим файлом.",
            })
            continue

        try:
            orig_src.parent.mkdir(parents=True, exist_ok=True)
            maybe_empty_dirs.add(str(cur_dst.parent))
            shutil.move(str(cur_dst), str(orig_src))
            reverted.append({"from": str(cur_dst), "to": str(orig_src)})
            moved_map[str(cur_dst)] = str(orig_src)
        except Exception as exc:
            failed.append({
                "src": str(cur_dst),
                "dst": str(orig_src),
                "error": str(exc),
            })

    # Пытаемся удалить опустевшие подпапки, созданные сортировкой
    removed_dirs: list[str] = []
    for d in sorted(maybe_empty_dirs, key=lambda p: len(Path(p).parts), reverse=True):
        cur = Path(d)
        for _ in range(3):
            protected, _ = is_protected_path(cur)
            if protected or not cur.exists() or not cur.is_dir():
                break
            try:
                if any(cur.iterdir()):
                    break
                cur.rmdir()
                removed_dirs.append(str(cur))
                cur = cur.parent
            except OSError:
                break

    if failed and reverted:
        store.update_batch_status(batch_id, "partial_revert")
    elif not failed:
        store.update_batch_status(batch_id, "reverted")

    return {
        "batch_id": batch_id,
        "reverted": reverted,
        "moved_map": moved_map,
        "failed": failed,
        "removed_dirs": removed_dirs,
    }


def reveal_in_explorer(path: str) -> None:
    """Открывает папку в Проводнике Windows и выделяет указанный файл."""
    norm = os.path.normpath(os.path.abspath(str(path)))
    if not os.path.exists(norm):
        raise FileNotFoundError(f"Путь не найден: {norm}")
    if os.path.isdir(norm):
        subprocess.Popen(["explorer.exe", norm], shell=False)
    else:
        subprocess.Popen(["explorer.exe", "/select,", norm], shell=False)
