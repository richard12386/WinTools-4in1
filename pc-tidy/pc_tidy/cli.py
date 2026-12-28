"""Консольный интерфейс (CLI) для PC Tidy."""

from __future__ import annotations

import argparse
import json
import sys
import threading
import time
import webbrowser
from datetime import datetime
from typing import Any

from .actions import delete_paths, undo_batch
from .config import format_bytes, get_all_fixed_drives, load_config
from .organizer import apply_sort_plan, build_sort_plan
from .scanner import scan_roots
from .server import create_server
from .storage import StateStore


def _ensure_utf8_io() -> None:
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if reconfigure is not None:
            try:
                reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass


def _fmt_date(ts: float) -> str:
    return datetime.fromtimestamp(ts).strftime("%Y-%m-%d %H:%M")


def _print_json(data: Any) -> None:
    print(json.dumps(data, ensure_ascii=False, indent=2))


def _confirm(prompt: str) -> bool:
    try:
        answer = input(f"{prompt} [y/N]: ").strip().lower()
    except (EOFError, KeyboardInterrupt):
        return False
    return answer in {"y", "yes", "д", "да"}


def _pick_dup_deletions(groups: list[dict[str, Any]], keep: str) -> list[str]:
    to_delete: list[str] = []
    for g in groups:
        files = list(g["files"])
        if len(files) < 2:
            continue
        if keep == "oldest":
            files.sort(key=lambda f: (f["mtime"], f["path"].lower()))
        elif keep == "newest":
            files.sort(key=lambda f: (-f["mtime"], f["path"].lower()))
        elif keep == "shortest":
            files.sort(key=lambda f: (len(f["path"]), f["mtime"]))
        for extra in files[1:]:
            to_delete.append(extra["path"])
    return to_delete


def _resolve_cli_roots(args: argparse.Namespace, cfg: dict[str, Any]) -> list[str]:
    if getattr(args, "whole_pc", False):
        return get_all_fixed_drives()
    if getattr(args, "roots", None):
        return list(args.roots)
    return list(cfg["roots"])


def cmd_scan(args: argparse.Namespace) -> int:
    cfg = load_config()
    roots = _resolve_cli_roots(args, cfg)
    store = StateStore()
    min_dup_bytes = int(max(0.0, float(args.min_dup_mb)) * 1024 * 1024)
    if args.whole_pc and args.min_dup_mb == 0.0 and cfg.get("min_dup_size", 0) == 0:
        min_dup_bytes = 1024 * 1024  # 1 МБ по умолчанию для быстрого скана всего ПК
    result = scan_roots(
        roots=roots,
        store=store,
        ignore_names=cfg["ignore_names"],
        ignore_hidden=not args.all_hidden and cfg["ignore_hidden"],
        stale_days=cfg["stale_days"],
        skip_windows_dir=not args.include_windows and cfg["skip_windows_dir"],
        find_duplicates=not args.no_dupes,
        min_dup_size=min_dup_bytes,
    )
    report = result.to_report_dict()

    if args.json:
        _print_json(report)
        return 0

    s = report["summary"]
    print(f"\n=== PC Tidy — Сводка сканирования ({report['duration_sec']} сек.) ===")
    print(f"Папки: {', '.join(report['roots'])}")
    print(f"Файлов: {s['total_files']} | Объём: {format_bytes(s['total_bytes'])}")
    print(
        f"Дубликаты: {s['duplicate_groups']} групп "
        f"({s['duplicate_extra_files']} лишн., экономия {format_bytes(s['duplicate_wasted_bytes'])})"
    )
    print(
        f"Старые (> {report['stale_days']} дн.): {s['stale_files_count']} "
        f"({format_bytes(s['stale_bytes'])}) | Пустые файлы: {s['empty_files_count']}"
    )

    if report["categories"]:
        print("\n--- По категориям ---")
        for cat in report["categories"]:
            print(
                f"  {cat['label']:<24} {format_bytes(cat['bytes']):>10} "
                f"({cat['share']:>5.1f}%)  [{cat['count']} шт.]"
            )

    if report["top_folders"]:
        print("\n--- Топ-10 самых тяжёлых папок ---")
        for f in report["top_folders"][:10]:
            print(f"  {format_bytes(f['size']):>10}  ({f['count']:>5} шт.)  {f['path']}")

    if report["top_files"]:
        print("\n--- Топ-10 самых крупных файлов ---")
        for f in report["top_files"][:10]:
            print(f"  {format_bytes(f['size']):>10}  {f['path']}")

    return 0


