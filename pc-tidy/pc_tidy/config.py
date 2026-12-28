"""Конфигурация, категории файлов, правила игнорирования и защита системных путей."""

from __future__ import annotations

import ctypes
import json
import os
import shutil
from pathlib import Path
from typing import Any

PROJECT_ROOT = Path(__file__).resolve().parent.parent

CATEGORY_DEFINITIONS: list[tuple[str, str, str, tuple[str, ...]]] = [
    (
        "images",
        "Изображения",
        "Изображения",
        (
            ".jpg", ".jpeg", ".png", ".gif", ".webp", ".bmp", ".svg",
            ".ico", ".tif", ".tiff", ".heic", ".avif", ".raw", ".cr2", ".nef",
        ),
    ),
    (
        "video",
        "Видео",
        "Видео",
        (
            ".mp4", ".mkv", ".avi", ".mov", ".wmv", ".webm",
            ".flv", ".m4v", ".mpg", ".mpeg",
        ),
    ),
    (
        "audio",
        "Аудио",
        "Аудио",
        (
            ".mp3", ".wav", ".flac", ".aac", ".ogg",
            ".m4a", ".wma", ".opus", ".mid",
        ),
    ),
    (
        "documents",
        "Документы",
        "Документы",
        (
            ".pdf", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx",
            ".txt", ".rtf", ".odt", ".ods", ".odp", ".csv", ".md",
            ".epub", ".djvu", ".fb2",
        ),
    ),
    (
        "archives",
        "Архивы",
        "Архивы",
        (
            ".zip", ".rar", ".7z", ".tar", ".gz", ".bz2",
            ".xz", ".tgz", ".iso", ".cab",
        ),
    ),
    (
        "installers",
        "Установщики и программы",
        "Установщики",
        (
            ".exe", ".msi", ".msix", ".appx", ".bat", ".cmd",
            ".ps1", ".apk", ".dmg", ".deb",
        ),
    ),
    (
        "code",
        "Код и данные",
        "Код",
        (
            ".py", ".js", ".ts", ".jsx", ".tsx", ".html", ".css", ".scss",
            ".json", ".yaml", ".yml", ".toml", ".xml", ".sql", ".sh",
            ".c", ".cpp", ".h", ".cs", ".java", ".go", ".rs", ".php",
            ".rb", ".lua", ".ini", ".env", ".log", ".db", ".sqlite",
        ),
    ),
    (
        "design",
        "Дизайн и 3D",
        "Дизайн",
        (
            ".psd", ".ai", ".fig", ".xd", ".sketch", ".blend", ".fbx",
            ".obj", ".stl", ".glb", ".gltf", ".ttf", ".otf", ".woff", ".woff2",
        ),
    ),
    (
        "other",
        "Другое",
        "Другое",
        (),
    ),
]

CATEGORY_LABELS: dict[str, str] = {
    key: label for key, label, _folder, _exts in CATEGORY_DEFINITIONS
}

CATEGORY_FOLDERS: dict[str, str] = {
    key: folder for key, _label, folder, _exts in CATEGORY_DEFINITIONS
}

CATEGORY_COLORS: dict[str, str] = {
    "images": "#38bdf8",
    "video": "#a78bfa",
    "audio": "#f472b6",
    "documents": "#34d399",
    "archives": "#fbbf24",
    "installers": "#fb7185",
    "code": "#60a5fa",
    "design": "#c084fc",
    "other": "#94a3b8",
}

CATEGORY_MAP: dict[str, str] = {}
for _key, _label, _folder, _exts in CATEGORY_DEFINITIONS:
    for _ext in _exts:
        CATEGORY_MAP[_ext.lower()] = _key

DEFAULT_IGNORE_NAMES: set[str] = {
    "desktop.ini",
    "thumbs.db",
    ".ds_store",
    "$recycle.bin",
    "system volume information",
    "config.msi",
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
    "dumpstack.log.tmp",
    ".git",
    "node_modules",
    "__pycache__",
    ".venv",
    "venv",
}

WINDOWS_SYSTEM_ROOT_DIRS: set[str] = {
    "windows.old",
    "$windows.~bt",
    "$windows.~ws",
    "$winreagent",
    "$sysreset",
    "recovery",
}

DRIVE_TYPE_MAP: dict[int, tuple[str, str]] = {
    2: ("removable", "Съёмный диск"),
    3: ("fixed", "Локальный диск"),
    4: ("remote", "Сетевой диск"),
    5: ("cdrom", "Оптический привод"),
    6: ("ramdisk", "RAM-диск"),
}

