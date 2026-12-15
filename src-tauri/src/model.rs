//! What typetrace keeps on disk. Nothing here can hold the order of typed keys.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Upper edge, in milliseconds, of each pause bucket.
/// A pause between two typed characters lands in the first bucket it fits.
/// Pauses over 60 seconds are not recorded at all.
pub const GAP_EDGES_MS: [u32; 7] = [1000, 2000, 3000, 5000, 10_000, 30_000, 60_000];

/// One minute of typing in one app.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Minute {
    /// Unix time in minutes.
    pub t: i64,
    /// Program name, lower case (for example "chrome.exe").
    pub a: String,
    /// All key presses.
    #[serde(default)]
    pub k: u32,
    /// Typed characters (letters, digits, punctuation, space).
    #[serde(default)]
    pub c: u32,
    /// Backspace presses.
    #[serde(default)]
    pub b: u32,
    /// Total milliseconds of pauses, per bucket of `GAP_EDGES_MS`.
    #[serde(default)]
    pub g: [u32; 7],
    /// Number of pauses, per bucket of `GAP_EDGES_MS`.
    #[serde(default)]
    pub n: [u32; 7],
    /// Words finished in this minute (a run of letters or digits ended by a
    /// space, Enter or Tab). Missing in records written before words were
    /// counted this way; those are estimated as five characters per word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<u32>,
}

/// Tallies for one day. Every field is a count; none keeps order.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct DayAgg {
    /// Presses per key (Windows virtual-key code).
    pub keys: BTreeMap<u16, u32>,
    /// Presses per shortcut, such as "Ctrl+C".
    pub shortcuts: BTreeMap<String, u32>,
    /// Per letter pair: [times typed, total milliseconds between the two letters].
    pub pairs: BTreeMap<String, [u32; 2]>,
    /// Dictionary words typed.
    pub words: BTreeMap<String, u32>,
    /// Dictionary words that needed a backspace while being typed.
    pub typos: BTreeMap<String, u32>,
}

impl DayAgg {
    pub fn merge(&mut self, o: &DayAgg) {
        for (k, v) in &o.keys {
            *self.keys.entry(*k).or_default() += v;
        }
        for (k, v) in &o.shortcuts {
            *self.shortcuts.entry(k.clone()).or_default() += v;
        }
        for (k, v) in &o.pairs {
            let e = self.pairs.entry(k.clone()).or_default();
            e[0] += v[0];
            e[1] += v[1];
        }
        for (k, v) in &o.words {
            *self.words.entry(k.clone()).or_default() += v;
        }
        for (k, v) in &o.typos {
            *self.typos.entry(k.clone()).or_default() += v;
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    /// A pause longer than this many seconds does not count as typing time.
    /// One of 1, 2, 3, 5, 10, 30.
    pub gap_secs: u32,
    /// "system", "dark" or "light".
    pub theme: String,
    /// Accent colour as a hex string.
    pub accent: String,
    /// Daily word goal; 0 turns it off.
    pub goal_words: u32,
    /// Remind to take a break after this many minutes of steady typing; 0 turns it off.
    pub break_minutes: u32,
    /// Show the edge pill.
    pub pill: bool,
    /// Screen edge the pill is docked to: "left", "right", "top" or "bottom".
    pub pill_edge: String,
    /// Where along that edge, from 0 (start) to 1 (end).
    pub pill_pos: f64,
    /// Top-left corner of the screen the pill was last dropped on (several
    /// screens: which one it belongs to). None means the main screen.
    pub pill_screen: Option<[i32; 2]>,
    /// The Start menu entry was made once; it is not made again if deleted.
    pub shortcut_made: bool,
    pub paused: bool,
    /// When a timed pause ends, as Unix seconds; 0 when the pause has no end.
    pub pause_until: i64,
    /// Ctrl+Alt+P pauses and resumes from anywhere.
    pub hotkey: bool,
    /// Suggest a break when speed drops or corrections rise during a long stretch.
    pub tired_break: bool,
    /// Notify on goals reached, records, streaks and the Monday summary.
    pub celebrate: bool,
    /// Learn repeated slips and show the likely right word on the edge meter.
    pub suggest: bool,
    /// Monday (YYYY-MM-DD) of the week whose summary was last announced.
    pub summary_week: String,
    /// Programs that are never recorded.
    pub excluded: Vec<String>,
    /// Program name to group name; overrides the built-in starter list.
    pub groups: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            gap_secs: 5,
            theme: "system".into(),
            accent: "#1f9e8f".into(),
            goal_words: 2000,
            break_minutes: 0,
            pill: true,
            pill_edge: "left".into(),
            pill_pos: 0.5,
            pill_screen: None,
            shortcut_made: false,
            paused: false,
            pause_until: 0,
            hotkey: true,
            tired_break: true,
            celebrate: true,
            suggest: true,
            summary_week: String::new(),
            excluded: Vec::new(),
            groups: BTreeMap::new(),
        }
    }
}