def cmd_dupes(args: argparse.Namespace) -> int:
    cfg = load_config()
    roots = _resolve_cli_roots(args, cfg)
    store = StateStore()
    min_dup_bytes = int(max(0.0, float(args.min_dup_mb)) * 1024 * 1024)
    if args.whole_pc and args.min_dup_mb == 0.0:
        min_dup_bytes = 1024 * 1024
    result = scan_roots(
        roots=roots,
        store=store,
        ignore_names=cfg["ignore_names"],
        ignore_hidden=cfg["ignore_hidden"],
        stale_days=cfg["stale_days"],
        skip_windows_dir=not args.include_windows and cfg["skip_windows_dir"],
        find_duplicates=True,
        min_dup_size=min_dup_bytes,
    )
    groups = result.duplicates

    if args.json and not (args.delete_recycle or args.delete_permanent):
        _print_json(groups)
        return 0

    if not groups:
        print("Дубликаты не найдены.")
        return 0

    wasted = sum(g["wasted_bytes"] for g in groups)
    print(f"Найдено групп дубликатов: {len(groups)} (можно освободить {format_bytes(wasted)})\n")

    for i, g in enumerate(groups[:50], start=1):
        print(f"[{i}] {format_bytes(g['size'])} × {g['count']} (лишних: {format_bytes(g['wasted_bytes'])})")
        for f in g["files"]:
            print(f"    - {_fmt_date(f['mtime'])}  {f['path']}")

    mode = None
    if args.delete_recycle:
        mode = "recycle"
    elif args.delete_permanent:
        mode = "permanent"

    if mode:
        targets = _pick_dup_deletions(groups, args.keep)
        if not targets:
            print("Нечего удалять.")
            return 0
        mode_text = "в Корзину" if mode == "recycle" else "НАВСЕГДА"
        if not args.yes and not _confirm(
            f"Удалить {len(targets)} лишних копий {mode_text} (оставляя '{args.keep}')?"
        ):
            print("Отменено.")
            return 0
        res = delete_paths(targets, mode=mode, store=store)
        if args.json:
            _print_json(res)
        else:
            print(
                f"Удалено: {len(res['deleted'])} ({format_bytes(res['freed_bytes'])}), "
                f"ошибок: {len(res['failed'])}."
            )
    return 0


def cmd_sort(args: argparse.Namespace) -> int:
    cfg = load_config()
    plan = build_sort_plan(
        roots=[args.root],
        strategy=args.strategy,
        recursive=args.recursive,
        target_dir=args.target,
        ignore_names=cfg["ignore_names"],
        ignore_hidden=cfg["ignore_hidden"],
    )

    if not args.apply:
        if args.json:
            _print_json(plan)
            return 0
        print(
            f"План сортировки (dry-run, стратегия: {plan['strategy']}): "
            f"{plan['total_files']} шт. ({format_bytes(plan['total_bytes'])}), "
            f"уже на месте: {plan['skipped_already_sorted']}, "
            f"конфликтов: {plan['collisions_count']}."
        )
        for it in plan["items"][:50]:
            mark = " [конфликт -> (N)]" if it["collision_resolved"] else ""
            print(f"  {it['src']} -> {it['dst']}{mark}")
        if plan["total_files"] > 50:
            print(f"  …и ещё {plan['total_files'] - 50} файлов.")
        print("\nДля применения добавьте флаг --apply.")
        return 0

    if not plan["items"]:
        print("Нет файлов для перемещения.")
        return 0

    if not args.yes and not _confirm(
        f"Переместить {plan['total_files']} файлов ({format_bytes(plan['total_bytes'])})?"
    ):
        print("Отменено.")
        return 0

    store = StateStore()
    res = apply_sort_plan(
        items=plan["items"],
        store=store,
        cleanup_empty_dirs=args.cleanup_empty,
        stop_roots=plan["roots"],
    )
    if args.json:
        _print_json(res)
    else:
        print(
            f"Готово! Пакет #{res['batch_id']}: перемещено {len(res['moved'])}, "
            f"ошибок {len(res['failed'])}, удалено пустых папок: {len(res['removed_dirs'])}."
        )
    return 0


def cmd_large(args: argparse.Namespace) -> int:
    cfg = load_config()
    roots = _resolve_cli_roots(args, cfg)
    store = StateStore()
    result = scan_roots(
        roots=roots,
        store=store,
        ignore_names=cfg["ignore_names"],
        ignore_hidden=cfg["ignore_hidden"],
        stale_days=cfg["stale_days"],
        skip_windows_dir=not args.include_windows and cfg["skip_windows_dir"],
        find_duplicates=False,
    )
    min_bytes = int(args.min_mb * 1024 * 1024)
    files = [
        f.to_dict()
        for f in sorted(result.files, key=lambda x: x.size, reverse=True)
        if f.size >= min_bytes
    ][: args.top]
    folders = result._compute_folder_sizes()[: args.top]

    if args.json:
        _print_json({"files": files, "folders": folders})
        return 0

    print(f"=== Топ-{args.top} самых крупных файлов ===")
    for f in files:
        print(f"  {format_bytes(f['size']):>10}  {f['path']}")
    print(f"\n=== Топ-{args.top} самых тяжёлых папок ===")
    for d in folders:
        print(f"  {format_bytes(d['size']):>10}  ({d['count']:>5} шт.)  {d['path']}")
    return 0


