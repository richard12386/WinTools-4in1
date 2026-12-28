"""Локальный HTTP-сервер (127.0.0.1) с REST API, CSRF-защитой и фоновым сканером."""

from __future__ import annotations

import json
import mimetypes
import secrets
import threading
import traceback
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any
from urllib.parse import parse_qs, urlparse

from . import __version__
from .actions import delete_paths, move_paths, rename_path, reveal_in_explorer, undo_batch
from .config import (
    CATEGORY_COLORS,
    CATEGORY_LABELS,
    get_all_fixed_drives,
    get_default_roots,
    get_quick_preset_roots,
    list_drives,
    load_config,
    save_config,
)
from .organizer import apply_sort_plan, build_sort_plan
from .scanner import ScanProgress, ScanResult, scan_roots
from .storage import StateStore

WEB_DIR = Path(__file__).resolve().parent / "web"


class ScanManager:
    """Управляет фоновым потоком сканирования и последним снимком результатов."""

    def __init__(self, store: StateStore) -> None:
        self.store = store
        self._lock = threading.RLock()
        self._thread: threading.Thread | None = None
        self._cancel_event: threading.Event | None = None
        self._running = False
        self._progress = ScanProgress()
        self._result: ScanResult | None = None
        self._last_error: str | None = None

    def start(
        self,
        roots: list[str] | None = None,
        scope: str | None = None,
        ignore_hidden: bool | None = None,
        ignore_names: list[str] | None = None,
        stale_days: int | None = None,
        skip_windows_dir: bool | None = None,
        find_duplicates: bool | None = None,
        min_dup_size: int | None = None,
    ) -> dict[str, Any]:
        with self._lock:
            if self._running:
                return {"started": False, "message": "Сканирование уже выполняется."}

            cfg = load_config()
            if scope == "all_drives":
                use_roots = get_all_fixed_drives()
            elif roots is not None:
                use_roots = roots
            else:
                use_roots = cfg["roots"]

            use_hidden = cfg["ignore_hidden"] if ignore_hidden is None else bool(ignore_hidden)
            use_ignore = cfg["ignore_names"] if ignore_names is None else ignore_names
            use_stale = cfg["stale_days"] if stale_days is None else int(stale_days)
            use_skip_win = (
                cfg["skip_windows_dir"] if skip_windows_dir is None else bool(skip_windows_dir)
            )
            use_find_dupes = (
                cfg["find_duplicates"] if find_duplicates is None else bool(find_duplicates)
            )
            use_min_dup = (
                cfg["min_dup_size"] if min_dup_size is None else max(0, int(min_dup_size))
            )

            cancel_event = threading.Event()
            self._cancel_event = cancel_event
            self._running = True
            self._last_error = None
            self._progress = ScanProgress(phase="walking")

            def _on_progress(p: ScanProgress) -> None:
                with self._lock:
                    self._progress = p

            def _worker() -> None:
                try:
                    res = scan_roots(
                        roots=use_roots,
                        store=self.store,
                        ignore_names=use_ignore,
                        ignore_hidden=use_hidden,
                        stale_days=use_stale,
                        skip_windows_dir=use_skip_win,
                        find_duplicates=use_find_dupes,
                        min_dup_size=use_min_dup,
                        cancel_event=cancel_event,
                        progress_callback=_on_progress,
                    )
                    with self._lock:
                        self._result = res
                        self._running = False
                        self._progress.phase = "cancelled" if res.cancelled else "done"
                except Exception as exc:
                    with self._lock:
                        self._last_error = f"{exc}\n{traceback.format_exc(limit=3)}"
                        self._running = False
                        self._progress.phase = "error"

            self._thread = threading.Thread(target=_worker, name="pc-tidy-scan", daemon=True)
            self._thread.start()
            return {"started": True, "roots": use_roots}

    def cancel(self) -> dict[str, Any]:
        with self._lock:
            if self._running and self._cancel_event is not None:
                self._cancel_event.set()
                return {"cancelling": True}
            return {"cancelling": False}

    def status(self) -> dict[str, Any]:
        with self._lock:
            return {
                "running": self._running,
                "has_report": self._result is not None,
                "progress": self._progress.to_dict(),
                "error": self._last_error,
            }

    def get_report(self) -> dict[str, Any] | None:
        with self._lock:
            if self._result is None:
                return None
            return self._result.to_report_dict()

    def query_files(self, **kwargs: Any) -> dict[str, Any]:
        with self._lock:
            if self._result is None:
                return {
                    "total": 0,
                    "total_bytes": 0,
                    "page": 1,
                    "page_size": kwargs.get("page_size", 50),
                    "total_pages": 1,
                    "items": [],
                }
            return self._result.query_files(**kwargs)

    def apply_mutation(
        self,
        deleted_paths: list[str] | set[str] | None = None,
        moved_map: dict[str, str] | None = None,
    ) -> None:
        with self._lock:
            if self._result is not None:
                self._result.apply_mutation(
                    deleted_paths=deleted_paths,
                    moved_map=moved_map,
                )


