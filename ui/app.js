// typetrace dashboard. Plain JavaScript, no libraries.
// Outside the app (opened in a browser) it shows made-up demo numbers.

const tauri = window.__TAURI__;
const invoke = tauri ? tauri.core.invoke : window.demoInvoke;

const TABS = ["Insights", "Keyboard", "Practice", "Patterns", "Settings"];
const RANGES = [["today", "Today"], ["7d", "7 days"], ["30d", "30 days"], ["all", "All time"]];
const GROUPS = ["Coding", "AI chat", "Messaging", "Email", "Documents", "Browsing", "Terminal", "Other"];
const state = { tab: "Insights", range: "30d", byApp: false, stats: null, cfg: null, autostart: false, dir: "", msg: "", drill: null, words: [], wordsMsg: "" };

// Only on the demo page (opened in a browser, not in the app): ?tab=Practice&range=7d&drill=done
// picks the view, so screenshots for the README can be taken without clicking.
if (!tauri) {
  const q = new URLSearchParams(location.search);
  if (TABS.includes(q.get("tab"))) state.tab = q.get("tab");
  if (RANGES.some((r) => r[0] === q.get("range"))) state.range = q.get("range");
  if (q.get("drill")) {
    const words = "quick quiet plan because place their simple yellow receive people really reply apple supply number symbol exact bank excite".split(" ");
    const target = words.join(" ");
    const base = { words, pairs: ["qu", "pl", "bn"], focus: ["because", "receive", "their"], target, errors: 0, keys: 0, missed: new Set() };
    state.drill = q.get("drill") === "done"
      ? { ...base, typed: "", start: 0, result: { wpm: 72, accuracy: 98, seconds: 31, missed: ["because", "receive"] } }
      : { ...base, typed: target.slice(0, 62).replace("because", "becuase"), start: performance.now() - 21000, result: null };
  }
}

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const fmt = (n) => Math.round(n).toLocaleString("en-US");
const appName = (a) => a.replace(/\.exe$/, "");
const plural = (n, w) => `${fmt(n)} ${w}${Math.round(n) === 1 ? "" : "s"}`;

function paintPaused() {
  const c = state.cfg, until = c.pause_until ? new Date(c.pause_until * 1000) : null;
  $("paused").hidden = !c.paused;
  $("paused").textContent = until ? `Paused until ${String(until.getHours()).padStart(2, "0")}:${String(until.getMinutes()).padStart(2, "0")}` : "Paused";
}

