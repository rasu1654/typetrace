// Made-up numbers, used only when the page is opened outside the app
// (for screenshots and for working on the design). Nothing here is real data.
(function () {
  if (window.__TAURI__) return;
  let seed = 7;
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const iso = (d) => d.toISOString().slice(0, 10);
  const askedTheme = new URLSearchParams(location.search).get("theme");
  let cfg = { gap_secs: 5, theme: ["dark", "light"].includes(askedTheme) ? askedTheme : "system", accent: "#1f9e8f", goal_words: 2000, break_minutes: 0, pill: true, pill_edge: "left", pill_pos: 0.5, paused: false, pause_until: 0, hotkey: true, tired_break: true, celebrate: true, suggest: true, summary_week: "", excluded: [], groups: {} };

  let ownWords = ["accha", "namaste"];

  function stats(range) {
    seed = 7;
    const today = new Date(); today.setHours(12);
    const heat = [];
    for (let i = 370; i >= 0; i--) {
      const d = new Date(today); d.setDate(d.getDate() - i);
      const busy = d.getDay() !== 0 && d.getDay() !== 6 ? 0.85 : 0.35;
      heat.push([iso(d), rnd() < busy && i < 150 ? Math.round(300 + rnd() * 3200) : 0]);
    }
    const days = { today: 1, "7d": 7, "30d": 30, all: 371 }[range] || 30;
    const words = heat.slice(-days).reduce((a, h) => a + h[1], 0);
    const apps = [["code.exe", "Coding", 41, 68], ["claude.exe", "AI chat", 22, 74], ["chrome.exe", "Browsing", 14, 61], ["whatsapp.exe", "Messaging", 9, 66],
      ["windowsterminal.exe", "Terminal", 6, 52], ["winword.exe", "Documents", 5, 70], ["outlook.exe", "Email", 3, 63]]
      .map(([app, group, pct, wpm]) => ({ app, group, pct, wpm, words: Math.round((words * pct) / 100) }));
    const hours = Array.from({ length: 24 }, (_, h) => {
      const w = h < 7 ? 0 : Math.round(words * Math.exp(-((h - 15) ** 2) / 30) * 0.09 * (0.7 + rnd() * 0.6));
      return { words: w, wpm: w ? Math.round(58 + rnd() * 14) : 0 };
    });
    const weekdays = [1, 1.1, 0.95, 1.05, 0.9, 0.3, 0.2].map((f) => ({ words: Math.round((words * f) / 5.5), wpm: Math.round(60 + rnd() * 10) }));
    const weeks = Array.from({ length: 12 }, (_, i) => {
      const d = new Date(today); d.setDate(d.getDate() - d.getDay() + 1 - 7 * (11 - i));
      return { start: iso(d), words: Math.round(6000 + rnd() * 6000), wpm: Math.round(56 + i * 0.9 + rnd() * 4) };
    });
    const keymap = {};
    "ETAOINSHRDLCUMWFGYPBVKJXQZ".split("").forEach((ch, i) => { keymap[ch.charCodeAt(0)] = Math.round((words * 5 * 0.11) / (1 + i * 0.45)); });
    Object.assign(keymap, { 32: Math.round(words * 0.95), 8: Math.round(words * 0.3), 13: Math.round(words * 0.08), 160: Math.round(words * 0.12), 162: Math.round(words * 0.1), 190: Math.round(words * 0.06), 188: Math.round(words * 0.05), 9: Math.round(words * 0.03), 164: Math.round(words * 0.02) });
    const row = (word, n, rate) => ({ word, n, rate });
    return {
      range, gap_secs: cfg.gap_secs, has_data: true, wpm: 64.2, wpm_today: 67.5, pct_days: 78, best_wpm: 73.1, slow_wpm: 51.4, best_wpm_date: heat[340][0], avg_wpm: 62.8,
      words, words_prev: range === "all" ? null : Math.round(words * 0.87), keys: Math.round(words * 6.4), chars: words * 5, bksp: Math.round(words * 0.3), accuracy: 94.1,
      today_words: heat[370][1] || 1240, goal: cfg.goal_words, apps,
      groups: apps.map((a) => ({ group: a.group, words: a.words, pct: a.pct })), heat, streak: 6, longest_streak: 19,
      hours, weekdays, weeks, best_day_words: 3480, best_day_date: heat[322][0], sessions: days * 6, longest_session_min: 94, avg_session_min: 17.4, active_min: days * 62,
      keymap, shortcuts: [["Ctrl+V", 412], ["Ctrl+C", 388], ["Alt+Tab", 301], ["Ctrl+S", 244], ["Ctrl+Z", 173], ["Ctrl+A", 96], ["Ctrl+T", 71], ["Ctrl+W", 64], ["Win+V", 38], ["Ctrl+Shift+P", 29]],
      slow_pairs: [["zx", 312, 18], ["qu", 268, 44], ["bn", 241, 37], ["ym", 236, 22], ["xc", 229, 51], ["pl", 214, 63]].map(([pair, ms, n]) => ({ pair, ms, n })),
      fast_pairs: [["th", 82, 2140], ["er", 88, 1620], ["in", 91, 1811], ["he", 93, 1990], ["an", 97, 1502], ["re", 101, 1333]].map(([pair, ms, n]) => ({ pair, ms, n })),
      typos: [row("the", 61, 4.1), row("because", 33, 27.5), row("their", 28, 19.2), row("receive", 17, 44.7), row("really", 15, 12.3), row("people", 12, 8.9)],
      slips: [["becuase", "because", 9], ["wierd", "weird", 6], ["recieve", "receive", 5], ["teh", "the", 4], ["adn", "and", 2]].map(([wrong, right, n]) => ({ wrong, right, n })),
      week: { start: weeks[10].start, end: iso(new Date(new Date(weeks[11].start + "T12:00:00").getTime() - 864e5)), words: 11840, wpm: 65.3, accuracy: 94.6, active_days: 6, active_min: 412,
        top_group: "Coding", top_pct: 43, best_day: iso(new Date(new Date(weeks[10].start + "T12:00:00").getTime() + 2 * 864e5)), best_day_words: 3120, prev_words: 10610, prev_wpm: 63.1, this_words: 4260, this_wpm: 66.8 },
      insights: range === "today" ? [] : ["You type fastest in claude (74 wpm) and slowest in windowsterminal (52 wpm).", "Your fastest hour is around 10:00 (71 wpm). Around 22:00 you slow to 58 wpm.",
        "48% of your words are typed in the afternoon.", "Tuesday is your busiest day, with 21% of your words.", "Over the last four weeks your speed is up 3 wpm on the four weeks before."],
      top_words: [row("the", 1488, 4.1), row("to", 902, 1.2), row("and", 844, 2.3), row("that", 511, 3.8), row("for", 463, 2.0), row("with", 390, 5.1), row("this", 377, 4.4), row("have", 301, 3.3)],
    };
  }

  window.demoInvoke = async (cmd, args = {}) => {
    switch (cmd) {
      case "get_stats": return stats(args.range);
      case "get_config": return { ...cfg };
      case "set_config": cfg = { ...args.cfg }; return { ...cfg };
      case "pause_for": cfg.paused = true; cfg.pause_until = Math.floor(Date.now() / 1000) + args.minutes * 60; return null;
      case "get_live": return { wpm: 66, today_words: 1240, typing: true, paused: cfg.paused, goal: cfg.goal_words };
      case "get_drill": {
        const pool = "quick quiet queen plan place apple because their receive really people simple supply reply bank number yellow symbol excite exact".split(" ");
        return { words: Array.from({ length: 30 }, () => pool[Math.floor(Math.random() * pool.length)]), pairs: ["qu", "pl", "bn", "ym", "xc"], focus: ["because", "their", "receive", "really", "people"] };
      }
      case "get_words": return ownWords;
      case "set_words": ownWords = [...new Set(args.words.map((w) => w.toLowerCase()).filter((w) => /^[a-z]{2,20}$/.test(w)))].sort(); return ownWords;
      case "get_autostart": return false;
      case "data_dir": return "C:\\Users\\you\\AppData\\Roaming\\typetrace";
      case "export_data": return "C:\\Users\\you\\Documents\\typetrace-export.csv";
      default: return null;
    }
  };
})();