def cmd_stale(args: argparse.Namespace) -> int:
    cfg = load_config()
    roots = _resolve_cli_roots(args, cfg)
    store = StateStore()
    result = scan_roots(
        roots=roots,
        store=store,
        ignore_names=cfg["ignore_names"],
        ignore_hidden=cfg["ignore_hidden"],
        stale_days=args.days,
        skip_windows_dir=not args.include_windows and cfg["skip_windows_dir"],
        find_duplicates=False,
    )
    cutoff = time.time() - args.days * 86400
    stale_files = [
        f.to_dict()
        for f in sorted(result.files, key=lambda x: x.mtime)
        if f.mtime <= cutoff
    ][: args.top]

    if args.json:
        _print_json(stale_files)
        return 0

    if not stale_files:
        print(f"Файлы старше {args.days} дн. не найдены.")
        return 0

    print(f"=== Старые файлы (> {args.days} дн., топ-{args.top}) ===")
    for f in stale_files:
        print(f"  {_fmt_date(f['mtime'])}  {format_bytes(f['size']):>10}  {f['path']}")
    return 0


def cmd_undo(args: argparse.Namespace) -> int:
    store = StateStore()
    batches = store.list_batches(limit=20)
    if args.batch_id is None:
        if not batches:
            print("Журнал операций пуст.")
            return 0
        print("=== Последние операции ===")
        for b in batches:
            undo_mark = "откат возможен" if b["undoable"] and b["status"] != "reverted" else b["status"]
            print(f"  #{b['id']:<4} {_fmt_date(b['created_at'])}  [{undo_mark}]  {b['summary']}")
        print("\nДля отката выполните: pc-tidy undo <id>")
        return 0

    res = undo_batch(args.batch_id, store)
    print(
        f"Откат #{res['batch_id']}: возвращено {len(res['reverted'])}, "
        f"ошибок {len(res['failed'])}."
    )
    for err in res["failed"]:
        print(f"  Ошибка: {err['src']} -> {err['dst']} ({err['error']})")
    return 0


