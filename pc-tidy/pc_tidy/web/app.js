(() => {
  "use strict";

  const csrfMeta = document.querySelector('meta[name="pc-tidy-csrf"]');
  const CSRF_TOKEN = csrfMeta ? csrfMeta.getAttribute("content") || "" : "";

  const state = {
    config: {
      roots: [],
      ignore_hidden: true,
      stale_days: 90,
      skip_windows_dir: true,
      find_duplicates: true,
      min_dup_size: 0,
    },
    defaultRoots: [],
    presets: [],
    drives: [],
    backendSupportsDrives: true,
    categories: [],
    report: null,
    pollTimer: null,
    activeTab: "overview",
    dupSelected: new Set(),
    sortPlan: null,
    sortSelected: new Set(),
    filesQuery: {
      q: "",
      root: "",
      category: "",
      min_size: 0,
      min_age_days: 0,
      empty_only: false,
      sort_by: "size",
      sort_dir: "desc",
      page: 1,
      page_size: 50,
    },
    filesItems: [],
    filesSelected: new Set(),
    modalConfirmHandler: null,
  };

  function $(id) {
    return document.getElementById(id);
  }

  function esc(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function fmtBytes(num) {
    let v = Number(num || 0);
    if (!Number.isFinite(v) || v < 0) v = 0;
    const units = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
    let i = 0;
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024;
      i += 1;
    }
    if (i === 0) return `${Math.round(v)} ${units[i]}`;
    if (v >= 100) return `${v.toFixed(0)} ${units[i]}`;
    if (v >= 10) return `${v.toFixed(1)} ${units[i]}`;
    return `${v.toFixed(2)} ${units[i]}`;
  }

  function fmtDate(ts) {
    if (!ts) return "—";
    const d = new Date(ts * 1000);
    return d.toLocaleDateString("ru-RU", {
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
    });
  }

  function fmtDateTime(ts) {
    if (!ts) return "—";
    const d = new Date(ts * 1000);
    return d.toLocaleString("ru-RU", {
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function toast(message, kind = "info", actionLabel = null, onAction = null) {
    const container = $("toast-container");
    const el = document.createElement("div");
    el.className = `toast toast-${kind}`;
    const textSpan = document.createElement("span");
    textSpan.textContent = message;
    el.appendChild(textSpan);
    if (actionLabel && typeof onAction === "function") {
      const btn = document.createElement("button");
      btn.className = "btn btn-secondary btn-sm";
      btn.type = "button";
      btn.textContent = actionLabel;
      btn.addEventListener("click", () => {
        el.remove();
        onAction();
      });
      el.appendChild(btn);
    }
    container.appendChild(el);
    setTimeout(() => {
      if (el.parentNode) el.remove();
    }, actionLabel ? 7000 : 4200);
  }

  async function apiGet(url) {
    const res = await fetch(url, { cache: "no-store" });
    const data = await res.json();
    if (!res.ok) throw new Error(data.error || `Ошибка HTTP ${res.status}`);
    return data;
  }

  async function apiPost(url, payload = {}) {
    const res = await fetch(url, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "X-PC-Tidy-Token": CSRF_TOKEN,
      },
      body: JSON.stringify(payload),
    });
    const data = await res.json();
    if (!res.ok) throw new Error(data.error || `Ошибка HTTP ${res.status}`);
    return data;
  }

  /* Modal helpers */
  function openModal({ title, bodyHtml, confirmLabel = "Подтвердить", confirmClass = "btn-danger", onConfirm }) {
    $("modal-title").textContent = title;
    $("modal-body").innerHTML = bodyHtml;
    const confirmBtn = $("modal-confirm");
    confirmBtn.textContent = confirmLabel;
    confirmBtn.className = `btn ${confirmClass}`;
    state.modalConfirmHandler = onConfirm;
    $("modal-overlay").classList.remove("hidden");
  }

  function closeModal() {
    $("modal-overlay").classList.add("hidden");
    state.modalConfirmHandler = null;
  }

  /* Tabs */
  function switchTab(tabName) {
    state.activeTab = tabName;
    document.querySelectorAll(".tab").forEach((b) => {
      b.classList.toggle("active", b.dataset.tab === tabName);
    });
    document.querySelectorAll(".tab-panel").forEach((p) => {
      p.classList.toggle("active", p.id === `tab-${tabName}`);
    });
    if (tabName === "files") {
      loadFiles();
    } else if (tabName === "history") {
      loadHistory();
    }
  }

  /* Config & Folders Drawer */
  function normRootKey(p) {
    let s = String(p || "").trim().replace(/\//g, "\\");
    if (/^[a-zA-Z]:\\*$/.test(s)) return s.slice(0, 2).toLowerCase() + "\\";
    return s.replace(/\\+$/, "").toLowerCase();
  }

  function renderFoldersDrawer() {
    const roots = state.config.roots || [];
    $("roots-count").textContent = String(roots.length);
    $("chk-ignore-hidden").checked = Boolean(state.config.ignore_hidden);
    $("chk-skip-windows").checked = state.config.skip_windows_dir !== false;
    $("chk-find-dupes").checked = state.config.find_duplicates !== false;
    $("sel-min-dup-size").value = String(state.config.min_dup_size || 0);

    const rootSet = new Set(roots.map(normRootKey));
    const knownKeys = new Set();

    const drivesWrap = $("drives-grid");
    drivesWrap.innerHTML = (state.drives || [])
      .map((d) => {
        const key = normRootKey(d.path);
        knownKeys.add(key);
        const checked = rootSet.has(key) ? "checked" : "";
        const fillCls = d.used_pct >= 90 ? "critical" : d.used_pct >= 75 ? "high" : "";
        return `
          <label class="drive-card" title="${esc(d.path)} (${esc(d.type_label)})">
            <input type="checkbox" data-drive-path="${esc(d.path)}" ${checked} />
            <div class="drive-info">
              <div class="drive-top">
                <strong>${esc(d.letter)} ${esc(d.label)}</strong>
                <span class="muted">${d.used_pct}%</span>
              </div>
              <div class="drive-bar"><div class="drive-bar-fill ${fillCls}" style="width:${Math.min(100, d.used_pct)}%"></div></div>
              <div class="drive-sub">Занято ${esc(fmtBytes(d.used_bytes))} из ${esc(fmtBytes(d.total_bytes))} · свободно ${esc(fmtBytes(d.free_bytes))}</div>
            </div>
          </label>
        `;
      })
      .join("");

    drivesWrap.querySelectorAll("input[data-drive-path]").forEach((chk) => {
      chk.addEventListener("change", () => {
        const path = chk.dataset.drivePath;
        const key = normRootKey(path);
        if (chk.checked) {
          if (!state.config.roots.some((r) => normRootKey(r) === key)) {
            state.config.roots.push(path);
          }
        } else {
          state.config.roots = state.config.roots.filter((r) => normRootKey(r) !== key);
        }
        renderFoldersDrawer();
      });
    });

    const presetWrap = $("preset-roots");
    presetWrap.innerHTML = state.presets
      .map((p) => {
        const key = normRootKey(p.path);
        knownKeys.add(key);
        const checked = rootSet.has(key) ? "checked" : "";
        const disabled = p.exists ? "" : "disabled";
        return `
          <label class="preset-item" title="${esc(p.path)}">
            <input type="checkbox" data-preset-path="${esc(p.path)}" ${checked} ${disabled} />
            <div style="min-width:0">
              <div>${esc(p.label)}</div>
              <small>${p.exists ? esc(p.path) : "Папка не найдена"}</small>
            </div>
          </label>
        `;
      })
      .join("");

    presetWrap.querySelectorAll("input[data-preset-path]").forEach((chk) => {
      chk.addEventListener("change", () => {
        const path = chk.dataset.presetPath;
        const key = normRootKey(path);
        if (chk.checked) {
          if (!state.config.roots.some((r) => normRootKey(r) === key)) {
            state.config.roots.push(path);
          }
        } else {
          state.config.roots = state.config.roots.filter((r) => normRootKey(r) !== key);
        }
        renderFoldersDrawer();
      });
    });

    const customWrap = $("custom-roots-list");
    const customRoots = roots.filter((r) => !knownKeys.has(normRootKey(r)));
    customWrap.innerHTML = customRoots
      .map(
        (r) => `
        <span class="root-chip">
          <span>${esc(r)}</span>
          <button type="button" data-remove-root="${esc(r)}" title="Убрать">✕</button>
        </span>
      `
      )
      .join("");
    customWrap.querySelectorAll("button[data-remove-root]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const key = normRootKey(btn.dataset.removeRoot);
        state.config.roots = state.config.roots.filter((r) => normRootKey(r) !== key);
        renderFoldersDrawer();
      });
    });

    // Обновляем селекты во вкладках Сортировка и Файлы
    const sortSel = $("sort-root-select");
    const prevSortVal = sortSel.value;
    sortSel.innerHTML =
      '<option value="__ALL__">Все выбранные папки</option>' +
      roots.map((r) => `<option value="${esc(r)}">${esc(r)}</option>`).join("");
    if ([...sortSel.options].some((o) => o.value === prevSortVal)) {
      sortSel.value = prevSortVal;
    }

    const fileRootSel = $("files-root");
    const prevFileRoot = fileRootSel.value;
    fileRootSel.innerHTML =
      '<option value="">Все папки</option>' +
      roots.map((r) => `<option value="${esc(r)}">${esc(r)}</option>`).join("");
    if ([...fileRootSel.options].some((o) => o.value === prevFileRoot)) {
      fileRootSel.value = prevFileRoot;
    }
  }

  function renderCategorySelect() {
    const sel = $("files-category");
    sel.innerHTML =
      '<option value="">Все категории</option>' +
      state.categories.map((c) => `<option value="${esc(c.key)}">${esc(c.label)}</option>`).join("");
  }

  async function loadConfig() {
    const data = await apiGet("/api/config");
    state.config = data.config;
    state.defaultRoots = data.default_roots || [];
    state.presets = data.presets || [];
    state.backendSupportsDrives = Array.isArray(data.drives);
    state.drives = data.drives || [];
    state.categories = data.categories || [];
    renderFoldersDrawer();
    renderCategorySelect();
  }

  function syncOptionsFromUI() {
    state.config.ignore_hidden = $("chk-ignore-hidden").checked;
    state.config.skip_windows_dir = $("chk-skip-windows").checked;
    state.config.find_duplicates = $("chk-find-dupes").checked;
    state.config.min_dup_size = Number($("sel-min-dup-size").value || 0);
  }

  async function saveConfigFromUI() {
    syncOptionsFromUI();
    const data = await apiPost("/api/config", state.config);
    state.config = data.config;
    state.presets = data.presets || state.presets;
    state.drives = data.drives || state.drives;
    renderFoldersDrawer();
    toast("Настройки папок и дисков сохранены.", "success");
  }

  /* Scanning */
  function setStatusPill(text, cls) {
    const pill = $("status-pill");
    pill.textContent = text;
    pill.className = `status-pill ${cls}`;
  }

  async function startScan() {
    if (!state.config.roots.length) {
      toast("Добавь хотя бы одну папку или диск для сканирования.", "warn");
      $("folders-drawer").classList.remove("hidden");
      return;
    }
    try {
      syncOptionsFromUI();
      await apiPost("/api/config", state.config);
      await apiPost("/api/scan/start", {
        roots: state.config.roots,
        ignore_hidden: state.config.ignore_hidden,
        skip_windows_dir: state.config.skip_windows_dir,
        find_duplicates: state.config.find_duplicates,
        min_dup_size: state.config.min_dup_size,
      });
      $("btn-scan").classList.add("hidden");
      $("btn-scan-pc").classList.add("hidden");
      $("btn-cancel-scan").classList.remove("hidden");
      $("progress-panel").classList.remove("hidden");
      setStatusPill("Сканирование…", "status-running");
      startPolling();
    } catch (err) {
      toast(err.message, "error");
    }
  }

  async function startWholePcScan() {
    if (!state.drives || !state.drives.length) {
      try {
        await loadConfig();
      } catch (err) {
        toast(err.message, "error");
        return;
      }
    }
    const fixedDrives = (state.drives || []).filter((d) => d.drive_type === "fixed").map((d) => d.path);
    const targetDrives = fixedDrives.length ? fixedDrives : (state.drives || []).map((d) => d.path);
    if (!targetDrives.length) {
      if (!state.backendSupportsDrives) {
        toast(
          "Сервер работает на старой версии! Нажми Ctrl+C в терминале и заново запусти: .\\pc-tidy.ps1 serve",
          "warn"
        );
        return;
      }
      // Фолбэк: просим сервер сам определить диски через scope="all_drives"
      try {
        syncOptionsFromUI();
        const res = await apiPost("/api/scan/start", {
          scope: "all_drives",
          ignore_hidden: state.config.ignore_hidden,
          skip_windows_dir: state.config.skip_windows_dir,
          find_duplicates: state.config.find_duplicates,
          min_dup_size: state.config.min_dup_size || 1048576,
        });
        if (res.started) {
          $("btn-scan").classList.add("hidden");
          $("btn-scan-pc").classList.add("hidden");
          $("btn-cancel-scan").classList.remove("hidden");
          $("progress-panel").classList.remove("hidden");
          setStatusPill("Сканирование…", "status-running");
          startPolling();
          return;
        }
      } catch (err) {
        toast(err.message, "error");
        return;
      }
      toast("Не удалось определить локальные диски.", "error");
      return;
    }
    syncOptionsFromUI();
    state.config.roots = targetDrives;
    // Для сканирования всего ПК по умолчанию ставим порог дубликатов 1 МБ, чтобы не хешировать тысячи мелких файлов
    if (!state.config.min_dup_size) {
      state.config.min_dup_size = 1048576;
    }
    renderFoldersDrawer();
    toast(`Запущено сканирование всего ПК: ${targetDrives.join(", ")}`, "info");
    await startScan();
  }

  async function cancelScan() {
    try {
      await apiPost("/api/scan/cancel", {});
      toast("Отмена сканирования…", "warn");
    } catch (err) {
      toast(err.message, "error");
    }
  }

  function fmtDuration(sec) {
    const total = Math.max(0, Math.round(Number(sec || 0)));
    if (total < 60) return `${total} сек.`;
    const mins = Math.floor(total / 60);
    const remSec = total % 60;
    if (mins < 60) return `${mins} мин. ${String(remSec).padStart(2, "0")} сек.`;
    const hrs = Math.floor(mins / 60);
    const remMin = mins % 60;
    return `${hrs} ч. ${String(remMin).padStart(2, "0")} мин.`;
  }

  function startPolling() {
    if (state.pollTimer) clearInterval(state.pollTimer);
    state.pollTimer = setInterval(pollStatus, 250);
    pollStatus();
  }

  async function pollStatus() {
    try {
      const st = await apiGet("/api/scan/status");
      const p = st.progress || {};
      const fill = $("progress-bar-fill");

      if (st.running) {
        $("btn-scan").classList.add("hidden");
        $("btn-scan-pc").classList.add("hidden");
        $("btn-cancel-scan").classList.remove("hidden");
        $("progress-panel").classList.remove("hidden");

        const elapsedText = p.elapsed_sec ? ` · прошло ${fmtDuration(p.elapsed_sec)}` : "";

        if (p.phase === "hashing_partial") {
          const done = Number(p.stage_done || 0);
          const total = Number(p.stage_total || 0);
          const pct = total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0;
          $("progress-phase").textContent = "Быстрая проверка кандидатов (частичный хеш)…";
          fill.classList.remove("indeterminate");
          fill.style.width = `${pct}%`;
          let stats = `${done.toLocaleString("ru-RU")} / ${total.toLocaleString("ru-RU")} файлов (${pct}%)`;
          if (p.cache_hits > 0) stats += ` · кэш: ${p.cache_hits.toLocaleString("ru-RU")}`;
          if (p.eta_sec !== null && p.eta_sec !== undefined && p.eta_sec >= 1) {
            stats += ` · ~${fmtDuration(p.eta_sec)}`;
          }
          stats += elapsedText;
          $("progress-stats").textContent = stats;
        } else if (p.phase === "hashing_full") {
          const done = Number(p.stage_done || 0);
          const total = Number(p.stage_total || 0);
          const bDone = Number(p.hash_bytes_done || 0);
          const bTotal = Number(p.hash_bytes_total || 0);
          const pct = bTotal > 0 ? Math.min(100, Math.round((bDone / bTotal) * 100)) : 0;
          $("progress-phase").textContent = "Сверка дубликатов (SHA-256)…";
          fill.classList.remove("indeterminate");
          fill.style.width = `${pct}%`;
          let stats = `${done.toLocaleString("ru-RU")} / ${total.toLocaleString("ru-RU")} файлов · ${fmtBytes(bDone)} / ${fmtBytes(bTotal)} (${pct}%)`;
          if (p.speed_bps > 0) stats += ` · ${fmtBytes(p.speed_bps)}/с`;
          if (p.duplicates_found_groups > 0) {
            stats += ` · дубл. групп: ${p.duplicates_found_groups.toLocaleString("ru-RU")}`;
          }
          if (p.cache_hits > 0) stats += ` · кэш: ${p.cache_hits.toLocaleString("ru-RU")}`;
          if (p.eta_sec !== null && p.eta_sec !== undefined && p.eta_sec >= 1) {
            stats += ` · ~${fmtDuration(p.eta_sec)}`;
          }
          $("progress-stats").textContent = stats;
        } else if (p.phase === "finalizing") {
          $("progress-phase").textContent = "Сохранение кэша и сборка отчёта…";
          fill.classList.add("indeterminate");
          fill.style.width = "35%";
          $("progress-stats").textContent = `прошло ${fmtDuration(p.elapsed_sec)}`;
        } else {
          $("progress-phase").textContent = "Обход папок и дисков…";
          fill.classList.add("indeterminate");
          fill.style.width = "35%";
          $("progress-stats").textContent = `${Number(p.files_scanned || 0).toLocaleString("ru-RU")} файлов · ${Number(p.dirs_scanned || 0).toLocaleString("ru-RU")} папок · ${fmtBytes(p.bytes_scanned)} · ${fmtDuration(p.elapsed_sec)}`;
        }
        const pathLabel = p.current_path
          ? (p.current_file_size > 0 ? `${p.current_path} (${fmtBytes(p.current_file_size)})` : p.current_path)
          : "";
        $("progress-path").textContent = pathLabel;
        return;
      }

      if (state.pollTimer) {
        clearInterval(state.pollTimer);
        state.pollTimer = null;
      }
      $("btn-scan").classList.remove("hidden");
      $("btn-scan-pc").classList.remove("hidden");
      $("btn-cancel-scan").classList.add("hidden");
      $("progress-panel").classList.add("hidden");

      if (p.phase === "error") {
        setStatusPill("Ошибка сканирования", "status-error");
        if (st.error) toast(st.error.split("\n")[0], "error");
      } else if (p.phase === "cancelled") {
        setStatusPill("Сканирование отменено", "status-idle");
      } else if (st.has_report) {
        setStatusPill("Отчёт актуален", "status-done");
        await loadReport();
      }
    } catch (err) {
      if (state.pollTimer) {
        clearInterval(state.pollTimer);
        state.pollTimer = null;
      }
      toast(err.message, "error");
    }
  }

  /* Report & Overview */
  async function loadReport() {
    const data = await apiGet("/api/report");
    if (!data.has_report || !data.report) {
      state.report = null;
      $("overview-empty").classList.remove("hidden");
      $("overview-data").classList.add("hidden");
      $("badge-dupes").textContent = "0";
      return;
    }
    state.report = data.report;
    $("overview-empty").classList.add("hidden");
    $("overview-data").classList.remove("hidden");
    renderOverview();
    renderDuplicates();
    if (state.activeTab === "files") loadFiles();
  }

  function renderDonut(categories, totalBytes) {
    const size = 190;
    const cx = size / 2;
    const cy = size / 2;
    const r = 68;
    const circumference = 2 * Math.PI * r;
    let offset = 0;

    let circles = `<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="#0f172a" stroke-width="26"></circle>`;
    if (totalBytes > 0) {
      categories.forEach((cat) => {
        const frac = cat.bytes / totalBytes;
        const dash = frac * circumference;
        circles += `<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="${esc(cat.color)}" stroke-width="26" stroke-dasharray="${dash} ${circumference}" stroke-dashoffset="${-offset}" transform="rotate(-90 ${cx} ${cy})" style="cursor:pointer" data-cat="${esc(cat.key)}"></circle>`;
        offset += dash;
      });
    }

    $("chart-categories-svg").innerHTML = `
      <svg viewBox="0 0 ${size} ${size}" width="190" height="190" role="img" aria-label="Диаграмма категорий">
        ${circles}
        <text x="${cx}" y="${cy - 4}" text-anchor="middle" fill="#f1f5f9" font-size="16" font-weight="700">${esc(fmtBytes(totalBytes))}</text>
        <text x="${cx}" y="${cy + 14}" text-anchor="middle" fill="#94a3b8" font-size="11">всего</text>
      </svg>
    `;
    $("chart-categories-svg").querySelectorAll("circle[data-cat]").forEach((c) => {
      c.addEventListener("click", () => jumpToCategory(c.dataset.cat));
    });

    $("chart-categories-legend").innerHTML = categories
      .map(
        (cat) => `
        <div class="legend-item" data-cat="${esc(cat.key)}">
          <div class="legend-left">
            <span class="legend-dot" style="background:${esc(cat.color)}"></span>
            <span>${esc(cat.label)}</span>
          </div>
          <span class="muted">${esc(fmtBytes(cat.bytes))} (${cat.share}%)</span>
        </div>
      `
      )
      .join("");
    $("chart-categories-legend").querySelectorAll(".legend-item").forEach((item) => {
      item.addEventListener("click", () => jumpToCategory(item.dataset.cat));
    });
  }

  function jumpToCategory(catKey) {
    state.filesQuery.category = catKey;
    state.filesQuery.page = 1;
    $("files-category").value = catKey;
    switchTab("files");
  }

  function renderOverview() {
    const r = state.report;
    const s = r.summary;

    $("kpi-files").textContent = s.total_files.toLocaleString("ru-RU");
    $("kpi-duration").textContent = `За ${r.duration_sec} сек.`;
    $("kpi-bytes").textContent = fmtBytes(s.total_bytes);
    $("kpi-roots-hint").textContent = `Папок: ${r.roots.length}`;
    $("kpi-dupes-bytes").textContent = fmtBytes(s.duplicate_wasted_bytes);
    $("kpi-dupes-count").textContent = `${s.duplicate_groups} групп (${s.duplicate_extra_files} лишн.)`;
    $("kpi-stale-count").textContent = s.stale_files_count.toLocaleString("ru-RU");
    $("kpi-stale-bytes").textContent = fmtBytes(s.stale_bytes);
    $("kpi-empty-files").textContent = s.empty_files_count.toLocaleString("ru-RU");
    $("kpi-empty-dirs").textContent = `${s.empty_dirs_count} пустых папок`;
    $("badge-dupes").textContent = String(s.duplicate_groups);

    renderDonut(r.categories || [], s.total_bytes);

    const maxAgeBytes = Math.max(1, ...(r.age_buckets || []).map((b) => b.bytes));
    $("chart-age-bars").innerHTML = (r.age_buckets || [])
      .map((b) => {
        const pct = Math.round((b.bytes / maxAgeBytes) * 100);
        return `
          <div class="bar-row">
            <span>${esc(b.label)}</span>
            <div class="bar-track"><div class="bar-fill" style="width:${pct}%"></div></div>
            <span class="bar-val">${b.count} · ${esc(fmtBytes(b.bytes))}</span>
          </div>
        `;
      })
      .join("");

    const folders = (r.top_folders || []).slice(0, 20);
    const maxFolder = Math.max(1, ...folders.map((f) => f.size));
    $("top-folders-list").innerHTML = folders.length
      ? folders
          .map((f) => {
            const pct = Math.round((f.size / maxFolder) * 100);
            return `
              <div class="folder-row">
                <div class="folder-row-top">
                  <span class="folder-path" title="${esc(f.path)}">${esc(f.path)}</span>
                  <span class="muted">${esc(fmtBytes(f.size))} (${f.count})</span>
                </div>
                <div class="bar-track"><div class="bar-fill" style="width:${pct}%; background:#818cf8"></div></div>
              </div>
            `;
          })
          .join("")
      : '<div class="muted">Нет данных по папкам.</div>';

    const errs = r.errors || [];
    $("errors-badge").textContent = `${errs.length}`;
    $("errors-list").innerHTML = errs.length
      ? errs
          .map(
            (e) => `<div class="error-item"><strong>${esc(e.path)}</strong><span>${esc(e.error)}</span></div>`
          )
          .join("")
      : '<div class="muted">Ошибок доступа не обнаружено.</div>';

    const tbody = $("top-files-tbody");
    tbody.innerHTML = (r.top_files || [])
      .map(
        (f) => `
        <tr>
          <td>
            <div>${esc(f.name)}</div>
            <div class="cell-path" title="${esc(f.path)}">${esc(f.path)}</div>
          </td>
          <td><span class="badge">${esc(f.category_label)}</span></td>
          <td>${esc(fmtBytes(f.size))}</td>
          <td>${esc(fmtDate(f.mtime))}</td>
          <td class="col-actions">${renderRowActions(f.path, f.name)}</td>
        </tr>
      `
      )
      .join("");
    bindRowActions(tbody);
  }

  function renderRowActions(path, name) {
    return `
      <button class="btn-row" data-act="reveal" data-path="${esc(path)}" title="Показать в Проводнике">📂</button>
      <button class="btn-row" data-act="rename" data-path="${esc(path)}" data-name="${esc(name)}" title="Переименовать">✏️</button>
      <button class="btn-row" data-act="move" data-path="${esc(path)}" title="Переместить">➜</button>
      <button class="btn-row danger" data-act="delete" data-path="${esc(path)}" data-name="${esc(name)}" title="Удалить">🗑</button>
    `;
  }

  function bindRowActions(container) {
    container.querySelectorAll("button[data-act]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const act = btn.dataset.act;
        const path = btn.dataset.path;
        const name = btn.dataset.name || "";

        if (act === "reveal") {
          try {
            await apiPost("/api/files/reveal", { path });
          } catch (err) {
            toast(err.message, "error");
          }
        } else if (act === "rename") {
          openModal({
            title: "Переименовать файл",
            bodyHtml: `<div>Текущий путь: <div class="cell-path">${esc(path)}</div></div><input id="modal-rename-input" type="text" value="${esc(name)}" />`,
            confirmLabel: "Переименовать",
            confirmClass: "btn-primary",
            onConfirm: async () => {
              const newName = $("modal-rename-input").value.trim();
              const res = await apiPost("/api/files/rename", { path, new_name: newName });
              toast("Файл переименован.", "success", "Откатить", () => undoBatchById(res.batch_id));
              await loadReport();
            },
          });
        } else if (act === "move") {
          openMoveModal([path]);
        } else if (act === "delete") {
          openDeleteModal([path], "recycle", `Удалить «${name}»?`);
        }
      });
    });
  }

  function openMoveModal(paths) {
    openModal({
      title: `Переместить (${paths.length} шт.)`,
      bodyHtml: `<div>Укажи папку назначения:</div><input id="modal-move-input" type="text" placeholder="Например, C:\\Users\\...\\Archive" />`,
      confirmLabel: "Переместить",
      confirmClass: "btn-primary",
      onConfirm: async () => {
        const dst = $("modal-move-input").value.trim();
        const res = await apiPost("/api/files/move", { paths, destination_dir: dst });
        const movedCount = (res.moved || []).length;
        const failCount = (res.failed || []).length;
        toast(
          `Перемещено: ${movedCount}${failCount ? `, ошибок: ${failCount}` : ""}.`,
          failCount ? "warn" : "success",
          movedCount > 0 ? "Откатить" : null,
          movedCount > 0 ? () => undoBatchById(res.batch_id) : null
        );
        state.filesSelected.clear();
        await loadReport();
      },
    });
  }

  function openDeleteModal(paths, mode, customTitle = null, totalBytes = null) {
    const isPerm = mode === "permanent";
    const sizeText = totalBytes !== null ? ` (${fmtBytes(totalBytes)})` : "";
    openModal({
      title: customTitle || (isPerm ? "Удалить файлы навсегда?" : "Переместить в Корзину?"),
      bodyHtml: isPerm
        ? `<p>Выбрано объектов: <strong>${paths.length}</strong>${esc(sizeText)}.</p><p style="color:#fca5a5"><strong>Внимание:</strong> файлы будут удалены без возможности восстановления и мимо Корзины.</p>`
        : `<p>Выбрано объектов: <strong>${paths.length}</strong>${esc(sizeText)}.</p><p class="muted">Файлы будут отправлены в Корзину Windows.</p>`,
      confirmLabel: isPerm ? "Удалить навсегда" : "В Корзину",
      confirmClass: isPerm ? "btn-danger" : "btn-warn",
      onConfirm: async () => {
        const res = await apiPost("/api/files/delete", { paths, mode });
        const okCount = (res.deleted || []).length;
        const failCount = (res.failed || []).length;
        toast(
          `Удалено: ${okCount} (${fmtBytes(res.freed_bytes)})${failCount ? `, ошибок: ${failCount}` : ""}.`,
          failCount ? "warn" : "success"
        );
        paths.forEach((p) => {
          state.dupSelected.delete(p);
          state.filesSelected.delete(p);
        });
        await loadReport();
      },
    });
  }

  /* Duplicates */
  function updateDupSelectionInfo() {
    const count = state.dupSelected.size;
    let totalBytes = 0;
    if (state.report) {
      for (const g of state.report.duplicates || []) {
        for (const f of g.files) {
          if (state.dupSelected.has(f.path)) totalBytes += f.size;
        }
      }
    }
    $("dupes-selected-info").textContent = count
      ? `Выбрано к удалению: ${count} шт. (${fmtBytes(totalBytes)})`
      : "";
    $("btn-dup-recycle").disabled = count === 0;
    $("btn-dup-permanent").disabled = count === 0;
  }

  function renderDuplicates() {
    const wrap = $("duplicates-container");
    if (!state.report) {
      $("dupes-summary").textContent = "Нет данных. Сначала выполни сканирование.";
      wrap.innerHTML = "";
      updateDupSelectionInfo();
      return;
    }

    const groups = state.report.duplicates || [];
    const s = state.report.summary;
    const truncNote = state.report.duplicates_truncated
      ? ` (показаны топ-${groups.length} самых тяжёлых)`
      : "";
    $("dupes-summary").textContent = groups.length
      ? `Найдено групп: ${s.duplicate_groups}${truncNote} · Лишних копий: ${s.duplicate_extra_files} · Можно освободить: ${fmtBytes(s.duplicate_wasted_bytes)}`
      : "Дубликаты не найдены!";

    wrap.innerHTML = groups
      .map(
        (g) => `
        <div class="dup-group">
          <div class="dup-group-head">
            <div>
              <strong>${esc(fmtBytes(g.size))}</strong> × ${g.count} копий
              <span class="muted">· лишних: ${esc(fmtBytes(g.wasted_bytes))}</span>
            </div>
            <span class="muted" title="${esc(g.hash)}">SHA-256: ${esc(g.hash.slice(0, 12))}…</span>
          </div>
          ${g.files
            .map((f) => {
              const checked = state.dupSelected.has(f.path) ? "checked" : "";
              return `
                <div class="dup-file-row">
                  <div class="dup-file-left">
                    <input type="checkbox" data-dup-path="${esc(f.path)}" ${checked} />
                    <div class="dup-file-meta">
                      <div>${esc(f.name)} <span class="badge">${esc(fmtDate(f.mtime))}</span></div>
                      <div class="dup-file-path" title="${esc(f.path)}">${esc(f.path)}</div>
                    </div>
                  </div>
                  <button class="btn-row" data-reveal-path="${esc(f.path)}" title="Открыть в Проводнике">📂</button>
                </div>
              `;
            })
            .join("")}
        </div>
      `
      )
      .join("");

    wrap.querySelectorAll("input[data-dup-path]").forEach((chk) => {
      chk.addEventListener("change", () => {
        if (chk.checked) state.dupSelected.add(chk.dataset.dupPath);
        else state.dupSelected.delete(chk.dataset.dupPath);
        updateDupSelectionInfo();
      });
    });

    wrap.querySelectorAll("button[data-reveal-path]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        try {
          await apiPost("/api/files/reveal", { path: btn.dataset.revealPath });
        } catch (err) {
          toast(err.message, "error");
        }
      });
    });

    updateDupSelectionInfo();
  }

  function autoSelectDuplicates(keepMode) {
    if (!state.report) return;
    state.dupSelected.clear();
    for (const g of state.report.duplicates || []) {
      const files = [...g.files];
      if (files.length < 2) continue;
      if (keepMode === "oldest") {
        files.sort((a, b) => a.mtime - b.mtime || a.path.localeCompare(b.path));
      } else if (keepMode === "newest") {
        files.sort((a, b) => b.mtime - a.mtime || a.path.localeCompare(b.path));
      } else if (keepMode === "shortest") {
        files.sort((a, b) => a.path.length - b.path.length || a.mtime - b.mtime);
      }
      // Оставляем первый (index 0), остальные отмечаем на удаление
      for (let i = 1; i < files.length; i += 1) {
        state.dupSelected.add(files[i].path);
      }
    }
    renderDuplicates();
  }

  /* Sort */
  async function previewSort() {
    const selRoot = $("sort-root-select").value;
    const roots = selRoot === "__ALL__" ? state.config.roots : [selRoot];
    if (!roots.length) {
      toast("Сначала добавь папки.", "warn");
      return;
    }
    try {
      const plan = await apiPost("/api/sort/preview", {
        roots,
        strategy: $("sort-strategy").value,
        recursive: $("sort-recursive").checked,
        target_dir: $("sort-target-dir").value.trim() || null,
        stale_only_days: $("sort-stale-days").value || null,
        ignore_hidden: state.config.ignore_hidden,
      });
      state.sortPlan = plan;
      state.sortSelected = new Set(plan.items.map((it) => it.index));
      renderSortPreview();
    } catch (err) {
      toast(err.message, "error");
    }
  }

  function renderSortPreview() {
    const plan = state.sortPlan;
    const card = $("sort-preview-card");
    if (!plan) {
      card.classList.add("hidden");
      return;
    }
    card.classList.remove("hidden");
    $("sort-plan-summary").textContent =
      `К перемещению: ${plan.total_files} шт. (${fmtBytes(plan.total_bytes)}) · Уже на месте: ${plan.skipped_already_sorted} · Конфликтов переименовано: ${plan.collisions_count}`;
    $("btn-sort-apply").disabled = state.sortSelected.size === 0;

    const tbody = $("sort-preview-tbody");
    tbody.innerHTML = plan.items
      .map((it) => {
        const checked = state.sortSelected.has(it.index) ? "checked" : "";
        const colBadge = it.collision_resolved
          ? '<span class="badge badge-collision">Конфликт → (N)</span>'
          : "";
        return `
          <tr>
            <td class="col-check"><input type="checkbox" data-sort-idx="${it.index}" ${checked} /></td>
            <td>${esc(it.name)}${colBadge}</td>
            <td>
              <div class="cell-path" title="${esc(it.src)}">От: ${esc(it.src)}</div>
              <div class="cell-path" style="color:#7dd3fc" title="${esc(it.dst)}">В: ${esc(it.dst)}</div>
            </td>
            <td><span class="badge">${esc(it.category_label)}</span></td>
            <td>${esc(fmtBytes(it.size))}</td>
          </tr>
        `;
      })
      .join("");

    tbody.querySelectorAll("input[data-sort-idx]").forEach((chk) => {
      chk.addEventListener("change", () => {
        const idx = Number(chk.dataset.sortIdx);
        if (chk.checked) state.sortSelected.add(idx);
        else state.sortSelected.delete(idx);
        $("btn-sort-apply").disabled = state.sortSelected.size === 0;
      });
    });
  }

  function confirmApplySort() {
    if (!state.sortPlan) return;
    const chosen = state.sortPlan.items.filter((it) => state.sortSelected.has(it.index));
    if (!chosen.length) return;
    openModal({
      title: "Применить сортировку?",
      bodyHtml: `<p>Будет перемещено файлов: <strong>${chosen.length}</strong>.</p><p class="muted">Операцию можно полностью откатить во вкладке «Журнал и откат».</p>`,
      confirmLabel: "Применить",
      confirmClass: "btn-warn",
      onConfirm: async () => {
        const res = await apiPost("/api/sort/apply", {
          items: chosen,
          cleanup_empty_dirs: $("sort-cleanup-empty").checked,
          roots: state.sortPlan.roots,
        });
        const okCount = (res.moved || []).length;
        const failCount = (res.failed || []).length;
        toast(
          `Отсортировано: ${okCount}${failCount ? `, ошибок: ${failCount}` : ""}.`,
          failCount ? "warn" : "success",
          okCount > 0 ? "Откатить" : null,
          okCount > 0 ? () => undoBatchById(res.batch_id) : null
        );
        state.sortPlan = null;
        state.sortSelected.clear();
        renderSortPreview();
        await loadReport();
      },
    });
  }

  /* Files */
  async function loadFiles() {
    const q = state.filesQuery;
    const params = new URLSearchParams({
      q: q.q,
      root: q.root,
      category: q.category,
      min_size: String(q.min_size),
      min_age_days: String(q.min_age_days),
      empty_only: q.empty_only ? "1" : "0",
      sort_by: q.sort_by,
      sort_dir: q.sort_dir,
      page: String(q.page),
      page_size: String(q.page_size),
    });
    const data = await apiGet(`/api/files?${params.toString()}`);
    state.filesItems = data.items || [];
    state.filesQuery.page = data.page;

    $("files-total-label").textContent = `Найдено: ${data.total.toLocaleString("ru-RU")} (${fmtBytes(data.total_bytes)})`;
    $("files-page-label").textContent = `${data.page} / ${data.total_pages}`;
    $("btn-page-prev").disabled = data.page <= 1;
    $("btn-page-next").disabled = data.page >= data.total_pages;

    const tbody = $("files-tbody");
    tbody.innerHTML = state.filesItems.length
      ? state.filesItems
          .map((f) => {
            const checked = state.filesSelected.has(f.path) ? "checked" : "";
            return `
              <tr>
                <td class="col-check"><input type="checkbox" data-file-check="${esc(f.path)}" ${checked} /></td>
                <td>
                  <div>${esc(f.name)}</div>
                  <div class="cell-path" title="${esc(f.path)}">${esc(f.path)}</div>
                </td>
                <td><span class="badge">${esc(f.category_label)}</span></td>
                <td>${esc(fmtBytes(f.size))}</td>
                <td>${esc(fmtDate(f.mtime))}</td>
                <td class="col-actions">${renderRowActions(f.path, f.name)}</td>
              </tr>
            `;
          })
          .join("")
      : '<tr><td colspan="6" class="muted" style="text-align:center;padding:24px">Нет файлов по текущему фильтру.</td></tr>';

    tbody.querySelectorAll("input[data-file-check]").forEach((chk) => {
      chk.addEventListener("change", () => {
        if (chk.checked) state.filesSelected.add(chk.dataset.fileCheck);
        else state.filesSelected.delete(chk.dataset.fileCheck);
        updateFilesBulkBar();
      });
    });

    bindRowActions(tbody);
    updateFilesBulkBar();
  }

  function updateFilesBulkBar() {
    const count = state.filesSelected.size;
    $("files-bulk-bar").classList.toggle("hidden", count === 0);
    $("files-bulk-count").textContent = `Выбрано: ${count}`;
  }

  /* History & Undo */
  const ACTION_LABELS = {
    sort: "Сортировка",
    rename: "Переименование",
    move: "Перемещение",
    delete_recycle: "Удаление (Корзина)",
    delete_permanent: "Удаление (навсегда)",
  };

  const STATUS_LABELS = {
    completed: ["Выполнено", "badge-done"],
    partial: ["Частично", "badge-collision"],
    failed: ["Ошибка", ""],
    reverted: ["Откачено", "badge-reverted"],
    partial_revert: ["Частичный откат", "badge-collision"],
  };

  async function undoBatchById(batchId) {
    try {
      const res = await apiPost("/api/history/undo", { batch_id: batchId });
      const ok = (res.reverted || []).length;
      const fail = (res.failed || []).length;
      toast(
        `Откат #${batchId}: возвращено ${ok}${fail ? `, ошибок: ${fail}` : ""}.`,
        fail ? "warn" : "success"
      );
      await loadReport();
      await loadHistory();
    } catch (err) {
      toast(err.message, "error");
    }
  }

  async function loadHistory() {
    try {
      const data = await apiGet("/api/history?limit=50");
      const wrap = $("history-container");
      const batches = data.batches || [];
      if (!batches.length) {
        wrap.innerHTML = '<div class="muted">Журнал операций пока пуст.</div>';
        return;
      }

      wrap.innerHTML = batches
        .map((b) => {
          const [stText, stCls] = STATUS_LABELS[b.status] || [b.status, ""];
          const canUndo = b.undoable && b.status !== "reverted" && b.status !== "failed";
          return `
            <div class="history-item">
              <div class="history-item-head">
                <div>
                  <strong>#${b.id} · ${esc(ACTION_LABELS[b.action] || b.action)}</strong>
                  <span class="badge ${stCls}" style="margin-left:6px">${esc(stText)}</span>
                  <div class="muted">${esc(fmtDateTime(b.created_at))} — ${esc(b.summary)} (${fmtBytes(b.total_bytes)})</div>
                </div>
                <div class="toolbar-actions">
                  <button class="btn btn-secondary btn-sm" data-hist-toggle="${b.id}" type="button">Детали (${b.total_items})</button>
                  ${canUndo ? `<button class="btn btn-warn btn-sm" data-hist-undo="${b.id}" type="button">Откатить</button>` : ""}
                </div>
              </div>
              <div id="hist-details-${b.id}" class="history-details hidden"></div>
            </div>
          `;
        })
        .join("");

      wrap.querySelectorAll("button[data-hist-undo]").forEach((btn) => {
        btn.addEventListener("click", () => {
          const id = Number(btn.dataset.histUndo);
          openModal({
            title: `Откатить операцию #${id}?`,
            bodyHtml: `<p>Файлы будут возвращены на исходные пути (в обратном порядке).</p>`,
            confirmLabel: "Откатить",
            confirmClass: "btn-warn",
            onConfirm: () => undoBatchById(id),
          });
        });
      });

      wrap.querySelectorAll("button[data-hist-toggle]").forEach((btn) => {
        btn.addEventListener("click", async () => {
          const id = Number(btn.dataset.histToggle);
          const box = $(`hist-details-${id}`);
          if (!box.classList.contains("hidden")) {
            box.classList.add("hidden");
            return;
          }
          const detail = await apiGet(`/api/history?batch_id=${id}`);
          const items = (detail.batch && detail.batch.items) || [];
          box.innerHTML = items.length
            ? items
                .slice(0, 100)
                .map(
                  (it) =>
                    `<div>[${esc(it.status)}] ${esc(it.src_path)}${it.dst_path ? ` → ${esc(it.dst_path)}` : ""}${it.error ? ` <span style="color:#fca5a5">(${esc(it.error)})</span>` : ""}</div>`
                )
                .join("") +
              (items.length > 100 ? `<div class="muted">…и ещё ${items.length - 100} записей</div>` : "")
            : "<div>Нет элементов.</div>";
          box.classList.remove("hidden");
        });
      });
    } catch (err) {
      toast(err.message, "error");
    }
  }

  /* Bind global UI events */
  function bindEvents() {
    document.querySelectorAll(".tab").forEach((btn) => {
      btn.addEventListener("click", () => switchTab(btn.dataset.tab));
    });

    $("btn-toggle-folders").addEventListener("click", () => {
      $("folders-drawer").classList.toggle("hidden");
    });

    $("btn-add-root").addEventListener("click", () => {
      const val = $("input-custom-root").value.trim();
      if (!val) return;
      const key = normRootKey(val);
      if (!state.config.roots.some((r) => normRootKey(r) === key)) {
        state.config.roots.push(val);
        renderFoldersDrawer();
      }
      $("input-custom-root").value = "";
    });

    $("btn-select-all-drives").addEventListener("click", () => {
      const fixed = (state.drives || []).filter((d) => d.drive_type === "fixed").map((d) => d.path);
      state.config.roots = fixed.length ? fixed : (state.drives || []).map((d) => d.path);
      if (!state.config.min_dup_size) state.config.min_dup_size = 1048576;
      renderFoldersDrawer();
    });

    $("btn-reset-default-roots").addEventListener("click", () => {
      state.config.roots = [...state.defaultRoots];
      state.config.min_dup_size = 0;
      renderFoldersDrawer();
    });

    $("btn-save-config").addEventListener("click", () => {
      saveConfigFromUI().catch((e) => toast(e.message, "error"));
    });

    $("btn-scan").addEventListener("click", startScan);
    $("btn-scan-empty").addEventListener("click", startScan);
    $("btn-scan-pc").addEventListener("click", startWholePcScan);
    $("btn-scan-pc-empty").addEventListener("click", startWholePcScan);
    $("btn-cancel-scan").addEventListener("click", cancelScan);

    // Duplicates buttons
    $("btn-dup-keep-oldest").addEventListener("click", () => autoSelectDuplicates("oldest"));
    $("btn-dup-keep-newest").addEventListener("click", () => autoSelectDuplicates("newest"));
    $("btn-dup-keep-shortest").addEventListener("click", () => autoSelectDuplicates("shortest"));
    $("btn-dup-clear").addEventListener("click", () => {
      state.dupSelected.clear();
      renderDuplicates();
    });
    $("btn-dup-recycle").addEventListener("click", () => {
      const paths = [...state.dupSelected];
      if (!paths.length) return;
      openDeleteModal(paths, "recycle");
    });
    $("btn-dup-permanent").addEventListener("click", () => {
      const paths = [...state.dupSelected];
      if (!paths.length) return;
      openDeleteModal(paths, "permanent");
    });

    // Sort buttons
    $("btn-sort-preview").addEventListener("click", previewSort);
    $("btn-sort-apply").addEventListener("click", confirmApplySort);
    $("btn-sort-select-all").addEventListener("click", () => {
      if (!state.sortPlan) return;
      state.sortSelected = new Set(state.sortPlan.items.map((i) => i.index));
      renderSortPreview();
    });
    $("btn-sort-select-none").addEventListener("click", () => {
      state.sortSelected.clear();
      renderSortPreview();
    });

    // Files filters
    let searchTimer = null;
    $("files-search").addEventListener("input", (e) => {
      clearTimeout(searchTimer);
      searchTimer = setTimeout(() => {
        state.filesQuery.q = e.target.value;
        state.filesQuery.page = 1;
        loadFiles();
      }, 220);
    });
    $("files-root").addEventListener("change", (e) => {
      state.filesQuery.root = e.target.value;
      state.filesQuery.page = 1;
      loadFiles();
    });
    $("files-category").addEventListener("change", (e) => {
      state.filesQuery.category = e.target.value;
      state.filesQuery.page = 1;
      loadFiles();
    });
    $("files-min-size").addEventListener("change", (e) => {
      state.filesQuery.min_size = Number(e.target.value || 0);
      state.filesQuery.page = 1;
      loadFiles();
    });
    $("files-age").addEventListener("change", (e) => {
      state.filesQuery.min_age_days = Number(e.target.value || 0);
      state.filesQuery.page = 1;
      loadFiles();
    });
    $("files-empty-only").addEventListener("change", (e) => {
      state.filesQuery.empty_only = e.target.checked;
      state.filesQuery.page = 1;
      loadFiles();
    });

    document.querySelectorAll("#tab-files th.sortable").forEach((th) => {
      th.addEventListener("click", () => {
        const key = th.dataset.sort;
        if (state.filesQuery.sort_by === key) {
          state.filesQuery.sort_dir = state.filesQuery.sort_dir === "desc" ? "asc" : "desc";
        } else {
          state.filesQuery.sort_by = key;
          state.filesQuery.sort_dir = key === "size" || key === "mtime" ? "desc" : "asc";
        }
        loadFiles();
      });
    });

    $("btn-page-prev").addEventListener("click", () => {
      if (state.filesQuery.page > 1) {
        state.filesQuery.page -= 1;
        loadFiles();
      }
    });
    $("btn-page-next").addEventListener("click", () => {
      state.filesQuery.page += 1;
      loadFiles();
    });

    $("files-check-all").addEventListener("change", (e) => {
      state.filesItems.forEach((f) => {
        if (e.target.checked) state.filesSelected.add(f.path);
        else state.filesSelected.delete(f.path);
      });
      loadFiles();
    });

    $("btn-files-bulk-move").addEventListener("click", () => {
      const paths = [...state.filesSelected];
      if (paths.length) openMoveModal(paths);
    });
    $("btn-files-bulk-recycle").addEventListener("click", () => {
      const paths = [...state.filesSelected];
      if (paths.length) openDeleteModal(paths, "recycle");
    });
    $("btn-files-bulk-permanent").addEventListener("click", () => {
      const paths = [...state.filesSelected];
      if (paths.length) openDeleteModal(paths, "permanent");
    });
    $("btn-files-bulk-clear").addEventListener("click", () => {
      state.filesSelected.clear();
      $("files-check-all").checked = false;
      loadFiles();
    });

    // History
    $("btn-history-refresh").addEventListener("click", loadHistory);

    // Modal
    $("modal-close").addEventListener("click", closeModal);
    $("modal-cancel").addEventListener("click", closeModal);
    $("modal-overlay").addEventListener("click", (e) => {
      if (e.target === $("modal-overlay")) closeModal();
    });
    $("modal-confirm").addEventListener("click", async () => {
      const fn = state.modalConfirmHandler;
      closeModal();
      if (typeof fn === "function") {
        try {
          await fn();
        } catch (err) {
          toast(err.message, "error");
        }
      }
    });
  }

  async function init() {
    bindEvents();
    try {
      await loadConfig();
      const st = await apiGet("/api/scan/status");
      if (st.running) {
        startPolling();
      } else if (st.has_report) {
        await loadReport();
        setStatusPill("Отчёт актуален", "status-done");
      }
    } catch (err) {
      toast(err.message, "error");
    }
  }

  document.addEventListener("DOMContentLoaded", init);
})();