PRESET_FOLDER_SPECS: list[tuple[str, str]] = [
    ("Downloads", "Загрузки (Downloads)"),
    ("Desktop", "Рабочий стол (Desktop)"),
    ("Documents", "Документы (Documents)"),
    ("Pictures", "Изображения (Pictures)"),
    ("Videos", "Видео (Videos)"),
    ("Music", "Музыка (Music)"),
]


def get_category(ext: str) -> str:
    """Возвращает идентификатор категории по расширению файла."""
    if not ext:
        return "other"
    normalized = ext.lower() if ext.startswith(".") else f".{ext.lower()}"
    return CATEGORY_MAP.get(normalized, "other")


def get_data_dir() -> Path:
    """Возвращает и создаёт папку хранения данных PC Tidy."""
    override = os.environ.get("PC_TIDY_DATA_DIR")
    if override:
        data_dir = Path(override).expanduser()
        data_dir.mkdir(parents=True, exist_ok=True)
        return data_dir

    data_dir = PROJECT_ROOT / ".pc-tidy"
    try:
        data_dir.mkdir(parents=True, exist_ok=True)
        probe = data_dir / ".write_probe"
        probe.write_text("", encoding="utf-8")
        probe.unlink(missing_ok=True)
        return data_dir
    except OSError:
        local_app = os.environ.get("LOCALAPPDATA")
        fallback = (
            Path(local_app) / "PC-Tidy" / "data"
            if local_app
            else Path.home() / ".pc-tidy"
        )
        fallback.mkdir(parents=True, exist_ok=True)
        return fallback


def get_config_path() -> Path:
    return get_data_dir() / "config.json"


def get_default_roots() -> list[str]:
    home = Path.home()
    return [
        str(home / "Downloads"),
        str(home / "Desktop"),
        str(home / "Documents"),
    ]


def get_quick_preset_roots() -> list[dict[str, Any]]:
    home = Path.home()
    presets: list[dict[str, Any]] = []
    for folder_name, label in PRESET_FOLDER_SPECS:
        p = home / folder_name
        presets.append({
            "name": folder_name,
            "label": label,
            "path": str(p),
            "exists": p.exists() and p.is_dir(),
        })
    return presets


def list_drives() -> list[dict[str, Any]]:
    """Возвращает список доступных дисков Windows с меткой тома и объёмом."""
    drives: list[dict[str, Any]] = []
    if os.name != "nt":
        usage = shutil.disk_usage("/")
        used_pct = round((usage.used / usage.total) * 100, 1) if usage.total else 0.0
        return [{
            "path": "/",
            "letter": "/",
            "label": "Корень",
            "drive_type": "fixed",
            "type_label": "Локальный диск",
            "total_bytes": int(usage.total),
            "used_bytes": int(usage.used),
            "free_bytes": int(usage.free),
            "used_pct": used_pct,
        }]

    kernel32 = ctypes.windll.kernel32
    kernel32.GetLogicalDrives.argtypes = []
    kernel32.GetLogicalDrives.restype = ctypes.c_uint32
    kernel32.GetDriveTypeW.argtypes = [ctypes.c_wchar_p]
    kernel32.GetDriveTypeW.restype = ctypes.c_uint32
    kernel32.GetVolumeInformationW.argtypes = [
        ctypes.c_wchar_p,
        ctypes.c_wchar_p,
        ctypes.c_uint32,
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_wchar_p,
        ctypes.c_uint32,
    ]
    kernel32.GetVolumeInformationW.restype = ctypes.c_int

    candidate_roots: list[str] = []
    os_listdrives = getattr(os, "listdrives", None)
    if os_listdrives is not None:
        try:
            candidate_roots = [str(d) for d in os_listdrives()]
        except OSError:
            candidate_roots = []

    if not candidate_roots:
        try:
            bitmask = int(kernel32.GetLogicalDrives())
            candidate_roots = [
                f"{chr(ord('A') + idx)}:\\"
                for idx in range(26)
                if bitmask & (1 << idx)
            ]
        except Exception:
            candidate_roots = [
                f"{chr(ord('A') + idx)}:\\"
                for idx in range(26)
                if os.path.exists(f"{chr(ord('A') + idx)}:\\")
            ]

    for root in candidate_roots:
        norm_root = normalize_root_path(root)
        letter = norm_root[:2] if len(norm_root) >= 2 and norm_root[1] == ":" else norm_root
        try:
            dtype_code = int(kernel32.GetDriveTypeW(norm_root))
            dtype, type_label = DRIVE_TYPE_MAP.get(dtype_code, ("fixed", "Локальный диск"))
        except Exception:
            dtype, type_label = ("fixed", "Локальный диск")

        # Пропускаем пустые приводы CD/DVD и неизвестные
        if dtype not in {"fixed", "removable", "remote"}:
            continue

        try:
            usage = shutil.disk_usage(norm_root)
        except OSError:
            continue

        vol_buf = ctypes.create_unicode_buffer(261)
        vol_name = ""
        try:
            ok = kernel32.GetVolumeInformationW(
                norm_root, vol_buf, len(vol_buf), None, None, None, None, 0
            )
            if ok:
                vol_name = vol_buf.value.strip()
        except Exception:
            vol_name = ""

        used_pct = round((usage.used / usage.total) * 100, 1) if usage.total else 0.0
        drives.append({
            "path": norm_root,
            "letter": letter,
            "label": vol_name or type_label,
            "drive_type": dtype,
            "type_label": type_label,
            "total_bytes": int(usage.total),
            "used_bytes": int(usage.used),
            "free_bytes": int(usage.free),
            "used_pct": used_pct,
        })
    return drives