def cmd_serve(args: argparse.Namespace) -> int:
    store = StateStore()
    server = None
    start_port = args.port

    # Если порт занят (и это не 0), пробуем следующие несколько портов
    if start_port == 0:
        server = create_server("127.0.0.1", 0, store=store)
    else:
        last_err: OSError | None = None
        for offset in range(10):
            try:
                server = create_server("127.0.0.1", start_port + offset, store=store)
                break
            except OSError as exc:
                last_err = exc
        if server is None:
            print(f"Не удалось запустить сервер: {last_err}", file=sys.stderr)
            return 1

    actual_port = server.server_address[1]
    url = f"http://127.0.0.1:{actual_port}"

    if args.desktop:
        print(f"PC_TIDY_READY {url}", flush=True)

        def _watch_stdin() -> None:
            try:
                sys.stdin.read()
            except Exception:
                pass
            try:
                server.shutdown()
            except Exception:
                pass

        threading.Thread(target=_watch_stdin, name="pc-tidy-stdin-watch", daemon=True).start()
    else:
        print(f"PC Tidy запущен: {url}")
        print("Нажмите Ctrl+C для остановки.")
        if not args.no_open:
            try:
                webbrowser.open(url)
            except Exception:
                pass

    try:
        server.serve_forever()
    except KeyboardInterrupt:
        if not args.desktop:
            print("\nОстановка сервера...")
    finally:
        server.server_close()
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="pc-tidy",
        description="PC Tidy — локальный анализатор, поиск дубликатов и сортировка файлов.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_scan = sub.add_parser("scan", help="Сканировать папки или весь ПК и показать сводку")
    p_scan.add_argument("--roots", nargs="+", help="Папки или диски для сканирования (например C:\\ D:\\)")
    p_scan.add_argument(
        "--whole-pc", "--all-drives", dest="whole_pc", action="store_true",
        help="Сканировать все локальные диски ПК",
    )
    p_scan.add_argument("--all-hidden", action="store_true", help="Включать скрытые файлы")
    p_scan.add_argument("--include-windows", action="store_true", help="Не пропускать C:\\Windows")
    p_scan.add_argument("--no-dupes", action="store_true", help="Быстрый режим без поиска дубликатов")
    p_scan.add_argument("--min-dup-mb", type=float, default=0.0, help="Мин. размер файла для поиска дубликатов (МБ)")
    p_scan.add_argument("--json", action="store_true", help="Вывод в формате JSON")
    p_scan.set_defaults(func=cmd_scan)

    p_dupes = sub.add_parser("dupes", help="Найти дубликаты по SHA-256")
    p_dupes.add_argument("--roots", nargs="+", help="Папки или диски для проверки")
    p_dupes.add_argument(
        "--whole-pc", "--all-drives", dest="whole_pc", action="store_true",
        help="Искать дубликаты по всем локальным дискам ПК",
    )
    p_dupes.add_argument("--include-windows", action="store_true", help="Не пропускать C:\\Windows")
    p_dupes.add_argument("--min-dup-mb", type=float, default=0.0, help="Мин. размер файла для дубликатов (МБ)")
    p_dupes.add_argument(
        "--keep",
        choices=["oldest", "newest", "shortest"],
        default="oldest",
        help="Какую копию оставлять при удалении",
    )
    del_grp = p_dupes.add_mutually_exclusive_group()
    del_grp.add_argument("--delete-recycle", action="store_true", help="Удалить лишние в Корзину")
    del_grp.add_argument("--delete-permanent", action="store_true", help="Удалить лишние навсегда")
    p_dupes.add_argument("--yes", action="store_true", help="Не спрашивать подтверждение")
    p_dupes.add_argument("--json", action="store_true", help="Вывод в формате JSON")
    p_dupes.set_defaults(func=cmd_dupes)

    p_sort = sub.add_parser("sort", help="Рассортировать файлы по типу и/или дате")
    p_sort.add_argument("--root", required=True, help="Папка для сортировки")
    p_sort.add_argument(
        "--strategy",
        choices=["by_type", "by_type_date", "by_date"],
        default="by_type",
        help="Стратегия сортировки",
    )
    p_sort.add_argument("--recursive", action="store_true", help="Включая подпапки")
    p_sort.add_argument("--target", help="Целевая папка (по умолчанию — внутри --root)")
    p_sort.add_argument("--cleanup-empty", action="store_true", help="Удалять опустевшие подпапки")
    p_sort.add_argument("--apply", action="store_true", help="Применить план (без флага — dry-run)")
    p_sort.add_argument("--yes", action="store_true", help="Не спрашивать подтверждение")
    p_sort.add_argument("--json", action="store_true", help="Вывод в формате JSON")
    p_sort.set_defaults(func=cmd_sort)

    p_large = sub.add_parser("large", help="Показать самые крупные файлы и папки")
    p_large.add_argument("--roots", nargs="+", help="Папки или диски для сканирования")
    p_large.add_argument(
        "--whole-pc", "--all-drives", dest="whole_pc", action="store_true",
        help="Проверить все локальные диски ПК",
    )
    p_large.add_argument("--include-windows", action="store_true", help="Не пропускать C:\\Windows")
    p_large.add_argument("--top", type=int, default=20, help="Сколько элементов показать")
    p_large.add_argument("--min-mb", type=float, default=0.0, help="Минимальный размер файла в МБ")
    p_large.add_argument("--json", action="store_true", help="Вывод в формате JSON")
    p_large.set_defaults(func=cmd_large)

    p_stale = sub.add_parser("stale", help="Показать старые нетронутые файлы")
    p_stale.add_argument("--roots", nargs="+", help="Папки или диски для сканирования")
    p_stale.add_argument(
        "--whole-pc", "--all-drives", dest="whole_pc", action="store_true",
        help="Проверить все локальные диски ПК",
    )
    p_stale.add_argument("--include-windows", action="store_true", help="Не пропускать C:\\Windows")
    p_stale.add_argument("--days", type=int, default=90, help="Возраст файлов в днях")
    p_stale.add_argument("--top", type=int, default=30, help="Сколько файлов показать")
    p_stale.add_argument("--json", action="store_true", help="Вывод в формате JSON")
    p_stale.set_defaults(func=cmd_stale)

    p_undo = sub.add_parser("undo", help="Показать журнал или откатить операцию")
    p_undo.add_argument("batch_id", nargs="?", type=int, help="ID операции для отката")
    p_undo.set_defaults(func=cmd_undo)

    p_serve = sub.add_parser("serve", help="Запустить локальный веб-дашборд")
    p_serve.add_argument("--port", type=int, default=8765, help="Порт (по умолчанию 8765)")
    p_serve.add_argument("--no-open", action="store_true", help="Не открывать браузер автоматически")
    p_serve.add_argument(
        "--desktop",
        action="store_true",
        help="Режим настольного приложения (PC-Tidy.exe): печать PC_TIDY_READY и выход по EOF stdin",
    )
    p_serve.set_defaults(func=cmd_serve)

    return parser


def main(argv: list[str] | None = None) -> int:
    _ensure_utf8_io()
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return int(args.func(args))
    except Exception as exc:
        print(f"Ошибка: {exc}", file=sys.stderr)
        return 1
