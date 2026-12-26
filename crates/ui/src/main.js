import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./style.css";
import { version } from "../package.json";

const iconPaths = {
  history: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="m19.4 15 .1.1 1.4 1.1-1.4 2.4-1.7-.6a8 8 0 0 1-1.6.9l-.3 1.8h-2.8l-.3-1.8a8 8 0 0 1-1.6-.9l-1.7.6-1.4-2.4L7.5 15a8 8 0 0 1 0-1.9L6.1 12l1.4-2.4 1.7.6a8 8 0 0 1 1.6-.9l.3-1.8h2.8l.3 1.8a8 8 0 0 1 1.6.9l1.7-.6 1.4 2.4-1.4 1.1a8 8 0 0 1-.1 1.9Z"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>',
  refresh: '<path d="M20 7v5h-5M4 17v-5h5"/><path d="M5.6 9A7 7 0 0 1 17.4 6L20 12M4 12l2.6 6A7 7 0 0 0 18.4 15"/>',
  check: '<path d="m5 12 4 4L19 6"/>',
  command: '<path d="M9 7V5a2 2 0 1 0-2 2h10a2 2 0 1 0-2-2v14a2 2 0 1 0 2-2H7a2 2 0 1 0 2 2V7Z"/>',
  folder: '<path d="M3 7.5A1.5 1.5 0 0 1 4.5 6H10l2 2h7.5A1.5 1.5 0 0 1 21 9.5v8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5Z"/>',
  calendar: '<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M16 3v4M8 3v4M3 10h18"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>',
  monitor: '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/>',
  moon: '<path d="M20.9 13A9 9 0 0 1 11 3.1 9 9 0 1 0 20.9 13Z"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4M2 12h2m16 0h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
  chevron: '<path d="m9 18 6-6-6-6"/>',
  chevronDown: '<path d="m6 9 6 6 6-6"/>',
  arrowLeft: '<path d="m15 18-6-6 6-6"/>',
  arrowRight: '<path d="m9 18 6-6-6-6"/>',
  copy: '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h3"/>',
  bell: '<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10 21a2 2 0 0 0 4 0"/>',
  bolt: '<path fill="currentColor" stroke="none" d="M13 2 3.5 14H11l-1 8 10.5-12H13l0-8Z"/>',
  close: '<path d="M6 6l12 12M18 6 6 18"/>',
  terminal: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 9 3 3-3 3M13 15h4"/>',
  output: '<path d="M4 5h16v14H4z"/><path d="M8 9h8M8 13h5"/>',
  external: '<path d="M14 5h5v5"/><path d="M19 5 10 14"/><path d="M17 13v5a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1h5"/>',
  more: '<circle cx="6" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="18" cy="12" r="1.2"/>',
  pencil: '<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z"/>',
  trash: '<path d="M4 7h16"/><path d="M9 7V5h6v2"/><path d="M18 7l-1 13H7L6 7"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
};

const icon = (name, size = 18) => `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${iconPaths[name]}</svg>`;
const periods = [
  { id: "7", label: "Last 7 days" },
  { id: "30", label: "Last 30 days" },
  { id: "all", label: "All time" },
];
const pageSize = 7;
const state = {
  records: [],
  selectedId: null,
  period: "7",
  periodOpen: false,
  page: 1,
  screen: "history",
  loading: true,
  error: null,
  location: null,
  themePreference: localStorage.getItem("devnotify-theme") || "dark",
  detailDismissed: false,
  settings: null,
  settingsError: "",
  settingsNotice: "",
  selectedGroupId: null,
  groupMenu: null,
  draft: null,
  addingGroup: false,
  renamingId: null,
};
const app = document.querySelector("#app");

function tauriAvailable() {
  return "__TAURI_INTERNALS__" in window || "__TAURI__" in window;
}

function setTheme(preference, persist = true) {
  state.themePreference = preference;
  const effectiveTheme = preference === "system"
    ? (window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light")
    : preference;
  document.documentElement.dataset.theme = effectiveTheme;
  if (persist) localStorage.setItem("devnotify-theme", preference);
}

setTheme(state.themePreference, false);
window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if (state.themePreference === "system") setTheme("system", false);
});