def get_all_fixed_drives() -> list[str]:
    """Возвращает пути всех локальных дисков (например ['C:\\', 'D:\\'])."""
    fixed = [d["path"] for d in list_drives() if d["drive_type"] == "fixed"]
    return fixed if fixed else [d["path"] for d in list_drives()]


def normalize_root_path(raw: str) -> str:
    """Нормализует путь папки, корректно обрабатывая голую букву диска вроде 'C:'."""
    cleaned = raw.strip()
    if len(cleaned) == 2 and cleaned[1] == ":" and cleaned[0].isalpha():
        cleaned = f"{cleaned[0].upper()}:\\"
    return os.path.normpath(os.path.abspath(cleaned))


def _normalize_roots(raw_roots: Any) -> list[str]:
    if not isinstance(raw_roots, list):
        return get_default_roots()
    seen: set[str] = set()
    result: list[str] = []
    for item in raw_roots:
        if not isinstance(item, str):
            continue
        cleaned = item.strip()
        if not cleaned:
            continue
        abs_path = normalize_root_path(cleaned)
        norm = os.path.normcase(abs_path)
        if norm not in seen:
            seen.add(norm)
            result.append(abs_path)
    return result


def _normalize_ignore_names(raw: Any) -> list[str]:
    if not isinstance(raw, list):
        return sorted(DEFAULT_IGNORE_NAMES)
    names = {
        item.strip().lower()
        for item in raw
        if isinstance(item, str) and item.strip()
    }
    return sorted(names)