pub const GROUPS: [&str; 8] = [
    "Coding",
    "AI chat",
    "Messaging",
    "Email",
    "Documents",
    "Browsing",
    "Terminal",
    "Other",
];

impl Config {
    pub fn sanitize(&mut self) {
        if ![1, 2, 3, 5, 10, 30].contains(&self.gap_secs) {
            self.gap_secs = 5;
        }
        if !["system", "dark", "light"].contains(&self.theme.as_str()) {
            self.theme = "system".into();
        }
        let hex = self.accent.len() == 7
            && self.accent.starts_with('#')
            && self.accent[1..].chars().all(|c| c.is_ascii_hexdigit());
        if !hex {
            self.accent = "#1f9e8f".into();
        }
        if !["left", "right", "top", "bottom"].contains(&self.pill_edge.as_str()) {
            self.pill_edge = "left".into();
        }
        if !self.pill_pos.is_finite() {
            self.pill_pos = 0.5;
        }
        self.pill_pos = self.pill_pos.clamp(0.0, 1.0);
        self.goal_words = self.goal_words.min(100_000);
        self.break_minutes = self.break_minutes.min(600);
        for e in &mut self.excluded {
            *e = e.trim().to_lowercase();
        }
        self.excluded.retain(|e| !e.is_empty());
    }

    pub fn is_excluded(&self, app: &str) -> bool {
        self.excluded.iter().any(|e| e == app)
    }

    pub fn group_of(&self, app: &str) -> String {
        if let Some(g) = self.groups.get(app) {
            return g.clone();
        }
        default_group(app).to_string()
    }
}

/// Starter list for well-known programs. Users can move any app in settings.
pub fn default_group(app: &str) -> &'static str {
    let stem = app.strip_suffix(".exe").unwrap_or(app);
    match stem {
        "code" | "code - insiders" | "cursor" | "windsurf" | "zed" | "devenv" | "idea64" | "pycharm64"
        | "webstorm64" | "clion64" | "rider64" | "goland64" | "rustrover64" | "studio64" | "sublime_text"
        | "notepad++" | "vim" | "nvim" | "gvim" | "emacs" | "fleet" => "Coding",
        "claude" | "chatgpt" | "copilot" | "ollama app" | "lm studio" | "perplexity" => "AI chat",
        "whatsapp" | "telegram" | "discord" | "slack" | "ms-teams" | "teams" | "signal" | "zoom" | "skype"
        | "element" | "wechat" | "line" => "Messaging",
        "outlook" | "olk" | "thunderbird" | "hxoutlook" | "mailspring" => "Email",
        "winword" | "excel" | "powerpnt" | "onenote" | "notepad" | "wordpad" | "obsidian" | "notion"
        | "soffice.bin" | "swriter" | "scalc" | "typora" | "logseq" | "evernote" | "acrobat" => "Documents",
        "chrome" | "msedge" | "firefox" | "brave" | "opera" | "vivaldi" | "arc" | "zen" | "librewolf" | "chromium" => {
            "Browsing"
        }
        "windowsterminal" | "cmd" | "powershell" | "pwsh" | "wezterm-gui" | "alacritty" | "conhost" | "mintty"
        | "putty" | "warp" | "tabby" => "Terminal",
        _ => "Other",
    }
}