class PCTidyHTTPServer(ThreadingHTTPServer):
    """Локальный HTTP-сервер, хранящий состояние приложения и CSRF-токен."""

    allow_reuse_address = True
    daemon_threads = True

    def __init__(
        self,
        server_address: tuple[str, int],
        store: StateStore | None = None,
    ) -> None:
        self.csrf_token = secrets.token_hex(32)
        self.store = store if store is not None else StateStore()
        self.scan_manager = ScanManager(self.store)
        super().__init__(server_address, PCTidyRequestHandler)


class PCTidyRequestHandler(BaseHTTPRequestHandler):
    server: PCTidyHTTPServer

    def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
        # Не засоряем консоль каждым запросом поллинга
        return

    def _send_bytes(
        self,
        payload: bytes,
        content_type: str,
        status: int = 200,
    ) -> None:
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(payload)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.end_headers()
        self.wfile.write(payload)

    def _send_json(self, data: Any, status: int = 200) -> None:
        raw = json.dumps(data, ensure_ascii=False).encode("utf-8")
        self._send_bytes(raw, "application/json; charset=utf-8", status=status)

    def _read_json(self) -> dict[str, Any]:
        length_str = self.headers.get("Content-Length", "0")
        try:
            length = int(length_str)
        except ValueError:
            raise ValueError("Некорректный заголовок Content-Length.")
        if length <= 0:
            return {}
        if length > 20 * 1024 * 1024:
            raise ValueError("Слишком большой размер запроса.")
        raw = self.rfile.read(length)
        data = json.loads(raw.decode("utf-8"))
        if not isinstance(data, dict):
            raise ValueError("Тело запроса должно быть JSON-объектом.")
        return data

    def _check_csrf_and_origin(self) -> bool:
        token = self.headers.get("X-PC-Tidy-Token", "")
        if not secrets.compare_digest(token, self.server.csrf_token):
            self._send_json(
                {"error": "Доступ запрещён: отсутствует или неверен CSRF-токен."},
                status=HTTPStatus.FORBIDDEN,
            )
            return False

        origin = self.headers.get("Origin")
        if origin:
            port = self.server.server_address[1]
            allowed = {f"http://127.0.0.1:{port}", f"http://localhost:{port}"}
            if origin not in allowed:
                self._send_json(
                    {"error": f"Доступ запрещён: недопустимый Origin ({origin})."},
                    status=HTTPStatus.FORBIDDEN,
                )
                return False
        return True

    def _serve_static(self, path: str) -> None:
        if path in {"/", "/index.html"}:
            html_path = WEB_DIR / "index.html"
            text = html_path.read_text(encoding="utf-8")
            text = text.replace("{{CSRF_TOKEN}}", self.server.csrf_token)
            self._send_bytes(text.encode("utf-8"), "text/html; charset=utf-8")
            return

        mapping = {
            "/styles.css": ("styles.css", "text/css; charset=utf-8"),
            "/app.js": ("app.js", "application/javascript; charset=utf-8"),
        }
        if path in mapping:
            fname, ctype = mapping[path]
            fpath = WEB_DIR / fname
            if fpath.exists():
                self._send_bytes(fpath.read_bytes(), ctype)
                return

        if path == "/favicon.ico":
            self.send_response(204)
            self.end_headers()
            return

        # Fallback для возможных будущих статических файлов внутри WEB_DIR
        rel = path.lstrip("/")
        if rel and ".." not in rel and "/" not in rel and "\\" not in rel:
            fpath = WEB_DIR / rel
            if fpath.exists() and fpath.is_file():
                ctype, _ = mimetypes.guess_type(str(fpath))
                self._send_bytes(fpath.read_bytes(), ctype or "application/octet-stream")
                return

        self._send_json({"error": "Не найдено"}, status=404)

    def do_GET(self) -> None:  # noqa: N802
        parsed = urlparse(self.path)
        path = parsed.path
        qs = parse_qs(parsed.query)

        if not path.startswith("/api/"):
            self._serve_static(path)
            return

        try:
            if path == "/api/config":
                cfg = load_config()
                self._send_json({
                    "version": __version__,
                    "config": cfg,
                    "default_roots": get_default_roots(),
                    "presets": get_quick_preset_roots(),
                    "drives": list_drives(),
                    "categories": [
                        {"key": k, "label": v, "color": CATEGORY_COLORS.get(k, "#94a3b8")}
                        for k, v in CATEGORY_LABELS.items()
                    ],
                })
                return

            if path == "/api/scan/status":
                self._send_json(self.server.scan_manager.status())
                return

            if path == "/api/report":
                report = self.server.scan_manager.get_report()
                if report is None:
                    self._send_json({"has_report": False, "report": None})
                else:
                    self._send_json({"has_report": True, "report": report})
                return

            if path == "/api/files":
                def _get(key: str, default: str = "") -> str:
                    vals = qs.get(key)
                    return vals[0] if vals else default

                def _int(key: str, default: int) -> int:
                    try:
                        return int(_get(key, str(default)))
                    except ValueError:
                        return default

                empty_raw = _get("empty_only", "0").lower()
                result = self.server.scan_manager.query_files(
                    q=_get("q"),
                    root=_get("root"),
                    category=_get("category"),
                    min_size=_int("min_size", 0),
                    min_age_days=_int("min_age_days", 0),
                    empty_only=empty_raw in {"1", "true", "yes"},
                    sort_by=_get("sort_by", "size"),
                    sort_dir=_get("sort_dir", "desc"),
                    page=_int("page", 1),
                    page_size=_int("page_size", 50),
                )
                self._send_json(result)
                return

            if path == "/api/history":
                limit_str = qs.get("limit", ["50"])[0]
                try:
                    limit = int(limit_str)
                except ValueError:
                    limit = 50
                batches = self.server.store.list_batches(limit=limit)
                # Прикрепляем items только если запрошен конкретный batch_id
                batch_id_vals = qs.get("batch_id")
                if batch_id_vals:
                    detail = self.server.store.get_batch(int(batch_id_vals[0]))
                    if detail is None:
                        self._send_json({"error": "Пакет не найден."}, status=404)
                        return
                    self._send_json({"batch": detail})
                    return
                self._send_json({"batches": batches})
                return

            self._send_json({"error": "Неизвестный API-маршрут."}, status=404)
        except Exception as exc:
            self._send_json({"error": str(exc)}, status=500)

    def do_POST(self) -> None:  # noqa: N802
        parsed = urlparse(self.path)
        path = parsed.path

        if not path.startswith("/api/"):
            self._send_json({"error": "Не найдено"}, status=404)
            return

        if not self._check_csrf_and_origin():
            return

        try:
            body = self._read_json()

            if path == "/api/config":
                saved = save_config(body)
                self._send_json({
                    "config": saved,
                    "presets": get_quick_preset_roots(),
                    "drives": list_drives(),
                })
                return

            if path == "/api/scan/start":
                res = self.server.scan_manager.start(
                    roots=body.get("roots"),
                    scope=body.get("scope"),
                    ignore_hidden=body.get("ignore_hidden"),
                    ignore_names=body.get("ignore_names"),
                    stale_days=body.get("stale_days"),
                    skip_windows_dir=body.get("skip_windows_dir"),
                    find_duplicates=body.get("find_duplicates"),
                    min_dup_size=body.get("min_dup_size"),
                )
                self._send_json(res)
                return

            if path == "/api/scan/cancel":
                self._send_json(self.server.scan_manager.cancel())
                return

            if path == "/api/sort/preview":
                cfg = load_config()
                roots = body.get("roots") or cfg["roots"]
                stale_days = body.get("stale_only_days")
                stale_val = int(stale_days) if stale_days not in (None, "", 0, "0") else None
                plan = build_sort_plan(
                    roots=roots,
                    strategy=str(body.get("strategy", "by_type")),
                    recursive=bool(body.get("recursive", False)),
                    target_dir=body.get("target_dir") or None,
                    ignore_names=cfg["ignore_names"],
                    ignore_hidden=bool(body.get("ignore_hidden", cfg["ignore_hidden"])),
                    stale_only_days=stale_val,
                )
                self._send_json(plan)
                return

            if path == "/api/sort/apply":
                items = body.get("items") or []
                cleanup_empty = bool(body.get("cleanup_empty_dirs", False))
                stop_roots = body.get("roots") or load_config()["roots"]
                result = apply_sort_plan(
                    items=items,
                    store=self.server.store,
                    cleanup_empty_dirs=cleanup_empty,
                    stop_roots=stop_roots,
                )
                self.server.scan_manager.apply_mutation(moved_map=result["moved_map"])
                self._send_json(result)
                return

            if path == "/api/files/rename":
                result = rename_path(
                    path=str(body.get("path", "")),
                    new_name=str(body.get("new_name", "")),
                    store=self.server.store,
                )
                if result.get("batch_id") is not None:
                    self.server.scan_manager.apply_mutation(
                        moved_map={result["src"]: result["dst"]}
                    )
                self._send_json(result)
                return

            if path == "/api/files/move":
                result = move_paths(
                    paths=list(body.get("paths") or []),
                    destination_dir=str(body.get("destination_dir", "")),
                    store=self.server.store,
                    resolve_collisions=bool(body.get("resolve_collisions", True)),
                )
                self.server.scan_manager.apply_mutation(moved_map=result["moved_map"])
                self._send_json(result)
                return

            if path == "/api/files/delete":
                mode = str(body.get("mode", "recycle"))
                result = delete_paths(
                    paths=list(body.get("paths") or []),
                    mode=mode,
                    store=self.server.store,
                )
                self.server.scan_manager.apply_mutation(deleted_paths=result["deleted"])
                self._send_json(result)
                return

            if path == "/api/files/reveal":
                reveal_in_explorer(str(body.get("path", "")))
                self._send_json({"ok": True})
                return

            if path == "/api/history/undo":
                batch_id = body.get("batch_id")
                if batch_id is None:
                    raise ValueError("Не указан batch_id.")
                result = undo_batch(int(batch_id), self.server.store)
                self.server.scan_manager.apply_mutation(moved_map=result["moved_map"])
                self._send_json(result)
                return

            self._send_json({"error": "Неизвестный API-маршрут."}, status=404)
        except (ValueError, FileNotFoundError, FileExistsError) as exc:
            self._send_json({"error": str(exc)}, status=400)
        except PermissionError as exc:
            self._send_json({"error": f"Нет доступа: {exc}"}, status=403)
        except Exception as exc:
            self._send_json({"error": str(exc)}, status=500)


def create_server(
    host: str = "127.0.0.1",
    port: int = 8765,
    store: StateStore | None = None,
) -> PCTidyHTTPServer:
    """Создаёт экземпляр локального сервера (строго 127.0.0.1)."""
    if host not in {"127.0.0.1", "localhost"}:
        raise ValueError("Сервер PC Tidy может работать только на localhost (127.0.0.1).")
    return PCTidyHTTPServer((host, port), store=store)