def load_config() -> dict[str, Any]:
    """Загружает конфигурацию из JSON или возвращает значения по умолчанию."""
    defaults: dict[str, Any] = {
        "roots": get_default_roots(),
        "ignore_names": sorted(DEFAULT_IGNORE_NAMES),
        "ignore_hidden": True,
        "stale_days": 90,
        "skip_windows_dir": True,
        "find_duplicates": True,
        "min_dup_size": 0,
    }
    cfg_path = get_config_path()
    if not cfg_path.exists():
        return defaults
    try:
        data = json.loads(cfg_path.read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            return defaults
    except (OSError, json.JSONDecodeError):
        return defaults

    roots = _normalize_roots(data.get("roots", defaults["roots"]))
    ignore_names = _normalize_ignore_names(data.get("ignore_names", defaults["ignore_names"]))
    ignore_hidden = bool(data.get("ignore_hidden", True))
    skip_windows_dir = bool(data.get("skip_windows_dir", True))
    find_duplicates = bool(data.get("find_duplicates", True))
    try:
        stale_days = max(1, min(3650, int(data.get("stale_days", 90))))
    except (TypeError, ValueError):
        stale_days = 90
    try:
        min_dup_size = max(0, int(data.get("min_dup_size", 0)))
    except (TypeError, ValueError):
        min_dup_size = 0

    return {
        "roots": roots,
        "ignore_names": ignore_names,
        "ignore_hidden": ignore_hidden,
        "stale_days": stale_days,
        "skip_windows_dir": skip_windows_dir,
        "find_duplicates": find_duplicates,
        "min_dup_size": min_dup_size,
    }


def save_config(cfg: dict[str, Any]) -> dict[str, Any]:
    """Сохраняет валидированную конфигурацию в JSON."""
    current = load_config()
    merged = {
        "roots": _normalize_roots(cfg.get("roots", current["roots"])),
        "ignore_names": _normalize_ignore_names(
            cfg.get("ignore_names", current["ignore_names"])
        ),
        "ignore_hidden": bool(cfg.get("ignore_hidden", current["ignore_hidden"])),
        "stale_days": current["stale_days"],
        "skip_windows_dir": bool(cfg.get("skip_windows_dir", current["skip_windows_dir"])),
        "find_duplicates": bool(cfg.get("find_duplicates", current["find_duplicates"])),
        "min_dup_size": current["min_dup_size"],
    }
    if "stale_days" in cfg:
        try:
            merged["stale_days"] = max(1, min(3650, int(cfg["stale_days"])))
        except (TypeError, ValueError):
            pass
    if "min_dup_size" in cfg:
        try:
            merged["min_dup_size"] = max(0, int(cfg["min_dup_size"]))
        except (TypeError, ValueError):
            pass

    cfg_path = get_config_path()
    tmp_path = cfg_path.with_suffix(".json.tmp")
    tmp_path.write_text(json.dumps(merged, ensure_ascii=False, indent=2), encoding="utf-8")
    os.replace(tmp_path, cfg_path)
    return merged


def _norm_abs(path: Path | str) -> str:
    return os.path.normcase(os.path.normpath(os.path.abspath(str(path))))


def _is_same_or_child(candidate_norm: str, base_norm: str) -> bool:
    if candidate_norm == base_norm:
        return True
    sep = os.sep
    prefix = base_norm if base_norm.endswith(sep) else base_norm + sep
    return candidate_norm.startswith(prefix)


def is_protected_path(path: Path | str) -> tuple[bool, str]:
    """Проверяет, запрещены ли деструктивные операции с указанным путём."""
    try:
        resolved = Path(os.path.abspath(str(path)))
    except Exception as exc:
        return True, f"Некорректный путь: {exc}"

    cand_norm = _norm_abs(resolved)

    # Корень диска (например C:\)
    if len(resolved.parts) <= 1 or cand_norm == _norm_abs(resolved.anchor):
        return True, "Нельзя выполнять операцию с корнем диска."

    # Домашняя папка целиком (дочерние папки типа Downloads разрешены)
    home_norm = _norm_abs(Path.home())
    if cand_norm == home_norm:
        return True, "Нельзя выполнять операцию с домашней папкой пользователя целиком."

    # Системные папки Windows
    protected_trees: list[tuple[str, str]] = []
    sys_root = os.environ.get("SystemRoot") or r"C:\Windows"
    protected_trees.append((_norm_abs(sys_root), "системную папку Windows"))

    for env_var, label in (
        ("ProgramFiles", "Program Files"),
        ("ProgramFiles(x86)", "Program Files (x86)"),
        ("ProgramData", "ProgramData"),
    ):
        val = os.environ.get(env_var)
        if val:
            protected_trees.append((_norm_abs(val), f"системную папку {label}"))

    for base_norm, label in protected_trees:
        if _is_same_or_child(cand_norm, base_norm):
            return True, f"Путь защищён: затрагивает {label}."

    # Папка данных PC Tidy и база state.db
    data_dir = get_data_dir()
    data_norm = _norm_abs(data_dir)
    if cand_norm == data_norm:
        return True, "Нельзя изменять или удалять служебную папку PC Tidy."
    db_norm = _norm_abs(data_dir / "state.db")
    if cand_norm == db_norm or _is_same_or_child(cand_norm, db_norm):
        return True, "Нельзя изменять или удалять базу данных PC Tidy."

    return False, ""


def format_bytes(num: int | float) -> str:
    """Форматирует размер в байтах с русскими единицами измерения."""
    try:
        value = float(num)
    except (TypeError, ValueError):
        return "0 Б"
    if value < 0:
        sign = "-"
        value = -value
    else:
        sign = ""

    units = ("Б", "КБ", "МБ", "ГБ", "ТБ", "ПБ")
    unit_idx = 0
    while value >= 1024.0 and unit_idx < len(units) - 1:
        value /= 1024.0
        unit_idx += 1

    if unit_idx == 0:
        return f"{sign}{int(value)} {units[unit_idx]}"
    if value >= 100:
        return f"{sign}{value:.0f} {units[unit_idx]}"
    if value >= 10:
        return f"{sign}{value:.1f} {units[unit_idx]}"
    return f"{sign}{value:.2f} {units[unit_idx]}"