function applyTheme() {
  const c = state.cfg;
  if (!c) return;
  const dark = c.theme === "dark" || (c.theme === "system" && matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  document.documentElement.style.setProperty("--accent", c.accent);
}
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", applyTheme);

async function load() {
  const [stats, cfg] = await Promise.all([invoke("get_stats", { range: state.range }), invoke("get_config")]);
  state.stats = stats;
  state.cfg = cfg;
  applyTheme();
  render();
}

async function saveCfg(patch) {
  state.cfg = await invoke("set_config", { cfg: { ...state.cfg, ...patch } });
  applyTheme();
  state.stats = await invoke("get_stats", { range: state.range });
  render();
}

// ---------- small building blocks ----------

function barRow(name, pct, value, title = "") {
  return `<div class="bar-row" title="${esc(title)}"><span class="name">${esc(name)}</span>
    <div class="track"><div class="fill" style="width:${Math.max(0, Math.min(100, pct))}%"></div></div>
    <span class="val num">${esc(value)}</span></div>`;
}

function columns(slots, labels, unit) {
  const max = Math.max(1, ...slots.map((s) => s.words));
  const cols = slots.map((s, i) => `<div class="col ${s.words ? "" : "empty"}"
      title="${esc(labels[i].full)}: ${plural(s.words, "word")}${s.wpm ? `, ${s.wpm} wpm` : ""}">
      <div style="height:${s.words ? Math.max(3, (100 * s.words) / max) : 1}%"></div></div>`).join("");
  const axis = labels.map((l) => `<span>${esc(l.short)}</span>`).join("");
  return `<div class="cols" role="img" aria-label="Words by ${unit}">${cols}</div><div class="axis">${axis}</div>`;
}

function table(headers, rows, empty) {
  if (!rows.length) return `<p class="empty-note">${esc(empty)}</p>`;
  return `<table><tr>${headers.map((h) => `<th>${esc(h)}</th>`).join("")}</tr>${rows.map((r) =>
    `<tr>${r.map((c, i) => `<td class="${i ? "num" : "mono"}">${esc(c)}</td>`).join("")}</tr>`).join("")}</table>`;
}

// ---------- views ----------

const shortDate = (iso) => new Date(iso + "T12:00:00").toLocaleString("en-US", { day: "numeric", month: "short" });
const hm = (min) => (min >= 60 ? `${Math.floor(min / 60)}h ${min % 60}m` : `${min}m`);

/// The last full week against the week before it.
function weekCard(w) {
  if (!w || (!w.words && !w.this_words)) return "";
  const stat = (value, label, note = "") => `<div><div class="big num">${value}</div><div class="label">${label}</div><div class="sub">${note}</div></div>`;
  let body;
  if (w.words) {
    const pct = w.prev_words ? Math.round((100 * (w.words - w.prev_words)) / w.prev_words) : null;
    const dw = w.prev_wpm && w.wpm ? Math.round(w.wpm) - Math.round(w.prev_wpm) : null;
    const delta = (d, unit) => (d == null ? "" : d === 0 ? "same as the week before" : `${d > 0 ? "up" : "down"} ${Math.abs(d)}${unit} on the week before`);
    const busiest = new Date(w.best_day + "T12:00:00").toLocaleString("en-US", { weekday: "long" });
    body = `<div class="week-stats">
        ${stat(fmt(w.words), "Words", delta(pct, "%"))}
        ${stat(w.wpm ? Math.round(w.wpm) : "–", "Words a minute", delta(dw, " wpm"))}
        ${stat(w.accuracy + "%", "Accuracy", `${hm(w.active_min)} of typing`)}
        ${stat(`${w.active_days}<small> of 7</small>`, "Days typed", `busiest: ${esc(busiest)}`)}
      </div>
      <p class="sub week-line">${w.top_group ? `Mostly in <b>${esc(w.top_group)}</b> (${Math.round(w.top_pct)}%). ` : ""}${esc(busiest)} had ${fmt(w.best_day_words)} words.</p>`;
  } else {
    body = `<p class="empty-note">Nothing was typed last week. This card fills in after your first full week.</p>`;
  }
  const now = w.this_words ? `<p class="sub week-line">This week so far: <b class="num">${fmt(w.this_words)}</b> words${w.this_wpm ? ` at <b class="num">${Math.round(w.this_wpm)}</b> wpm` : ""}.</p>` : "";
  return `<section class="card c7 week">
      <div class="head"><h2>Last week</h2><span class="label">${shortDate(w.start)} to ${shortDate(w.end)}</span></div>
      ${body}${now}
    </section>`;
}

function insightCard(s, wide) {
  const items = (s.insights || []).map((t) => `<li>${esc(t)}</li>`).join("");
  return `<section class="card ${wide ? "" : "c5"} stand">
      <div class="head"><h2>What stands out</h2><span class="label">${RANGES.find((r) => r[0] === state.range)[1]}</span></div>
      ${items ? `<ul class="stand-list">${items}</ul>` : `<p class="empty-note">Sentences about where and when you type best appear here after a little more typing in this period.</p>`}
    </section>`;
}

function viewInsights(s) {
  const round = (x) => (x ? Math.round(x) : "–");
  const change = s.words_prev ? Math.round((100 * (s.words - s.words_prev)) / s.words_prev) : null;
  const rangeName = RANGES.find((r) => r[0] === state.range)[1].toLowerCase();

  // Where today sits between your slowest and your fastest day.
  const span = s.best_wpm - s.slow_wpm;
  const at = (v) => Math.max(0, Math.min(100, (100 * (v - s.slow_wpm)) / span));
  const scale = span > 0 && s.wpm_today
    ? `<div class="scale" role="img" aria-label="Today ${round(s.wpm_today)} wpm, between your slowest day ${round(s.slow_wpm)} and your best day ${round(s.best_wpm)}">
        <div class="scale-track"><i class="tick" style="left:${at(s.avg_wpm)}%"></i><i class="dot" style="left:${at(s.wpm_today)}%"></i></div>
        <div class="scale-ends num"><span>Slowest day ${round(s.slow_wpm)}</span><span>Average ${round(s.avg_wpm)}</span><span>Best day ${round(s.best_wpm)}</span></div></div>`
    : `<p class="sub">After a few days of typing, this shows where today sits between your slowest and your best day.</p>`;
  const verdict = s.pct_days == null ? "" : `Today, at <b class="num">${round(s.wpm_today)} wpm</b>, is faster than <b class="num">${s.pct_days}%</b> of your earlier days.`;

  // Speed over the last 12 weeks, as a small line.
  const speeds = s.weeks.map((w) => w.wpm).filter(Boolean);
  const lo = Math.min(...speeds), spread = Math.max(1, Math.max(...speeds) - lo);
  const pts = s.weeks.map((w, i) => (w.wpm ? `${(100 * (i + 0.5)) / s.weeks.length},${86 - (72 * (w.wpm - lo)) / spread}` : null)).filter(Boolean);
  const spark = pts.length > 1 ? `<svg class="line spark" viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label="Speed over the last 12 weeks"><polyline points="${pts.join(" ")}"/></svg><div class="sub" style="text-align:right">last 12 weeks</div>` : "";

  // Today's goal as a ring.
  const ringLen = 2 * Math.PI * 52;
  const goalPct = s.goal ? Math.min(100, (100 * s.today_words) / s.goal) : 0;
  const ring = `<svg class="ring" viewBox="0 0 120 120" role="img" aria-label="${s.goal ? `${Math.round(goalPct)}% of today's goal` : "Words today"}">
      <circle class="track" cx="60" cy="60" r="52" fill="none" stroke-width="10"/>
      <circle class="fill" cx="60" cy="60" r="52" fill="none" stroke-width="10" stroke-linecap="round" transform="rotate(-90 60 60)"
        stroke-dasharray="${ringLen}" stroke-dashoffset="${ringLen * (1 - goalPct / 100)}"/>
      <text x="60" y="60" text-anchor="middle" font-size="24" font-weight="600">${fmt(s.today_words)}</text>
      <text class="small" x="60" y="78" text-anchor="middle">${s.goal ? `of ${fmt(s.goal)}` : "words"}</text></svg>`;

  // Where you type: one bar split into shares, with a list under it.
  const src = state.byApp
    ? s.apps.map((a) => ({ name: appName(a.app), pct: a.pct, words: a.words, note: a.group }))
    : s.groups.map((g) => ({ name: g.group, pct: g.pct, words: g.words, note: "" }));
  const keep = src.length <= 7 ? 7 : 6;
  const parts = src.slice(0, keep);
  if (src.length > keep) {
    const rest = src.slice(keep);
    parts.push({ name: `${rest.length} more`, pct: rest.reduce((a, r) => a + r.pct, 0), words: rest.reduce((a, r) => a + r.words, 0), note: "" });
  }
  const shade = (i) => `color-mix(in srgb, var(--accent) ${Math.max(18, 100 - i * 14)}%, var(--card2))`;
  const stack = parts.map((p, i) => `<i style="flex:${Math.max(p.pct, 0.5)};background:${shade(i)}" title="${esc(p.name)}: ${p.pct}%"></i>`).join("");
  const list = parts.map((p, i) => `<div class="share"><i style="background:${shade(i)}"></i><span class="name">${esc(p.name)}</span>
      <span class="num pct">${Math.round(p.pct * 10) / 10}%</span><span class="num sub">${fmt(p.words)} words</span></div>`).join("");

  // Activity: the last 26 weeks, one column per week, Monday on top.
  const mondayIndex = (d) => (d.getDay() + 6) % 7;
  const heat = s.heat.slice(-(25 * 7 + mondayIndex(new Date()) + 1));
  const max = Math.max(1, ...heat.map((h) => h[1]));
  const first = new Date(heat[0][0] + "T12:00:00");
  let cells = "<i class='blank'></i>".repeat(mondayIndex(first));
  const months = [];
  heat.forEach(([date, words], i) => {
    const level = words ? Math.min(4, 1 + Math.floor((4 * words) / (max + 1))) : 0;
    cells += `<i class="${level ? "l" + level : ""}" title="${date}: ${plural(words, "word")}"></i>`;
    const d = new Date(date + "T12:00:00");
    if (d.getDate() === 1) months.push([Math.floor((i + mondayIndex(first)) / 7), d.toLocaleString("en-US", { month: "short" })]);
  });
  const monthRow = months.map(([col, name]) => `<span style="grid-column:${col + 1}">${name}</span>`).join("");

  const tile = (value, label, note) => `<section class="card tile c3"><div class="label">${label}</div><div class="mid num">${value}</div><div class="sub">${note}</div></section>`;

  return `<div class="grid">
    <section class="card c8 hero">
      <div class="hero-top">
        <div><div class="label">Typing speed, ${rangeName}</div>
          <div class="huge num">${round(s.wpm)}<small>wpm</small></div></div>
        <div class="hero-spark">${spark}</div>
      </div>
      ${scale}
      ${verdict ? `<p class="verdict">${verdict}</p>` : ""}
    </section>
    <section class="card c4 today">
      <div class="label">Today</div>
      ${ring}
      <div class="streak"><b class="num">${s.streak}</b> day streak<span class="sub"> · longest ${plural(s.longest_streak, "day")}</span></div>
    </section>
    ${tile(fmt(s.words), "Words typed", change == null ? "counted at each space" : `${change >= 0 ? "up" : "down"} ${Math.abs(change)}% on the period before`)}
    ${tile(s.chars ? s.accuracy + "%" : "–", "Accuracy", `${fmt(s.bksp)} corrections`)}
    ${tile(s.active_min >= 120 ? `${Math.floor(s.active_min / 60)}h ${s.active_min % 60}m` : `${s.active_min}m`, "Time typing", `in ${plural(s.sessions, "session")}`)}
    ${tile(fmt(s.keys), "Key presses", "every key, shortcuts included")}
    <section class="card c5">
      <div class="head"><h2>Where you type</h2><div class="seg">
        <button data-act="byGroup" aria-pressed="${!state.byApp}">Groups</button>
        <button data-act="byApp" aria-pressed="${state.byApp}">Apps</button></div></div>
      ${parts.length ? `<div class="stack">${stack}</div><div class="shares">${list}</div>` : `<p class="empty-note">Nothing typed in this period.</p>`}
    </section>
    <section class="card c7">
      <div class="head"><h2>Activity</h2><span class="sub">last 26 weeks</span></div>
      <div class="heat-wrap"><div class="months">${monthRow}</div>
        <div class="heat-body"><div class="days"><span>Mon</span><span></span><span>Wed</span><span></span><span>Fri</span><span></span><span></span></div>
        <div class="heat dots">${cells}</div></div></div>
      <div class="legend">Fewer words <i></i><i class="l1"></i><i class="l2"></i><i class="l3"></i><i class="l4"></i> More</div>
    </section>
    ${insightCard(s, !weekCard(s.week))}
    ${weekCard(s.week)}
  </div>`;
}

const KEY_ROWS = [
  [["`", 192], ["1", 49], ["2", 50], ["3", 51], ["4", 52], ["5", 53], ["6", 54], ["7", 55], ["8", 56], ["9", 57], ["0", 48], ["-", 189], ["=", 187], ["Backspace", 8, 2]],
  [["Tab", 9, 1.5], ["Q", 81], ["W", 87], ["E", 69], ["R", 82], ["T", 84], ["Y", 89], ["U", 85], ["I", 73], ["O", 79], ["P", 80], ["[", 219], ["]", 221], ["\\", 220, 1.5]],
  [["Caps", 20, 1.75], ["A", 65], ["S", 83], ["D", 68], ["F", 70], ["G", 71], ["H", 72], ["J", 74], ["K", 75], ["L", 76], [";", 186], ["'", 222], ["Enter", 13, 2.25]],
  [["Shift", 160, 2.25], ["Z", 90], ["X", 88], ["C", 67], ["V", 86], ["B", 66], ["N", 78], ["M", 77], [",", 188], [".", 190], ["/", 191], ["Shift", 161, 2.75]],
  [["Ctrl", 162, 1.25], ["Win", 91, 1.25], ["Alt", 164, 1.25], ["Space", 32, 6.25], ["Alt", 165, 1.25], ["Win", 92, 1.25], ["Menu", 93, 1.25], ["Ctrl", 163, 1.25]],
];

function viewKeyboard(s) {
  const km = { ...s.keymap };
  // Fold the side-less modifier codes into the left keys.
  [[16, 160], [17, 162], [18, 164]].forEach(([from, to]) => { km[to] = (km[to] || 0) + (km[from] || 0); });
  const max = Math.max(1, ...KEY_ROWS.flat().map((k) => km[k[1]] || 0));
  const rows = KEY_ROWS.map((row) => `<div class="row">${row.map(([label, vk, w]) => {
    const n = km[vk] || 0;
    const heat = n ? Math.round(12 + 88 * Math.sqrt(n / max)) : 0;
    return `<div class="key ${heat > 60 ? "hot" : ""}" style="--w:${w || 1};--heat:${heat}" title="${esc(label)}: ${plural(n, "press")}${n === 1 ? "" : ""}">${esc(label)}</div>`;
  }).join("")}</div>`).join("");
  const top = s.shortcuts.length ? s.shortcuts[0][1] : 1;
  return `<div class="grid">
    <section class="card c8">
      <div class="head"><h2>Keyboard heatmap</h2><span class="label">${fmt(s.keys)} key presses</span></div>
      <div class="kb" role="img" aria-label="Keyboard shaded by how often each key is pressed">${rows}</div>
      <div class="legend" style="justify-content:center">Less <i></i><i class="l1"></i><i class="l2"></i><i class="l3"></i><i class="l4"></i> More</div>
    </section>
    <section class="card c4" style="--valw:44px">
      <div class="head"><h2>Shortcuts</h2><span class="label">Most used</span></div>
      ${s.shortcuts.map(([name, n]) => barRow(name, (100 * n) / top, fmt(n))).join("") || `<p class="empty-note">No shortcuts in this period.</p>`}
    </section>
  </div>`;
}

// ---------- practice drill ----------
// state.drill: { words, pairs, focus, target, typed, errors, keys, start, result }

function drillCard(s) {
  const d = state.drill;
  if (!d) {
    return `<section class="card drill">
      <div class="head"><h2>Practice drill</h2><span class="label">About one minute</span></div>
      <p class="sub" style="margin-top:0">Thirty words picked from your own slowest letter pairs and the words you correct most. Typing here is not added to your statistics.</p>
      <div class="row-btns"><button class="btn primary" data-act="drillStart">Start a drill</button></div>
    </section>`;
  }
  const chips = [...d.pairs.map((p) => `<span class="chip">${esc(p)}</span>`), ...d.focus.map((w) => `<span class="chip">${esc(w)}</span>`)].join(" ");
  const targets = chips ? `<p class="sub drill-targets">Targets: ${chips}</p>` : `<p class="sub drill-targets">Not enough history yet, so these are common words.</p>`;
  if (d.result) {
    const r = d.result, avg = Math.round(s.avg_wpm || 0), diff = r.wpm - avg;
    const versus = avg ? (diff === 0 ? `the same as your usual ${avg} wpm` : `${Math.abs(diff)} wpm ${diff > 0 ? "above" : "below"} your usual ${avg} wpm`) : "";
    return `<section class="card drill">
      <div class="head"><h2>Practice drill</h2><span class="label">Finished</span></div>
      <div class="drill-result"><div><span class="big num">${r.wpm}</span><span class="unit">wpm</span></div>
        <div><span class="big num">${r.accuracy}%</span><span class="unit">accuracy</span></div>
        <div><span class="big num">${r.seconds}s</span><span class="unit">time</span></div></div>
      <p class="sub">${versus ? `That is ${versus}. ` : ""}${r.missed.length ? `Slipped on: ${r.missed.map((w) => `<b>${esc(w)}</b>`).join(", ")}.` : "No slips."}</p>
      ${targets}
      <div class="row-btns"><button class="btn primary" data-act="drillStart">Another drill</button><button class="btn" data-act="drillClose">Close</button></div>
    </section>`;
  }
  return `<section class="card drill">
    <div class="head"><h2>Practice drill</h2><span class="label" id="drillClock">Starts when you type</span></div>
    ${targets}
    <div class="drill-text" id="drillText" aria-label="Words to type"></div>
    <input id="drillInput" class="drill-input" autocomplete="off" autocapitalize="off" spellcheck="false" aria-label="Type the words shown above">
    <div class="row-btns"><span class="sub">Click the words if typing does nothing. Backspace fixes mistakes.</span><button class="btn" data-act="drillClose">Cancel</button></div>
  </section>`;
}

/// Redraws only the words, so the hidden input keeps its focus.
function paintDrill() {
  const d = state.drill, box = $("drillText");
  if (!d || !box) return;
  let html = "";
  for (let i = 0; i < d.target.length; i++) {
    const ch = d.target[i], typed = d.typed[i];
    const cls = i === d.typed.length ? "cur" : typed === undefined ? "" : typed === ch ? "ok" : "bad";
    html += `<span class="${cls}">${ch === " " ? (cls === "bad" ? "\u00b7" : " ") : esc(ch)}</span>`;
  }
  box.innerHTML = html;
  if (d.start) $("drillClock").textContent = `${Math.round((performance.now() - d.start) / 1000)}s`;
}

function drillInput(value) {
  const d = state.drill;
  if (!d || d.result) return;
  value = value.slice(0, d.target.length);
  if (!d.start && value.length) d.start = performance.now();
  if (value.length > d.typed.length) {
    // New characters: count each, and note the word of any wrong one.
    for (let i = d.typed.length; i < value.length; i++) {
      d.keys++;
      if (value[i] !== d.target[i]) {
        d.errors++;
        d.missed.add(d.target.slice(0, i + 1).split(" ").length - 1);
      }
    }
  }
  d.typed = value;
  if (value.length === d.target.length) {
    const seconds = Math.max(1, (performance.now() - d.start) / 1000);
    d.result = {
      wpm: Math.round(d.target.length / 5 / (seconds / 60)),
      accuracy: Math.max(0, Math.round((100 * (d.keys - d.errors)) / Math.max(1, d.keys))),
      seconds: Math.round(seconds),
      missed: [...new Set([...d.missed].map((i) => d.words[i]))].slice(0, 6),
    };
    return render();
  }
  paintDrill();
}

async function drillStart() {
  const got = await invoke("get_drill");
  state.drill = { ...got, target: got.words.join(" "), typed: "", errors: 0, keys: 0, start: 0, result: null, missed: new Set() };
  render();
}

function viewPractice(s) {
  return `<div class="grid">
    ${drillCard(s)}
    <section class="card c6">
      <div class="head"><h2>Slowest letter pairs</h2><span class="label">Worth practising</span></div>
      ${table(["Pair", "Average gap", "Times"], s.slow_pairs.map((p) => [p.pair, `${p.ms} ms`, fmt(p.n)]), "Appears after a little more typing.")}
    </section>
    <section class="card c6">
      <div class="head"><h2>Fastest letter pairs</h2><span class="label">Your strengths</span></div>
      ${table(["Pair", "Average gap", "Times"], s.fast_pairs.map((p) => [p.pair, `${p.ms} ms`, fmt(p.n)]), "Appears after a little more typing.")}
    </section>
    <section class="card c6">
      <div class="head"><h2>Most corrected words</h2><span class="label">Needed a backspace</span></div>
      ${table(["Word", "Corrected", "Share"], s.typos.map((w) => [w.word, fmt(w.n), `${w.rate}%`]), "No corrected dictionary words yet.")}
    </section>
    <section class="card c6">
      <div class="head"><h2>Most typed words</h2><span class="label">Dictionary words only</span></div>
      ${table(["Word", "Times", "Corrected"], s.top_words.map((w) => [w.word, fmt(w.n), `${w.rate}%`]), "No dictionary words yet.")}
    </section>
    <section class="card">
      <div class="head"><h2>Your slips</h2><span class="label">${state.cfg.suggest ? "Learned from your corrections" : "Turned off in Settings"}</span></div>
      ${table(["You type", "You mean", "Times corrected"], (s.slips || []).map((p) => [p.wrong, p.right, fmt(p.n)]), "When you misspell a word and correct it, the pair appears here. After two corrections of the same slip, the edge meter shows the right word when you type it wrong again. Nothing is typed for you.")}
    </section>
    <section class="card"><p class="note" style="margin:0">Only words found in the built-in word list are counted. Passwords, names, codes and anything with a digit are never stored, and the order you type words in is not kept.</p></section>
  </div>`;
}

function viewPatterns(s) {
  const hourLabels = s.hours.map((_, h) => ({ short: h % 3 === 0 ? String(h).padStart(2, "0") : "", full: `${String(h).padStart(2, "0")}:00` }));
  const dayNames = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
  const dayLabels = dayNames.map((d) => ({ short: d.slice(0, 3), full: d }));
  const weekLabels = s.weeks.map((w) => ({ short: `${+w.start.slice(8)}/${+w.start.slice(5, 7)}`, full: `Week of ${w.start}` }));
  const speeds = s.weeks.map((w) => w.wpm).filter(Boolean);
  const lo = Math.min(...speeds), hi = Math.max(...speeds), spread = Math.max(1, hi - lo);
  const pts = s.weeks.map((w, i) => (w.wpm ? [(100 * (i + 0.5)) / s.weeks.length, 88 - (76 * (w.wpm - lo)) / spread] : null)).filter(Boolean);
  const line = pts.length > 1
    ? `<svg class="line" viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label="Speed per week"><polyline points="${pts.map((p) => p.join(",")).join(" ")}"/></svg>`
    : `<p class="empty-note">Needs two weeks of typing.</p>`;
  const best = [...s.hours.keys()].filter((h) => s.hours[h].words >= 50).sort((a, b) => s.hours[b].wpm - s.hours[a].wpm)[0];
  return `<div class="grid">
    <section class="card c8">
      <div class="head"><h2>Hour of day</h2><span class="label">${best == null ? "Words typed" : `Fastest around ${String(best).padStart(2, "0")}:00`}</span></div>
      ${columns(s.hours, hourLabels, "hour")}
    </section>
    <section class="card c4">
      <div class="head"><h2>Day of week</h2><span class="label">Words typed</span></div>
      ${columns(s.weekdays, dayLabels, "weekday")}
    </section>
    <section class="card c4">
      <div class="head"><h2>Speed, last 12 weeks</h2><span class="label">${speeds.length ? `${Math.round(lo)} to ${Math.round(hi)} wpm` : "wpm"}</span></div>
      ${line}
    </section>
    <section class="card c4">
      <div class="head"><h2>Words, last 12 weeks</h2><span class="label">per week</span></div>
      ${columns(s.weeks, weekLabels.map((l, i) => ({ ...l, short: i % 3 === 0 ? l.short : "" })), "week")}
    </section>
    <section class="card c4">
      <div class="head"><h2>Records</h2><span class="label">Personal bests</span></div>
      <div class="kv"><span>Most words in a day</span><span class="num">${s.best_day_words ? `${fmt(s.best_day_words)} on ${s.best_day_date}` : "–"}</span></div>
      <div class="kv"><span>Fastest day</span><span class="num">${s.best_wpm ? `${Math.round(s.best_wpm)} wpm on ${s.best_wpm_date}` : "–"}</span></div>
      <div class="kv"><span>Longest streak</span><span class="num">${plural(s.longest_streak, "day")}</span></div>
      <div class="kv"><span>Longest session</span><span class="num">${plural(s.longest_session_min, "minute")}</span></div>
      <div class="kv"><span>Average session</span><span class="num">${s.avg_session_min} min</span></div>
    </section>
  </div>`;
}

function viewSettings(s, c) {
  const opt = (v, cur, text) => `<option value="${esc(v)}" ${String(v) === String(cur) ? "selected" : ""}>${esc(text)}</option>`;
  const apps = [...new Set([...s.apps.map((a) => a.app), ...Object.keys(c.groups)])].sort();
  const groupOf = (app) => c.groups[app] || (s.apps.find((a) => a.app === app) || {}).group || "Other";
  return `<div class="grid">
    <section class="card c6"><div class="head"><h2>Measuring</h2></div><div class="form">
      <label class="field"><span>Pause that ends a typing burst<small>Longer pauses (thinking, reading) do not count as typing time. Changing this recalculates all past speeds.</small></span>
        <select data-cfg="gap_secs" data-num>${[1, 2, 3, 5, 10, 30].map((g) => opt(g, c.gap_secs, `${g} second${g > 1 ? "s" : ""}`)).join("")}</select></label>
      <label class="field"><span>Daily word goal<small>0 turns the goal off.</small></span>
        <input type="number" min="0" max="100000" step="100" data-cfg="goal_words" data-num value="${c.goal_words}"></label>
      <label class="field"><span>Break reminder<small>Minutes of steady typing before a gentle reminder. 0 turns it off.</small></span>
        <input type="number" min="0" max="600" step="5" data-cfg="break_minutes" data-num value="${c.break_minutes}"></label>
      <label class="field"><span>Notice when I am tiring<small>After 20 minutes of steady typing, suggests a break if your speed has dropped or you are correcting much more than when you started. At most once per stretch.</small></span>
        <input type="checkbox" data-cfg="tired_break" ${c.tired_break ? "checked" : ""}></label>
      <label class="field"><span>Suggest the right word<small>Learns the slips you correct yourself (a misspelling and the word you meant) and shows the right word on the edge meter when you repeat one. It never types or changes anything.</small></span>
        <input type="checkbox" data-cfg="suggest" ${c.suggest ? "checked" : ""}></label>
      <label class="field"><span>Goals, records and weekly summary<small>A short notice when you reach your daily goal, beat your biggest day, hit a streak, and on the first typing of a new week.</small></span>
        <input type="checkbox" data-cfg="celebrate" ${c.celebrate ? "checked" : ""}></label>
      <label class="field"><span>Pause tracking<small>Nothing is counted while paused.</small></span>
        <input type="checkbox" data-cfg="paused" ${c.paused ? "checked" : ""}></label>
      <div class="field"><span>Pause for a while<small>Tracking comes back on by itself. Also in the tray icon's menu.</small></span>
        <span class="row-btns"><button class="btn" data-act="pauseFor" data-min="15">15 minutes</button><button class="btn" data-act="pauseFor" data-min="60">1 hour</button></span></div>
      <label class="field"><span>Pause shortcut<small>Ctrl+Alt+P pauses and resumes from any app.</small></span>
        <input type="checkbox" data-cfg="hotkey" ${c.hotkey ? "checked" : ""}></label>
    </div></section>
    <section class="card c6"><div class="head"><h2>Appearance and startup</h2></div><div class="form">
      <label class="field"><span>Theme</span><select data-cfg="theme">${opt("system", c.theme, "Follow Windows")}${opt("dark", c.theme, "Dark")}${opt("light", c.theme, "Light")}</select></label>
      <label class="field"><span>Accent colour</span><input type="color" data-cfg="accent" value="${esc(c.accent)}"></label>
      <label class="field"><span>Edge meter<small>A slim pill at the screen edge; hover it for live speed. Drag it to any edge or corner.</small></span>
        <input type="checkbox" data-cfg="pill" ${c.pill ? "checked" : ""}></label>
      <label class="field"><span>Start with Windows<small>Starts hidden in the tray.</small></span>
        <input type="checkbox" data-act="autostart" ${state.autostart ? "checked" : ""}></label>
    </div></section>
    <section class="card c6"><div class="head"><h2>App groups</h2><span class="label">${apps.length} apps</span></div>
      ${apps.map((a) => `<label class="field" style="padding:3px 0"><span>${esc(appName(a))}</span>
        <select data-group="${esc(a)}">${GROUPS.map((g) => opt(g, groupOf(a), g)).join("")}</select></label>`).join("") || `<p class="empty-note">Apps appear here once you have typed in them.</p>`}
    </section>
    <section class="card c6"><div class="head"><h2>Never record these apps</h2></div>
      <p class="sub" style="margin-top:0">One program name per line, for example <b>keepass.exe</b>.</p>
      <textarea id="excluded" spellcheck="false">${esc(c.excluded.join("\n"))}</textarea>
      <div class="row-btns" style="margin-top:8px"><button class="btn" data-act="saveExcluded">Save list</button></div>
      <hr>
      <div class="head"><h2>Your data</h2></div>
      <p class="note" style="margin-top:0">Stored only on this computer, in <b>${esc(state.dir)}</b>, as plain text files you can open and read. typetrace never connects to the internet.</p>
      <div class="row-btns"><button class="btn" data-act="export" data-format="csv">Export CSV</button><button class="btn" data-act="export" data-format="json">Export JSON</button></div>
      <div class="row-btns" style="margin-top:10px"><input type="date" id="delFrom" aria-label="Delete from"><span>to</span><input type="date" id="delTo" aria-label="Delete to">
        <button class="btn danger" data-act="deleteRange">Delete these days</button></div>
      <div class="row-btns" style="margin-top:10px"><button class="btn danger" data-act="deleteAll">Delete all data</button></div>
      <p class="note" id="msg" role="status">${esc(state.msg)}</p>
    </section>
    <section class="card"><div class="head"><h2>Your own words</h2><span class="label">${plural(state.words.length, "word")}</span></div>
      <p class="sub" style="margin-top:0">typetrace only tallies words it knows (about 79,000 English words). Add words it should also count, such as Hindi words in English letters, product names or technical terms. Separate them with spaces or new lines. Letters a to z only.</p>
      <textarea id="ownWords" spellcheck="false" placeholder="namaste accha tauri">${esc(state.words.join(" "))}</textarea>
      <div class="row-btns" style="margin-top:8px"><button class="btn" data-act="saveWords">Save words</button><span class="note" role="status">${esc(state.wordsMsg)}</span></div>
      <p class="note">Never add a password here: every word in this list is counted and stored by name.</p>
    </section>
  </div>`;
}

// ---------- rendering and events ----------

function render() {
  const s = state.stats, c = state.cfg;
  $("tabs").innerHTML = TABS.map((t) => `<button role="tab" data-tab="${t}" aria-selected="${t === state.tab}">${t}</button>`).join("");
  $("ranges").innerHTML = RANGES.map(([id, name]) => `<button data-range="${id}" aria-pressed="${id === state.range}">${name}</button>`).join("");
  $("ranges").style.visibility = state.tab === "Settings" ? "hidden" : "visible";
  paintPaused();
  if (!s.has_data && state.tab !== "Settings") {
    $("view").innerHTML = `<div class="card welcome"><h2>typetrace is counting</h2>
      <p class="sub">Type anywhere for a minute, then come back. Your numbers appear here.<br>
      It counts keys and timing only. What you type is never stored.</p></div>`;
    return;
  }
  const views = { Insights: viewInsights, Keyboard: viewKeyboard, Practice: viewPractice, Patterns: viewPatterns, Settings: viewSettings };
  $("view").innerHTML = views[state.tab](s, c);
  if (state.tab === "Practice" && state.drill && !state.drill.result) {
    paintDrill();
    $("drillInput").value = state.drill.typed;
    $("drillInput").focus();
  }
}

let armed = null; // a delete button waits for a second click
document.addEventListener("click", async (e) => {
  if (e.target.closest("#drillText")) return $("drillInput").focus();
  const b = e.target.closest("button");
  if (!b) return;
  if (b.dataset.tab) { state.tab = b.dataset.tab; state.msg = ""; state.wordsMsg = ""; if (state.tab === "Settings") state.range = "all"; return load(); }
  if (b.dataset.range) { state.range = b.dataset.range; return load(); }
  const act = b.dataset.act;
  if (act === "drillStart") return drillStart();
  if (act === "drillClose") { state.drill = null; return render(); }
  if (act === "pauseFor") {
    await invoke("pause_for", { minutes: Number(b.dataset.min) });
    state.cfg = await invoke("get_config");
    return render();
  }
  if (act === "byApp" || act === "byGroup") { state.byApp = act === "byApp"; return render(); }
  if (act === "saveWords") {
    const typed = $("ownWords").value.split(/\s+/).filter(Boolean);
    state.words = await invoke("set_words", { words: typed });
    const dropped = new Set(typed.map((w) => w.toLowerCase())).size - state.words.length;
    state.wordsMsg = `Saved ${plural(state.words.length, "word")}.${dropped > 0 ? ` ${plural(dropped, "entry").replace("entrys", "entries")} left out (letters a to z only, 2 to 20 letters).` : ""}`;
    return render();
  }
  if (act === "saveExcluded") {
    await saveCfg({ excluded: $("excluded").value.split("\n").map((x) => x.trim()).filter(Boolean) });
    state.msg = "List saved."; return render();
  }
  if (act === "export") {
    try { state.msg = `Saved to ${await invoke("export_data", { format: b.dataset.format })}`; } catch (err) { state.msg = `Export failed: ${err}`; }
    return render();
  }
  if (act === "deleteRange" || act === "deleteAll") {
    const from = act === "deleteRange" ? $("delFrom").value : null, to = act === "deleteRange" ? $("delTo").value : null;
    if (act === "deleteRange" && !(from && to)) { state.msg = "Pick both dates first."; return render(); }
    if (armed !== act) {
      armed = act; b.textContent = "Click again to delete for good";
      setTimeout(() => { if (armed === act) { armed = null; render(); } }, 5000);
      return;
    }
    armed = null;
    try { await invoke("delete_data", { from, to }); state.msg = "Deleted."; } catch (err) { state.msg = String(err); }
    return load();
  }
});

document.addEventListener("input", (e) => { if (e.target.id === "drillInput") drillInput(e.target.value); });
setInterval(() => { if (state.drill && state.drill.start && !state.drill.result) paintDrill(); }, 1000);

document.addEventListener("change", async (e) => {
  const el = e.target;
  if (el.dataset.cfg) {
    const v = el.type === "checkbox" ? el.checked : el.dataset.num !== undefined ? Number(el.value) || 0 : el.value;
    return saveCfg({ [el.dataset.cfg]: v });
  }
  if (el.dataset.group) return saveCfg({ groups: { ...state.cfg.groups, [el.dataset.group]: el.value } });
  if (el.dataset.act === "autostart") {
    try { await invoke("set_autostart", { on: el.checked }); state.autostart = el.checked; state.msg = ""; }
    catch (err) { state.msg = String(err); render(); }
  }
});

async function start() {
  [state.autostart, state.dir, state.words] = await Promise.all([invoke("get_autostart"), invoke("data_dir"), invoke("get_words")]);
  await load();
  // Refresh quietly while the window is in view; never while a form field is in use.
  setInterval(() => {
    const busy = ["INPUT", "SELECT", "TEXTAREA"].includes(document.activeElement?.tagName);
    if (!document.hidden && !busy && !armed) load();
  }, 30000);
  document.addEventListener("visibilitychange", () => { if (!document.hidden && !armed) load(); });
  if (tauri) tauri.event.listen("config", async () => { state.cfg = await invoke("get_config"); applyTheme(); paintPaused(); });
}
start();