function esc(value = "") {
  return String(value).replace(/[&<>"']/g, (char) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[char]);
}

function formatDetailDate(timestamp) {
  if (!timestamp) return "Unknown date";
  const date = new Date(timestamp);
  const day = new Intl.DateTimeFormat("en-US", { month: "short", day: "numeric", year: "numeric" }).format(date);
  const time = new Intl.DateTimeFormat("en-US", { hour: "numeric", minute: "2-digit" }).format(date);
  return `${day} • ${time}`;
}

function formatClock(timestamp) {
  if (!timestamp) return "—";
  const date = new Date(timestamp);
  const time = new Intl.DateTimeFormat("en-US", { hour: "numeric", minute: "2-digit" }).format(date);
  if (date.toDateString() === new Date().toDateString()) return time;
  const day = new Intl.DateTimeFormat("en-US", { month: "short", day: "numeric" }).format(date);
  return `${day}, ${time}`;
}

function relativeDate(timestamp) {
  const elapsed = Math.max(0, Date.now() - timestamp);
  const minutes = Math.floor(elapsed / 60_000);
  if (minutes < 1) return "Just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days}d ago`;
  return new Intl.DateTimeFormat("en-US", { month: "short", day: "numeric" }).format(new Date(timestamp));
}

function formatDuration(ms) {
  const safe = Math.max(0, Number(ms) || 0);
  if (safe < 1000) return `${Math.round(safe)}ms`;
  const seconds = safe / 1000;
  if (seconds < 10) {
    const rounded = Math.round(seconds * 10) / 10;
    return Number.isInteger(rounded) ? `${rounded}s` : `${rounded.toFixed(1)}s`;
  }
  if (seconds < 60) return `${Math.round(seconds)}s`;
  const minutes = Math.floor(seconds / 60);
  let rest = Math.round(seconds % 60);
  if (rest === 60) return `${minutes + 1}m`;
  return rest ? `${minutes}m ${rest}s` : `${minutes}m`;
}

function commandKind(command) {
  const text = command.toLowerCase();
  if (/\b(test|jest|vitest|pytest|mocha|phpunit|rspec)\b/.test(text) || /\bgo test\b/.test(text) || /\bcargo test\b/.test(text)) {
    return ["Tests passed", "Tests failed"];
  }
  if (/\blint\b|\beslint\b|\bclippy\b|\bprettier\b|\bruff\b/.test(text)) {
    return ["Lint passed", "Lint failed"];
  }
  if (/\bdeploy\b|\bpublish\b/.test(text)) {
    return ["Deployment successful", "Deployment failed"];
  }
  if (/\bbuild\b|\bcompile\b|\btsc\b|\bwebpack\b/.test(text)) {
    return ["Build completed successfully", "Build failed"];
  }
  if (/\binstall\b|\bnpm ci\b|\bpip install\b/.test(text)) {
    return ["Install completed", "Install failed"];
  }
  return ["Command completed successfully", "Command failed"];
}

function failureSubtitle(record) {
  const line = (record.failure_excerpt || "")
    .split(/\r?\n/)
    .map((item) => item.trim())
    .find((item) => item && !item.startsWith(">") && !item.startsWith("$"));
  if (!line) return `Exited with code ${record.exit_code}`;
  return line.length > 72 ? `${line.slice(0, 69)}…` : line;
}

function friendlyCopy(record) {
  const [success, failure] = commandKind(record.command || "");
  const failed = record.status === "failed";
  return {
    title: failed ? failure : success,
    subtitle: failed ? failureSubtitle(record) : `Finished in ${formatDuration(record.duration_ms)}`,
  };
}

function outputText(record) {
  if (record.failure_excerpt) return record.failure_excerpt;
  if (record.status === "failed") return "";
  return `Completed successfully\nFinished in ${formatDuration(record.duration_ms)}`;
}

function visibleRecords() {
  const cutoff = state.period === "all" ? 0 : Date.now() - Number(state.period) * 86_400_000;
  return state.records.filter((record) => record.started_at_ms >= cutoff);
}

function pageWindow(current, count) {
  const width = 3;
  let start = Math.max(1, current - 1);
  let end = Math.min(count, start + width - 1);
  start = Math.max(1, end - width + 1);
  const pages = [];
  for (let page = start; page <= end; page += 1) pages.push(page);
  return pages;
}

function shell(content, activeScreen) {
  return `<div class="desktop-frame"><div class="app-shell">
    <aside class="sidebar" aria-label="Navigation principale">
      <div class="brand"><img class="brand-mascot" src="/mascot.png" alt=""/><span><strong>DevNotify</strong><small>Desktop Companion</small></span></div>
      <nav class="primary-nav" aria-label="Sections de l’application">
        <button class="nav-item ${activeScreen === "history" ? "active" : ""}" data-action="screen-history" ${activeScreen === "history" ? 'aria-current="page"' : ""}>${icon("history")}<span>History</span></button>
        <button class="nav-item ${activeScreen === "settings" ? "active" : ""}" data-action="screen-settings" ${activeScreen === "settings" ? 'aria-current="page"' : ""}>${icon("settings")}<span>Settings</span></button>
      </nav>
      <div class="sidebar-bottom"><div class="read-only-note">${icon("info", 17)}<span><strong>Read-only view</strong><small>Uses your local history database</small></span></div><div class="app-version">v${version}</div></div>
    </aside>
    <main class="main-area">
      ${content}
    </main>
  </div></div>`;
}

function historyShell(center, detail, active = "history") {
  return `<div class="hx">
    <aside class="hx-side" aria-label="Main">
      <div class="hx-brand"><span class="hx-logo">${icon("bell", 16)}</span><strong>DevNotify</strong></div>
      <nav class="hx-nav" aria-label="Sections">
        <button class="hx-nav-item ${active === "history" ? "active" : ""}" data-action="screen-history" ${active === "history" ? 'aria-current="page"' : ""}>${icon("history", 16)}<span>History</span></button>
        <button class="hx-nav-item ${active === "settings" ? "active" : ""}" data-action="screen-settings" ${active === "settings" ? 'aria-current="page"' : ""}>${icon("settings", 16)}<span>Settings</span></button>
      </nav>
      <div class="hx-side-foot">
        <div class="hx-note">${icon("info", 15)}<span><strong>Read-only view</strong><small>Uses your local history database</small></span></div>
        <div class="hx-version">v${version}</div>
      </div>
    </aside>
    <div class="hx-body ${detail ? "with-detail" : ""}">
      ${center}
      ${detail || ""}
    </div>
  </div>`;
}

function render() {
  state.screen === "settings" ? renderSettings() : renderHistory();
}

function renderHistory() {
  const records = visibleRecords();
  const pageCount = Math.max(1, Math.ceil(records.length / pageSize));
  state.page = Math.min(state.page, pageCount);
  const pageRecords = records.slice((state.page - 1) * pageSize, state.page * pageSize);
  const selectionOnPage = pageRecords.some((record) => record.id === state.selectedId);
  if (!state.detailDismissed && !selectionOnPage) state.selectedId = pageRecords[0]?.id ?? null;
  if (state.detailDismissed && !selectionOnPage) state.selectedId = null;
  const selected = pageRecords.find((record) => record.id === state.selectedId) || null;
  const successful = records.filter((record) => record.status === "succeeded").length;
  const failed = records.length - successful;
  const shown = pageRecords.length;

  let listContent;
  if (state.loading) {
    listContent = `<div class="hx-state" role="status"><span class="spinner"></span><p>Loading execution history…</p></div>`;
  } else if (state.error) {
    listContent = `<div class="hx-state" role="alert"><span class="hx-state-icon bad">!</span><h2>History unavailable</h2><p>${esc(state.error)}</p></div>`;
  } else if (!state.records.length) {
    listContent = `<div class="hx-state"><span class="hx-state-icon">${icon("history", 20)}</span><h2>Your history starts here</h2><p>DevNotify executions will appear here after you run a command.</p></div>`;
  } else if (!records.length) {
    listContent = `<div class="hx-state"><span class="hx-state-icon">${icon("calendar", 20)}</span><h2>Nothing in this range</h2><p>Try a wider date range to see older executions.</p></div>`;
  } else {
    listContent = `<ul class="hx-list" aria-label="Recent executions">${pageRecords.map((record) => {
      const copy = friendlyCopy(record);
      const selectedRow = record.id === state.selectedId;
      return `<li><button class="hx-row ${selectedRow ? "selected" : ""}" data-action="select" data-id="${esc(record.id)}" aria-pressed="${selectedRow}" aria-label="${esc(copy.title)}, ${record.status === "succeeded" ? "successful" : "failed"}, ${esc(relativeDate(record.started_at_ms))}">
        <span class="hx-outcome ${record.status}">${record.status === "succeeded" ? icon("check", 14) : `<span aria-hidden="true">!</span>`}</span>
        <span class="hx-row-copy"><span class="hx-row-title">${esc(copy.title)}</span><span class="hx-row-sub">${esc(copy.subtitle)}</span></span>
        <span class="hx-when">${esc(relativeDate(record.started_at_ms))}</span>
        <span class="hx-badge ${record.status}">${record.status === "succeeded" ? "Success" : "Failed"}</span>
        <span class="hx-chevron">${icon("chevron", 14)}</span>
      </button></li>`;
    }).join("")}</ul>`;
  }

  const showFooter = !state.loading && !state.error && records.length > 0;
  const pages = pageWindow(state.page, pageCount);
  const center = `<section class="hx-center" aria-labelledby="page-title">
    <header class="hx-head">
      <div><h1 id="page-title">Execution History</h1><p>View your recent DevNotify notifications.</p></div>
      <div class="hx-period">
        <button type="button" class="hx-period-btn" data-action="toggle-period" aria-haspopup="listbox" aria-expanded="${state.periodOpen}" aria-controls="period-menu">
          ${icon("calendar", 15)}
          <span>${esc(periods.find((item) => item.id === state.period)?.label || "Last 7 days")}</span>
          <span class="hx-period-caret ${state.periodOpen ? "open" : ""}">${icon("chevronDown", 14)}</span>
        </button>
        ${state.periodOpen ? `<ul id="period-menu" class="hx-period-menu" role="listbox" aria-label="History date range">${periods.map((item) => `<li role="presentation"><button type="button" class="hx-period-option" role="option" data-action="period" data-period="${item.id}" aria-selected="${item.id === state.period}">${esc(item.label)}${item.id === state.period ? icon("check", 13) : ""}</button></li>`).join("")}</ul>` : ""}
      </div>
    </header>
    <div class="hx-stats" aria-label="Execution summary">
      <article class="hx-stat"><span class="hx-stat-icon total">${icon("bolt", 16)}</span><span><strong>${records.length}</strong><small>Total Executions</small></span></article>
      <article class="hx-stat"><span class="hx-stat-icon good">${icon("check", 15)}</span><span><strong>${successful}</strong><small>Successful</small></span></article>
      <article class="hx-stat"><span class="hx-stat-icon bad">!</span><span><strong>${failed}</strong><small>Failed</small></span></article>
    </div>
    <div class="hx-list-wrap">${listContent}</div>
    ${showFooter ? `<footer class="hx-foot"><span>Showing ${shown} of ${records.length} results</span><nav class="hx-pages" aria-label="Pagination"><button class="hx-page" data-action="page-prev" aria-label="Previous page" ${state.page <= 1 ? "disabled" : ""}>${icon("arrowLeft", 14)}</button>${pages.map((page) => `<button class="hx-page ${page === state.page ? "active" : ""}" data-action="page-goto" data-page="${page}" aria-label="Page ${page}" ${page === state.page ? 'aria-current="page"' : ""}>${page}</button>`).join("")}<button class="hx-page" data-action="page-next" aria-label="Next page" ${state.page >= pageCount ? "disabled" : ""}>${icon("arrowRight", 14)}</button></nav></footer>` : ""}
  </section>`;

  app.innerHTML = historyShell(center, selected ? renderDetails(selected) : "");
  bindEvents();
}

function renderDetails(record) {
  const failed = record.status === "failed";
  const copy = friendlyCopy(record);
  const excerpt = record.failure_excerpt;
  const output = excerpt
    ? `<pre>${esc(excerpt)}</pre>`
    : failed
      ? `<p class="hx-empty-output">No output excerpt was saved.</p>`
      : `<div class="hx-ok-output"><p>${icon("check", 13)} Completed successfully</p><p>${icon("check", 13)} Finished in ${esc(formatDuration(record.duration_ms))}</p></div>`;
  const canCopy = Boolean(outputText(record));
  return `<aside class="hx-detail" aria-label="Selected execution">
    <div class="hx-detail-bar"><button class="hx-icon" data-action="close-detail" aria-label="Close details">${icon("close", 16)}</button></div>
    <div class="hx-detail-scroll">
      <header class="hx-detail-head">
        <span class="hx-outcome ${record.status}">${failed ? `<span aria-hidden="true">!</span>` : icon("check", 15)}</span>
        <div class="hx-detail-title"><h2>${esc(copy.title)}</h2><p>${esc(formatDetailDate(record.started_at_ms))}</p></div>
        <span class="hx-badge ${record.status}">${failed ? "Failed" : "Success"}</span>
      </header>
      <section class="hx-block">
        <div class="hx-block-label">${icon("command", 14)}<h3>Command</h3></div>
        <div class="hx-command"><span class="hx-prompt" aria-hidden="true">&gt;</span><code>${esc(record.command)}</code><button class="hx-icon" data-action="copy-command" aria-label="Copy command">${icon("copy", 14)}</button></div>
      </section>
      <dl class="hx-metrics">
        <div><dt>${icon("history", 13)} Duration</dt><dd>${esc(formatDuration(record.duration_ms))}</dd></div>
        <div><dt>${icon("calendar", 13)} Started at</dt><dd>${esc(formatClock(record.started_at_ms))}</dd></div>
        <div><dt>${icon("calendar", 13)} Ended at</dt><dd>${esc(formatClock(record.finished_at_ms))}</dd></div>
      </dl>
      <section class="hx-block">
        <div class="hx-block-label">${icon("output", 14)}<h3>Output</h3><span class="hx-exit ${failed ? "failed" : "succeeded"}">Exit ${esc(record.exit_code)}</span>${canCopy ? `<button class="hx-copy" data-action="copy-output">${icon("copy", 13)} Copy</button>` : ""}</div>
        <div class="hx-output">${output}</div>
      </section>
    </div>
    <div class="hx-detail-foot">
      <button class="hx-terminal" data-action="open-terminal" ${record.cwd ? "" : "disabled"}>${icon("external", 15)} View in Terminal</button>
      <p class="hx-terminal-note" role="status"></p>
    </div>
  </aside>`;
}

function starterGroups() {
  const group = (id, label, detail, commands) => ({
    id, label, detail, enabled: true,
    commands: commands.map(([command, description]) => ({ command, description })),
  });
  return [
    group("npm", "npm", "Common commands for npm projects.", [
      ["npm run dev", "Start the development server"],
      ["npm run build", "Build the project"],
      ["npm test", "Run tests"],
      ["npm install", "Install dependencies"],
    ]),
    group("pnpm", "pnpm", "Common commands for pnpm projects.", [
      ["pnpm run dev", "Start the development server"],
      ["pnpm run build", "Build the project"],
      ["pnpm test", "Run tests"],
      ["pnpm install", "Install dependencies"],
    ]),
    group("bun", "bun", "Common commands for bun projects.", [
      ["bun run dev", "Start the development server"],
      ["bun run build", "Build the project"],
      ["bun test", "Run tests"],
    ]),
    group("cargo", "cargo", "Rust commands.", [
      ["cargo build", "Build the project"],
      ["cargo test", "Run tests"],
      ["cargo run", "Run the project"],
    ]),
    group("laravel", "Laravel", "Artisan commands.", [
      ["php artisan serve", "Start the development server"],
      ["php artisan test", "Run tests"],
    ]),
    group("php", "PHP", "Composer commands.", [
      ["composer install", "Install dependencies"],
      ["composer test", "Run tests"],
    ]),
  ];
}

function badgeStyle(label) {
  const key = label.toLowerCase();
  const colors = {
    npm: ["#3a1714", "#ff5d4a"],
    pnpm: ["#3a2c10", "#f5b942"],
    bun: ["#3a3018", "#f3e27a"],
    cargo: ["#3a2418", "#e8844a"],
    laravel: ["#3a1418", "#ff4d5a"],
    php: ["#1d2440", "#9aa4e8"],
  };
  const [background, color] = colors[key] || ["var(--hx-raised-2)", "var(--hx-text)"];
  return `background:${background};color:${color}`;
}

function renderSettings() {
  const settings = state.settings;
  const groups = settings?.groups || [];
  const selected = groups.find((group) => group.id === state.selectedGroupId) || groups[0] || null;
  const notice = state.settingsError || state.settingsNotice;
  const content = `<section class="hx-settings" aria-labelledby="page-title">
    <header class="hx-settings-head">
      <div><h1 id="page-title">Settings</h1><p>Customize DevNotify to fit your workflow.</p></div>
      <span class="hx-saved"><i></i> ${state.settingsError ? "Not saved" : "Saved"}</span>
    </header>
    ${notice ? `<p class="hx-settings-note ${state.settingsError ? "bad" : ""}" role="status">${esc(notice)}</p>` : ""}
    ${settings ? settingsMarkup(settings, selected) : `<div class="hx-state" role="status">${state.settingsError ? "" : `<span class="spinner"></span>`}<p>${state.settingsError ? "Settings could not be loaded. Close DevNotify and open it again." : "Loading settings…"}</p></div>`}
  </section>`;
  app.innerHTML = historyShell(content, "", "settings");
  bindEvents();
}

function settingsMarkup(settings, selected) {
  const shells = settings.shells.length
    ? settings.shells.map((shell) => `<span class="hx-shell"><span>${esc(shell.label)}</span><button class="hx-switch ${shell.enabled ? "on" : ""}" role="switch" aria-checked="${shell.enabled}" aria-label="${esc(shell.label)}" data-action="toggle-shell" data-id="${esc(shell.id)}"><i></i></button></span>`).join("")
    : `<span class="hx-shell-empty">No supported shell was found on PATH.</span>`;
  return `<section class="hx-set-card">
      <span class="hx-set-icon">${icon("bell", 18)}</span>
      <div class="hx-set-copy"><h2>DevNotify</h2><p>Enable or disable DevNotify across your system.</p></div>
      <div class="hx-set-aside"><span class="hx-switch-label">${settings.enabled ? "Enabled" : "Disabled"}</span><button class="hx-switch ${settings.enabled ? "on" : ""}" role="switch" aria-checked="${settings.enabled}" aria-label="Enable DevNotify" data-action="toggle-enabled"><i></i></button></div>
    </section>
    <section class="hx-set-card">
      <span class="hx-set-icon">${icon("sun", 18)}</span>
      <div class="hx-set-copy"><h2>Appearance</h2><p>Choose how DevNotify looks on this device.</p></div>
      <div class="hx-themes" role="group" aria-label="Application theme">
        <button class="hx-theme ${state.themePreference === "dark" ? "active" : ""}" data-action="theme-dark" aria-pressed="${state.themePreference === "dark"}">${icon("moon", 14)} Dark</button>
        <button class="hx-theme ${state.themePreference === "light" ? "active" : ""}" data-action="theme-light" aria-pressed="${state.themePreference === "light"}">${icon("sun", 14)} Light</button>
        <button class="hx-theme ${state.themePreference === "system" ? "active" : ""}" data-action="theme-system" aria-pressed="${state.themePreference === "system"}">${icon("monitor", 14)} System</button>
      </div>
    </section>
    <section class="hx-set-card hx-terminals">
      <span class="hx-set-icon">${icon("terminal", 18)}</span>
      <div class="hx-set-copy"><h2>Terminals</h2><p>Shells found on this computer. Turning one on installs the wrappers there.</p></div>
      <div class="hx-shells">${shells}</div>
    </section>
    <section class="hx-set-card hx-commands">
      <div class="hx-commands-head">
        <span class="hx-set-icon">${icon("command", 18)}</span>
        <div class="hx-set-copy"><h2>Commands</h2><p>Manage the commands DevNotify wraps, grouped by ecosystem.</p></div>
      </div>
      <div class="hx-command-grid">
        <div class="hx-groups" role="list" aria-label="Command groups">
          ${settings.groups.map((group) => `<button class="hx-group ${selected && group.id === selected.id ? "active" : ""}" data-action="select-group" data-id="${esc(group.id)}" role="listitem" aria-current="${selected && group.id === selected.id}">
            <span class="hx-group-badge" style="${badgeStyle(group.label)}">${esc(group.label.slice(0, 1).toUpperCase())}</span>
            <span class="hx-group-copy"><strong>${esc(group.label)}</strong><small>${group.commands.length} command${group.commands.length === 1 ? "" : "s"}</small></span>
            ${icon("chevron", 14)}
          </button>`).join("")}
          ${state.addingGroup ? `<form class="hx-inline-form"><input id="new-group" aria-label="Group name" placeholder="Group name" maxlength="40"><button type="button" data-action="save-group">Add</button></form>` : `<button class="hx-add" data-action="add-group">${icon("plus", 14)} Add Group</button>`}
        </div>
        ${selected ? renderGroupDetail(selected) : `<div class="hx-group-detail"><p class="hx-shell-empty">Add a group to start wrapping commands.</p></div>`}
      </div>
    </section>
    <section class="hx-set-card">
      <span class="hx-set-icon">${icon("info", 18)}</span>
      <div class="hx-set-copy"><h2>Output privacy</h2><p>Event output is filtered for known credentials. Filtering can miss unknown secrets. Project limits and cloud sync can be configured in privacy.toml. Local command history may still contain sensitive arguments.</p></div>
    </section>
    <section class="hx-set-card">
      <span class="hx-set-icon">${icon("info", 18)}</span>
      <div class="hx-set-copy"><h2>About</h2><p>DevNotify v${version} — A simple, fast and open source tool.</p></div>
      <button class="hx-docs" data-action="open-docs">${icon("external", 14)} View Documentation</button>
    </section>`;
}

function renderGroupDetail(group) {
  const menu = state.groupMenu === group.id
    ? `<div class="hx-menu" role="menu"><button data-action="rename-group" data-id="${esc(group.id)}" role="menuitem">Rename</button><button data-action="delete-group" data-id="${esc(group.id)}" role="menuitem">Delete</button></div>`
    : "";
  const rows = group.commands.map((command, index) => {
    if (state.draft && state.draft.groupId === group.id && state.draft.index === index) return draftRow();
    return `<div class="hx-command-row"><code>${esc(command.command)}</code><span>${esc(command.description)}</span><button class="hx-icon" data-action="edit-command" data-id="${esc(group.id)}" data-index="${index}" aria-label="Edit ${esc(command.command)}">${icon("pencil", 13)}</button><button class="hx-icon" data-action="delete-command" data-id="${esc(group.id)}" data-index="${index}" aria-label="Delete ${esc(command.command)}">${icon("trash", 13)}</button></div>`;
  }).join("");
  const composer = state.draft && state.draft.groupId === group.id && state.draft.index === -1 ? draftRow() : `<button class="hx-add" data-action="add-command" data-id="${esc(group.id)}">${icon("plus", 14)} Add Command</button>`;
  return `<div class="hx-group-detail">
    <header class="hx-detail-group">
      <span class="hx-group-badge lg" style="${badgeStyle(group.label)}">${esc(group.label.slice(0, 1).toUpperCase())}</span>
      <div>${state.renamingId === group.id ? `<form class="hx-rename"><input id="rename-group" aria-label="Group name" value="${esc(group.label)}"><button type="button" data-action="commit-rename">Save</button></form>` : `<h2>${esc(group.label)}</h2>`}<p>${esc(group.detail || "Wrapped commands")}</p></div>
      <button class="hx-switch ${group.enabled ? "on" : ""}" role="switch" aria-checked="${group.enabled}" aria-label="Enable ${esc(group.label)}" data-action="toggle-group" data-id="${esc(group.id)}"><i></i></button>
      <button class="hx-icon" data-action="group-menu" data-id="${esc(group.id)}" aria-label="Group actions" aria-expanded="${state.groupMenu === group.id}">${icon("more", 16)}</button>
      ${menu}
    </header>
    <p class="hx-command-count">Commands (${group.commands.length})</p>
    <div class="hx-command-list">${rows}</div>
    ${composer}
  </div>`;
}

function draftRow() {
  const draft = state.draft;
  return `<form class="hx-command-row hx-draft"><input id="draft-command" aria-label="Command" value="${esc(draft.command)}" placeholder="npm test"><input id="draft-description" aria-label="Description" value="${esc(draft.description)}" placeholder="What it does"><button type="button" data-action="save-draft">Save</button><button type="button" data-action="cancel-draft" aria-label="Cancel">${icon("close", 13)}</button></form>`;
}

function bindEvents() {
  app.querySelectorAll("[data-action]").forEach((button) => button.addEventListener("click", () => {
    const { action } = button.dataset;
    if (action === "screen-history") { state.screen = "history"; state.periodOpen = false; render(); }
    if (action === "screen-settings") { state.screen = "settings"; state.periodOpen = false; render(); if (!state.settings) loadSettings(); }
    if (action === "select") {
      state.selectedId = button.dataset.id;
      state.detailDismissed = false;
      render();
      app.querySelector(`[data-id="${CSS.escape(state.selectedId)}"]`)?.focus();
    }
    if (action === "close-detail") {
      state.detailDismissed = true;
      state.selectedId = null;
      render();
    }
    if (action === "page-prev" && state.page > 1) { state.page -= 1; render(); }
    if (action === "page-next") { state.page += 1; render(); }
    if (action === "page-goto") {
      const next = Number(button.dataset.page);
      if (next >= 1 && next !== state.page) { state.page = next; render(); }
    }
    if (action === "copy-command" || action === "copy-output") copyFromDetail(action, button);
    if (action === "open-terminal") openTerminal(button);
    if (action === "toggle-period") {
      state.periodOpen = !state.periodOpen;
      render();
      if (state.periodOpen) app.querySelector('.hx-period-option[aria-selected="true"]')?.focus();
    }
    if (action === "period") applyPeriod(button.dataset.period);
    if (action === "toggle-enabled") { state.settings.enabled = !state.settings.enabled; saveSettings(); }
    if (action === "toggle-shell") { toggleShell(button.dataset.id); }
    if (action === "select-group") { state.selectedGroupId = button.dataset.id; state.groupMenu = null; state.draft = null; render(); }
    if (action === "toggle-group") { toggleGroup(button.dataset.id); }
    if (action === "group-menu") { state.groupMenu = state.groupMenu === button.dataset.id ? null : button.dataset.id; render(); }
    if (action === "rename-group") { beginRename(button.dataset.id); }
    if (action === "commit-rename") commitRename();
    if (action === "delete-group") { deleteGroup(button.dataset.id); }
    if (action === "add-group") { state.addingGroup = true; state.groupMenu = null; render(); app.querySelector("#new-group")?.focus(); }
    if (action === "save-group") { saveNewGroup(); }
    if (action === "add-command") { state.draft = { groupId: button.dataset.id, index: -1, command: "", description: "" }; state.groupMenu = null; render(); app.querySelector("#draft-command")?.focus(); }
    if (action === "edit-command") { beginEdit(button.dataset.id, Number(button.dataset.index)); }
    if (action === "delete-command") { deleteCommand(button.dataset.id, Number(button.dataset.index)); }
    if (action === "save-draft") saveDraft();
    if (action === "cancel-draft") { state.draft = null; render(); }
    if (action === "open-docs") openDocs(button);
    if (action.startsWith("theme-")) { setTheme(action.slice(6)); render(); }
  }));
}

function applyPeriod(period) {
  state.period = period;
  state.periodOpen = false;
  state.page = 1;
  state.detailDismissed = false;
  state.selectedId = null;
  render();
  app.querySelector(".hx-period-btn")?.focus();
}

function selectedRecord() {
  return state.records.find((record) => record.id === state.selectedId) || null;
}

async function copyFromDetail(action, button) {
  const record = selectedRecord();
  if (!record) return;
  const text = action === "copy-command" ? record.command : outputText(record);
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.left = "-9999px";
    document.body.append(area);
    area.select();
    document.execCommand("copy");
    area.remove();
  }
  const previous = button.innerHTML;
  button.innerHTML = action === "copy-command" ? icon("check", 14) : `${icon("check", 13)} Copied`;
  window.setTimeout(() => { button.innerHTML = previous; }, 1200);
}

async function openTerminal(button) {
  const record = selectedRecord();
  const note = app.querySelector(".hx-terminal-note");
  if (!record?.cwd) {
    if (note) note.textContent = "This run has no working directory.";
    return;
  }
  button.disabled = true;
  try {
    await invoke("open_in_terminal", { cwd: record.cwd });
    if (note) note.textContent = "";
  } catch (error) {
    if (note) note.textContent = tauriAvailable() ? String(error) : "Available in the desktop app.";
  } finally {
    button.disabled = false;
  }
}

async function loadHistory({ silent = false } = {}) {
  if (silent && state.loading) return;
  if (import.meta.env.DEV && !tauriAvailable()) {
    state.records = previewRecords();
    state.loading = false;
    state.error = null;
    render();
    return;
  }
  if (!silent) {
    state.loading = true;
    state.error = null;
    render();
  }
  try {
    const next = await invoke("recent_executions", { limit: 100 });
    const same = JSON.stringify(next) === JSON.stringify(state.records);
    state.records = next;
    state.error = null;
    state.loading = false;
    if (!same || !silent) render();
  } catch (error) {
    state.loading = false;
    if (!silent || !state.records.length) state.error = String(error);
    render();
  }
}

function currentGroups() {
  return state.settings?.groups || [];
}

function toggleShell(id) {
  const shell = state.settings?.shells.find((item) => item.id === id);
  if (!shell) return;
  shell.enabled = !shell.enabled;
  saveSettings({ applyShells: true });
}

function toggleGroup(id) {
  const group = currentGroups().find((item) => item.id === id);
  if (!group) return;
  group.enabled = !group.enabled;
  saveSettings({ persistCommands: true, applyShells: true });
}

function beginRename(id) {
  if (!currentGroups().some((item) => item.id === id)) return;
  state.groupMenu = null;
  state.renamingId = id;
  render();
  const input = app.querySelector("#rename-group");
  input?.focus();
  input?.select();
}

function commitRename() {
  const group = currentGroups().find((item) => item.id === state.renamingId);
  const name = app.querySelector("#rename-group")?.value.trim();
  state.renamingId = null;
  if (!group || !name) { render(); return; }
  group.label = name;
  saveSettings({ persistCommands: true, applyShells: true });
}

function deleteGroup(id) {
  if (!state.settings) return;
  state.settings.groups = currentGroups().filter((group) => group.id !== id);
  state.groupMenu = null;
  if (state.selectedGroupId === id) state.selectedGroupId = state.settings.groups[0]?.id ?? null;
  saveSettings({ persistCommands: true, applyShells: true });
}

function saveNewGroup() {
  const name = app.querySelector("#new-group")?.value.trim();
  state.addingGroup = false;
  if (!name || !state.settings) { render(); return; }
  const id = `${name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}-${Date.now()}`;
  state.settings.groups.push({ id, label: name, detail: "Wrapped commands", enabled: true, commands: [] });
  state.selectedGroupId = id;
  saveSettings({ persistCommands: true, applyShells: true });
}

function beginEdit(id, index) {
  const command = currentGroups().find((group) => group.id === id)?.commands[index];
  if (!command) return;
  state.draft = { groupId: id, index, command: command.command, description: command.description };
  state.groupMenu = null;
  render();
  app.querySelector("#draft-command")?.focus();
}

function deleteCommand(id, index) {
  const group = currentGroups().find((item) => item.id === id);
  if (!group) return;
  group.commands.splice(index, 1);
  state.draft = null;
  saveSettings({ persistCommands: true, applyShells: true });
}

function saveDraft() {
  const draft = state.draft;
  const group = currentGroups().find((item) => item.id === draft?.groupId);
  if (!draft || !group) return;
  const command = app.querySelector("#draft-command")?.value.trim() || "";
  const description = app.querySelector("#draft-description")?.value.trim() || "";
  if (!command) {
    state.settingsError = "A command needs at least the program name.";
    render();
    return;
  }
  const entry = { command, description };
  if (draft.index === -1) group.commands.push(entry);
  else group.commands[draft.index] = entry;
  state.draft = null;
  state.settingsError = "";
  saveSettings({ persistCommands: true, applyShells: true });
}

async function saveSettings({ applyShells = false, persistCommands = false } = {}) {
  const settings = state.settings;
  if (!settings || !tauriAvailable()) {
    if (state.screen === "settings") render();
    return;
  }
  try {
    const next = await invoke("save_companion_settings", {
      update: {
        enabled: settings.enabled,
        shells: settings.shells.filter((shell) => shell.enabled).map((shell) => shell.id),
        groups: persistCommands ? settings.groups : null,
        applyShells,
      },
    });
    const selected = state.selectedGroupId;
    adoptSettings(next);
    if (selected && state.settings.groups.some((group) => group.id === selected)) state.selectedGroupId = selected;
    state.settingsNotice = next.warnings?.length ? next.warnings.join(" ") : "";
    state.settingsError = "";
  } catch (error) {
    state.settingsError = String(error);
  }
  if (state.screen === "settings") render();
}

function adoptSettings(view) {
  if (!view.groups) view.groups = starterGroups();
  state.settings = view;
  if (!state.selectedGroupId || !view.groups.some((group) => group.id === state.selectedGroupId)) {
    state.selectedGroupId = view.groups[0]?.id ?? null;
  }
}

async function loadSettings() {
  if (!tauriAvailable()) {
    adoptSettings({ enabled: true, shells: [], groups: null, commandsPersisted: false, warnings: [] });
    state.settingsNotice = "These controls save when DevNotify Desktop is running.";
    if (state.screen === "settings") render();
    return;
  }
  try {
    adoptSettings(await invoke("companion_settings"));
    state.settingsError = "";
  } catch (error) {
    state.settingsError = String(error);
  }
  if (state.screen === "settings") render();
}

async function openDocs(button) {
  button.disabled = true;
  try { await invoke("open_readme"); }
  catch (error) { state.settingsError = String(error); if (state.screen === "settings") render(); }
  finally { button.disabled = false; }
}

async function loadLocation() {
  if (!tauriAvailable()) return;
  try { state.location = await invoke("history_location"); }
  catch { state.location = null; }
  if (state.screen === "settings") renderSettings();
}

function previewRecords() {
  const now = Date.now();
  const row = (id, command, cwd, status, duration, ago, excerpt = null) => ({
    id,
    command,
    cwd,
    status,
    exit_code: status === "failed" ? 1 : 0,
    duration_ms: duration,
    failure_excerpt: excerpt,
    started_at_ms: now - ago,
    finished_at_ms: now - ago + duration,
  });
  return [
    row("1", "npm run build", "C:\\dev\\my-app", "succeeded", 84_000, 2 * 60_000),
    row("2", "npm test", "C:\\dev\\my-app", "failed", 38_000, 12 * 60_000, "2 tests failed out of 120\nFAIL src/auth.test.ts"),
    row("3", "npm run deploy", "C:\\dev\\my-app", "succeeded", 126_000, 60 * 60_000),
    row("4", "npm run build", "C:\\dev\\my-app", "succeeded", 52_000, 2 * 60 * 60_000),
    row("5", "npm run lint", "C:\\dev\\my-app", "succeeded", 11_000, 3 * 60 * 60_000),
    row("6", "npm run build", "C:\\dev\\my-app", "succeeded", 48_000, 26 * 60 * 60_000),
    row("7", "npm test", "C:\\dev\\my-app", "failed", 22_000, 26 * 60 * 60_000, "1 test failed out of 98"),
    row("8", "cargo test", "C:\\dev\\api", "succeeded", 64_000, 28 * 60 * 60_000),
    row("9", "npm install", "C:\\dev\\web", "failed", 15_000, 30 * 60 * 60_000, "ENOENT package missing from the registry"),
    row("10", "vite build", "C:\\dev\\web", "succeeded", 9_400, 32 * 60 * 60_000),
    row("11", "cargo build", "C:\\dev\\api", "succeeded", 41_000, 50 * 60 * 60_000),
    row("12", "npm run lint", "C:\\dev\\web", "failed", 8_000, 52 * 60 * 60_000, "3 problems (2 errors, 1 warning)"),
    row("13", "npm test", "C:\\dev\\web", "succeeded", 19_000, 70 * 60 * 60_000),
    row("14", "npm run build", "C:\\dev\\web", "succeeded", 33_000, 74 * 60 * 60_000),
    row("15", "npm run deploy", "C:\\dev\\web", "failed", 54_000, 90 * 60 * 60_000, "Deploy rejected: missing production token"),
    row("16", "cargo build", "C:\\dev\\api", "succeeded", 27_000, 96 * 60 * 60_000),
  ];
}

document.addEventListener("click", (event) => {
  if (state.periodOpen && state.screen === "history" && !event.target.closest(".hx-period")) {
    state.periodOpen = false;
    render();
    return;
  }
  if (state.groupMenu && state.screen === "settings" && !event.target.closest(".hx-detail-group")) {
    state.groupMenu = null;
    render();
  }
});

document.addEventListener("keydown", (event) => {
  if (state.screen !== "history") return;
  if (!state.periodOpen && event.key === "ArrowDown" && event.target.closest(".hx-period-btn")) {
    event.preventDefault();
    state.periodOpen = true;
    render();
    app.querySelector('.hx-period-option[aria-selected="true"]')?.focus();
    return;
  }
  if (state.periodOpen && ["ArrowDown", "ArrowUp", "Home", "End", "Escape"].includes(event.key)) {
    const options = [...app.querySelectorAll(".hx-period-option")];
    if (event.key === "Escape") {
      event.preventDefault();
      state.periodOpen = false;
      render();
      app.querySelector(".hx-period-btn")?.focus();
      return;
    }
    event.preventDefault();
    const current = Math.max(0, options.indexOf(document.activeElement));
    const next = event.key === "Home" ? 0 : event.key === "End" ? options.length - 1 : Math.max(0, Math.min(options.length - 1, current + (event.key === "ArrowDown" ? 1 : -1)));
    options[next]?.focus();
    return;
  }
  if (event.key === "Escape" && state.selectedId) {
    state.detailDismissed = true;
    state.selectedId = null;
    render();
    return;
  }
  if (!["ArrowDown", "ArrowUp"].includes(event.key)) return;
  if (event.target.closest("select, input, textarea")) return;
  const rows = [...app.querySelectorAll(".hx-row")];
  if (!rows.length) return;
  const focusInList = event.target.closest(".hx-list");
  const idle = document.activeElement === document.body || document.activeElement === app;
  if (!focusInList && !idle) return;
  event.preventDefault();
  const current = rows.indexOf(document.activeElement);
  const nextIndex = current === -1
    ? (event.key === "ArrowDown" ? 0 : rows.length - 1)
    : Math.max(0, Math.min(rows.length - 1, current + (event.key === "ArrowDown" ? 1 : -1)));
  state.selectedId = rows[nextIndex].dataset.id;
  state.detailDismissed = false;
  render();
  app.querySelector(`[data-id="${CSS.escape(state.selectedId)}"]`)?.focus();
});

if (tauriAvailable()) {
  getCurrentWindow().onFocusChanged(({ payload: focused }) => {
    if (focused && state.screen === "history") loadHistory({ silent: true });
  }).catch(() => {});
}

render();
loadHistory();
loadLocation();
loadSettings();
