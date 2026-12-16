//! Turns key presses into counts. The only place typed letters exist is the
//! `word` buffer below: it lives in memory, holds one word at most, and is
//! reduced to a dictionary tally (or dropped) at the next space.

use crate::dict::Dict;
use crate::model::{Config, DayAgg, Minute, GAP_EDGES_MS};
use crate::stats::ACTIVE_DAY_CHARS;
use crate::store::Store;
use chrono::{DateTime, Local, NaiveDate};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct KeyEvent {
    /// Windows virtual-key code.
    pub vk: u16,
    pub down: bool,
    /// Milliseconds from the system's own key clock; only differences are used.
    pub time: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Live {
    /// Speed over the last few seconds; 0 when not typing.
    pub wpm: u32,
    /// All-time average speed, by the same rule as the dashboard.
    pub avg: u32,
    pub today_words: u64,
    pub typing: bool,
    pub paused: bool,
    pub goal: u32,
}

/// Typing inside one stretch: characters, backspaces, and the pauses that
/// count as typing time.
#[derive(Clone, Copy, Default)]
struct Pace {
    c: u32,
    b: u32,
    n: u32,
    ms: u32,
}

impl Pace {
    fn add(&mut self, o: &Pace) {
        self.c += o.c;
        self.b += o.b;
        self.n += o.n;
        self.ms += o.ms;
    }
    fn wpm(&self) -> f64 {
        if self.n < 5 || self.ms == 0 {
            return 0.0;
        }
        (self.n as f64 / 5.0) / (self.ms as f64 / 60_000.0)
    }
    /// Backspaces per typed character.
    fn fixes(&self) -> f64 {
        self.b as f64 / self.c.max(1) as f64
    }
}

/// Why a break is suggested.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Break {
    /// Steady typing for this many minutes (the user's own setting).
    Timed(u32),
    /// Speed fell from `from` to `to` words a minute, or corrections rose.
    Tired { from: u32, to: u32, sloppy: bool },
}

/// Something worth a short notice. Word counts, never text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Milestone {
    /// Today's word goal was reached.
    Goal(u32),
    /// Today passed the biggest earlier day, which had this many words.
    Record(u64),
    /// Days typed in a row, counting today.
    Streak(u32),
    /// Words counted since typetrace was installed.
    Lifetime(u64),
}

const MAX_SLIPS: usize = 2000;

/// True when `a` can be turned into `b` with at most two single-letter
/// changes (a swap of neighbours counts as one).
fn near(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len().abs_diff(b.len()) > 2 {
        return false;
    }
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            d[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let mut best = (d[i - 1][j] + 1)
                    .min(d[i][j - 1] + 1)
                    .min(d[i - 1][j - 1] + (a[i - 1] != b[j - 1]) as usize);
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    best = best.min(d[i - 2][j - 2] + 1);
                }
                best
            };
        }
    }
    (1..=2).contains(&d[a.len()][b.len()])
}

/// The one dictionary word made by swapping two neighbouring letters of
/// `word`; nothing when there is no such word or more than one.
fn swapped(dict: &Dict, word: &str) -> Option<String> {
    let mut found: Option<String> = None;
    let mut b = word.as_bytes().to_vec();
    for i in 0..b.len().saturating_sub(1) {
        if b[i] == b[i + 1] {
            continue;
        }
        b.swap(i, i + 1);
        let cand = String::from_utf8_lossy(&b).into_owned();
        b.swap(i, i + 1);
        if dict.contains(&cand) {
            if found.as_ref().is_some_and(|f| *f != cand) {
                return None;
            }
            found = Some(cand);
        }
    }
    found
}

const STREAK_MARKS: [u32; 8] = [3, 7, 14, 30, 50, 100, 200, 365];
const LIFETIME_MARKS: [u64; 11] = [
    1_000, 5_000, 10_000, 25_000, 50_000, 100_000, 250_000, 500_000, 1_000_000, 2_000_000, 5_000_000,
];
/// A stretch must be this long before tiredness is judged.
const TIRED_AFTER_MIN: i64 = 20;

pub struct Tracker {
    pub cfg: Config,
    store: Arc<Store>,
    dict: Dict,
    minutes: HashMap<(i64, String), Minute>,
    day: DayAgg,
    day_date: NaiveDate,
    dirty: bool,
    pressed: [bool; 256],
    last_type: Option<(u32, String)>,
    last_letter: Option<(u8, u32)>,
    word: String,
    word_bksp: bool,
    last_app: String,
    recent: VecDeque<i64>,
    /// A run of letters or digits is being typed; the next space makes it a word.
    in_word: bool,
    /// The word as it stood before the first backspace in it.
    word_first: String,
    /// An unknown word just ended by a space; a backspace right after reopens it.
    undone: Option<String>,
    /// Misspelling to (the word it was corrected to, times).
    slips: BTreeMap<String, (String, u32)>,
    slips_dirty: bool,
    /// The right word for a slip just typed, waiting to be shown.
    hint: Option<String>,
    today_words: u64,
    told_words: u64,
    today_chars: u64,
    /// Today's pauses per bucket: total milliseconds and how many.
    today_gaps: ([u64; 7], [u64; 7]),
    /// The same, summed over all days before today.
    past_gaps: ([u64; 7], [u64; 7]),
    run_start: i64,
    last_char_ms: i64,
    break_sent: bool,
    /// The first ten minutes of the current stretch.
    run_base: Pace,
    /// The last few minutes of the current stretch, one entry per minute.
    run_recent: VecDeque<(i64, Pace)>,
    /// Words on the biggest day before today.
    best_day: u64,
    /// Words typed on all days before today.
    before_today: u64,
    /// Days typed in a row, ending yesterday.
    streak_before: u32,
    /// Today's characters when milestones were last checked.
    told_chars: u64,
}

fn is_modifier(vk: u16) -> bool {
    matches!(vk, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C)
}
fn is_letter(vk: u16) -> bool {
    (0x41..=0x5A).contains(&vk)
}
fn is_digit(vk: u16) -> bool {
    matches!(vk, 0x30..=0x39 | 0x60..=0x69)
}
fn is_punct(vk: u16) -> bool {
    matches!(vk, 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2 | 0x6A..=0x6F)
}

fn key_name(vk: u16) -> String {
    match vk {
        0x41..=0x5A | 0x30..=0x39 => (vk as u8 as char).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x1B => "Esc".into(),
        0x20 => "Space".into(),
        0x21 => "PgUp".into(),
        0x22 => "PgDn".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2C => "PrtSc".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => format!("Key{vk}"),
    }
}

fn gap_bucket(ms: u32) -> Option<usize> {
    GAP_EDGES_MS.iter().position(|e| ms < *e)
}

/// What is already saved, seen from `day`.
#[derive(Default)]
struct History {
    today_words: u64,
    today_chars: u64,
    today_gaps: ([u64; 7], [u64; 7]),
    past_gaps: ([u64; 7], [u64; 7]),
    best_day: u64,
    before_today: u64,
    streak_before: u32,
}

fn history(store: &Store, day: NaiveDate) -> History {
    let mut h = History::default();
    let mut by_day: HashMap<NaiveDate, crate::stats::Acc> = HashMap::new();
    let mut today = crate::stats::Acc::default();
    for m in store.load_minutes() {
        let d = crate::store::local_date(m.t);
        if d == day {
            today.add(&m);
            for i in 0..7 {
                h.today_gaps.0[i] += m.g[i] as u64;
                h.today_gaps.1[i] += m.n[i] as u64;
            }
        } else if d < day {
            by_day.entry(d).or_default().add(&m);
            for i in 0..7 {
                h.past_gaps.0[i] += m.g[i] as u64;
                h.past_gaps.1[i] += m.n[i] as u64;
            }
        }
    }
    h.today_chars = today.c;
    h.today_words = today.words();
    h.best_day = by_day.values().map(|a| a.words()).max().unwrap_or(0);
    h.before_today = by_day.values().map(|a| a.words()).sum();
    let mut d = day - chrono::Duration::days(1);
    while by_day.get(&d).is_some_and(|a| a.c >= ACTIVE_DAY_CHARS) {
        h.streak_before += 1;
        d -= chrono::Duration::days(1);
    }
    h
}

impl Tracker {
    pub fn new(store: Arc<Store>, now: DateTime<Local>) -> Tracker {
        let cfg = store.load_config();
        let dict = Dict::new(store.load_wordlists());
        let slips = store.load_slips();
        let today = now.date_naive();
        let h = history(&store, today);
        Tracker {
            cfg,
            day: store.load_day(today),
            store,
            dict,
            minutes: HashMap::new(),
            day_date: today,
            dirty: false,
            pressed: [false; 256],
            last_type: None,
            last_letter: None,
            word: String::new(),
            word_bksp: false,
            last_app: String::new(),
            recent: VecDeque::new(),
            in_word: false,
            word_first: String::new(),
            undone: None,
            slips,
            slips_dirty: false,
            hint: None,
            today_words: h.today_words,
            told_words: h.today_words,
            today_chars: h.today_chars,
            today_gaps: h.today_gaps,
            past_gaps: h.past_gaps,
            run_start: 0,
            last_char_ms: 0,
            break_sent: false,
            run_base: Pace::default(),
            run_recent: VecDeque::new(),
            best_day: h.best_day,
            before_today: h.before_today,
            streak_before: h.streak_before,
            told_chars: h.today_chars,
        }
    }

    /// Reads today's totals and the records to beat from what is saved.
    fn load_history(&mut self) {
        let h = history(&self.store, self.day_date);
        self.today_words = h.today_words;
        self.told_words = h.today_words;
        self.today_chars = h.today_chars;
        self.today_gaps = h.today_gaps;
        self.past_gaps = h.past_gaps;
        self.best_day = h.best_day;
        self.before_today = h.before_today;
        self.streak_before = h.streak_before;
        self.told_chars = h.today_chars;
    }

    /// Adds one character or backspace to the current stretch.
    fn pace(&mut self, now_ms: i64, c: u32, b: u32, gap: Option<u32>) {
        if self.run_start == 0 {
            return;
        }
        let (n, ms) = match gap {
            Some(ms) if ms < self.cfg.gap_secs * 1000 => (1, ms),
            _ => (0, 0),
        };
        let add = Pace { c, b, n, ms };
        let minute = now_ms.div_euclid(60_000);
        if now_ms - self.run_start < 10 * 60_000 {
            self.run_base.add(&add);
        }
        if self.run_recent.back().is_none_or(|(t, _)| *t != minute) {
            self.run_recent.push_back((minute, Pace::default()));
        }
        self.run_recent.back_mut().unwrap().1.add(&add);
        while self.run_recent.front().is_some_and(|(t, _)| minute - *t >= 5) {
            self.run_recent.pop_front();
        }
    }

    fn held(&self, codes: &[usize]) -> bool {
        codes.iter().any(|c| self.pressed[*c])
    }

    fn drop_word(&mut self) {
        self.word.clear();
        self.word_first.clear();
        self.word_bksp = false;
        self.last_letter = None;
        self.undone = None;
    }

    /// A word boundary was typed: tally the word if the dictionary knows it.
    /// Otherwise, if it looks like a slip, note the likely right word.
    fn finish_word(&mut self) {
        let word = std::mem::take(&mut self.word);
        let first = std::mem::take(&mut self.word_first);
        let fixed = self.word_bksp;
        self.drop_word();
        if !(2..=20).contains(&word.len()) {
            return;
        }
        if self.dict.contains(&word) {
            *self.day.words.entry(word.clone()).or_default() += 1;
            if fixed {
                *self.day.typos.entry(word.clone()).or_default() += 1;
            }
            // A misspelling corrected to a known word: remember the pair.
            if self.cfg.suggest && fixed && first.len() >= 3 && !self.dict.contains(&first) && near(&first, &word) {
                let room = self.slips.len() < MAX_SLIPS;
                match self.slips.get_mut(&first) {
                    Some(e) if e.0 == word => e.1 += 1,
                    Some(e) => *e = (word, 1),
                    None if room => {
                        self.slips.insert(first, (word, 1));
                    }
                    None => {}
                }
                self.slips_dirty = true;
            }
        } else if self.cfg.suggest && word.len() >= 3 {
            let learned = self.slips.get(&word).filter(|e| e.1 >= 2).map(|e| e.0.clone());
            self.hint = learned.or_else(|| swapped(&self.dict, &word));
            self.undone = Some(word);
        }
    }

    /// The right word for a slip typed since the last call, if any.
    pub fn take_hint(&mut self) -> Option<String> {
        self.hint.take()
    }

    /// Learned slips, most corrected first: (misspelling, right word, times).
    pub fn slips(&self) -> Vec<(String, String, u32)> {
        let mut v: Vec<_> = self
            .slips
            .iter()
            .map(|(w, (r, n))| (w.clone(), r.clone(), *n))
            .collect();
        v.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
        v
    }

    /// One more finished word in this minute and today.
    fn word_done(&mut self, key: &(i64, String)) {
        if std::mem::take(&mut self.in_word) {
            if let Some(m) = self.minutes.get_mut(key) {
                m.w = Some(m.w.unwrap_or(0) + 1);
            }
            self.today_words += 1;
        }
    }

    /// Reads the user's word lists again (after they were edited in Settings).
    pub fn reload_dict(&mut self) {
        self.dict = Dict::new(self.store.load_wordlists());
        self.drop_word();
    }

    pub fn dict(&self) -> &Dict {
        &self.dict
    }

    /// Counts one key event. Returns true when it was the pause shortcut
    /// (Ctrl+Alt+P), which is never counted as typing.
    pub fn on_key(&mut self, ev: KeyEvent, app: &str, now: DateTime<Local>) -> bool {
        let vk = ev.vk;
        let idx = (vk as usize).min(255);
        if !ev.down {
            self.pressed[idx] = false;
            return false;
        }
        if self.pressed[idx] {
            return false; // key held down: auto-repeat
        }
        self.pressed[idx] = true;

        if self.cfg.hotkey
            && vk == 0x50
            && self.held(&[0x11, 0xA2, 0xA3])
            && self.held(&[0x12, 0xA4, 0xA5])
            && !self.held(&[0x10, 0xA0, 0xA1, 0x5B, 0x5C])
        {
            self.drop_word();
            return true;
        }
        self.count_key(ev, app, now);
        false
    }

    fn count_key(&mut self, ev: KeyEvent, app: &str, now: DateTime<Local>) {
        let vk = ev.vk;
        if self.cfg.paused || app.is_empty() || self.cfg.is_excluded(app) {
            self.drop_word();
            self.in_word = false;
            self.last_type = None;
            return;
        }
        if now.date_naive() != self.day_date {
            self.flush();
            self.day_date = now.date_naive();
            self.day = self.store.load_day(self.day_date);
            self.load_history();
        }
        if app != self.last_app {
            self.drop_word();
            self.in_word = false;
            self.last_app = app.to_string();
        }

        let minute = now.timestamp().div_euclid(60);
        let key = (minute, app.to_string());
        self.minutes
            .entry(key.clone())
            .or_insert_with(|| Minute {
                t: minute,
                a: app.to_string(),
                w: Some(0),
                ..Default::default()
            })
            .k += 1;
        *self.day.keys.entry(vk).or_default() += 1;
        self.dirty = true;

        if is_modifier(vk) {
            return;
        }

        let ctrl = self.held(&[0x11, 0xA2, 0xA3]);
        let alt = self.held(&[0x12, 0xA4, 0xA5]);
        let win = self.held(&[0x5B, 0x5C]);
        if ctrl || alt || win {
            let mut name = String::new();
            if ctrl {
                name.push_str("Ctrl+");
            }
            if alt {
                name.push_str("Alt+");
            }
            if self.held(&[0x10, 0xA0, 0xA1]) {
                name.push_str("Shift+");
            }
            if win {
                name.push_str("Win+");
            }
            name.push_str(&key_name(vk));
            *self.day.shortcuts.entry(name).or_default() += 1;
            self.drop_word();
            self.in_word = false;
            return;
        }

        if vk == 0x08 {
            self.minutes.get_mut(&key).unwrap().b += 1;
            if let (true, Some(back)) = (self.word.is_empty(), self.undone.take()) {
                // This backspace removed the space after a misspelt word: reopen it.
                self.word_first = back.clone();
                self.word = back;
            } else {
                if !self.word_bksp {
                    self.word_first = self.word.clone();
                }
                self.word.pop();
            }
            self.word_bksp = true;
            self.last_letter = None;
            self.last_type = Some((ev.time, app.to_string()));
            self.pace(now.timestamp_millis(), 0, 1, None);
            return;
        }

        let letter = is_letter(vk);
        if letter || is_digit(vk) || is_punct(vk) || vk == 0x20 {
            let m = self.minutes.get_mut(&key).unwrap();
            let mut gap = None;
            if let Some((t, a)) = &self.last_type {
                if a == app {
                    let ms = ev.time.wrapping_sub(*t);
                    if let Some(i) = gap_bucket(ms) {
                        m.g[i] += ms;
                        m.n[i] += 1;
                        self.today_gaps.0[i] += ms as u64;
                        self.today_gaps.1[i] += 1;
                        gap = Some(ms);
                    }
                }
            }
            m.c += 1;
            self.last_type = Some((ev.time, app.to_string()));
            self.today_chars += 1;

            let now_ms = now.timestamp_millis();
            if self.last_char_ms == 0 || now_ms - self.last_char_ms > 180_000 {
                self.run_start = now_ms;
                self.break_sent = false;
                self.run_base = Pace::default();
                self.run_recent.clear();
            }
            self.last_char_ms = now_ms;
            self.pace(now_ms, 1, 0, gap);
            self.recent.push_back(now_ms);
            while self.recent.front().is_some_and(|t| now_ms - *t > 10_000) {
                self.recent.pop_front();
            }

            if letter || is_digit(vk) {
                self.in_word = true;
            } else if vk == 0x20 {
                self.word_done(&key);
            }
            if letter {
                self.undone = None;
                let l = (vk as u8).to_ascii_lowercase();
                if let (Some((p, _)), Some(ms)) = (self.last_letter, gap) {
                    if ms < 2000 {
                        let pair = format!("{}{}", p as char, l as char);
                        let e = self.day.pairs.entry(pair).or_default();
                        e[0] += 1;
                        e[1] += ms;
                    }
                }
                self.last_letter = Some((l, ev.time));
                self.word.push(l as char);
                if self.word.len() > 24 {
                    self.drop_word();
                }
            } else if is_digit(vk) {
                self.drop_word(); // anything with a digit is never a tallied word
            } else {
                self.finish_word();
            }
            return;
        }

        match vk {
            0x0D | 0x09 => {
                self.word_done(&key);
                self.finish_word();
            }
            _ => self.drop_word(), // arrows, delete, esc: the word is no longer known
        }
    }

    /// Writes pending counts to disk.
    pub fn flush(&mut self) {
        if !self.minutes.is_empty() {
            let mut v: Vec<Minute> = self.minutes.drain().map(|(_, m)| m).collect();
            v.sort_by(|a, b| (a.t, &a.a).cmp(&(b.t, &b.a)));
            self.store.append_minutes(&v);
        }
        if self.dirty {
            self.store.save_day(self.day_date, &self.day);
            self.dirty = false;
        }
        if std::mem::take(&mut self.slips_dirty) {
            self.store.save_slips(&self.slips);
        }
    }

    /// Forgets everything held in memory (used after the user deletes data).
    pub fn reset(&mut self, now: DateTime<Local>) {
        self.minutes.clear();
        self.dirty = false;
        self.day_date = now.date_naive();
        self.day = self.store.load_day(self.day_date);
        self.slips = self.store.load_slips();
        self.slips_dirty = false;
        self.load_history();
        self.drop_word();
    }

    pub fn live(&self, now: DateTime<Local>) -> Live {
        let now_ms = now.timestamp_millis();
        let fresh: Vec<i64> = self.recent.iter().copied().filter(|t| now_ms - t <= 10_000).collect();
        let typing = self.last_char_ms != 0 && now_ms - self.last_char_ms < 3000;
        let mut wpm = 0;
        if typing && fresh.len() >= 4 {
            let span = (fresh[fresh.len() - 1] - fresh[0]) as f64;
            if span >= 800.0 {
                wpm = (((fresh.len() - 1) as f64 / 5.0) / (span / 60_000.0)).round() as u32;
            }
        }
        let same_day = now.date_naive() == self.day_date;
        let today = if same_day { self.today_words } else { 0 };
        // Average: only pauses up to the user's gap setting count as typing time.
        let (mut ms, mut n) = (0u64, 0u64);
        for (i, edge) in GAP_EDGES_MS.iter().enumerate() {
            if *edge <= self.cfg.gap_secs * 1000 {
                ms += self.past_gaps.0[i] + self.today_gaps.0[i];
                n += self.past_gaps.1[i] + self.today_gaps.1[i];
            }
        }
        let avg = if ms > 0 {
            ((n as f64 / 5.0) / (ms as f64 / 60_000.0)).round() as u32
        } else {
            0
        };
        Live {
            wpm,
            avg,
            today_words: today,
            typing,
            paused: self.cfg.paused,
            goal: self.cfg.goal_words,
        }
    }

    /// A break suggestion, at most once per stretch of steady typing: either
    /// the stretch passed the user's break setting, or the last five minutes
    /// are clearly slower or more error-prone than the stretch's first ten.
    pub fn break_due(&mut self, now: DateTime<Local>) -> Option<Break> {
        let now_ms = now.timestamp_millis();
        if self.break_sent || self.last_char_ms == 0 || now_ms - self.last_char_ms > 180_000 {
            return None;
        }
        let run_min = (now_ms - self.run_start) / 60_000;
        let limit = self.cfg.break_minutes as i64;
        if limit > 0 && run_min >= limit {
            self.break_sent = true;
            return Some(Break::Timed(run_min as u32));
        }
        if !self.cfg.tired_break || run_min < TIRED_AFTER_MIN {
            return None;
        }
        let minute = now_ms.div_euclid(60_000);
        let mut late = Pace::default();
        for (t, p) in &self.run_recent {
            if minute - *t < 5 {
                late.add(p);
            }
        }
        let base = self.run_base;
        if base.c < 250 || late.c < 200 || base.wpm() == 0.0 || late.wpm() == 0.0 {
            return None;
        }
        let slow = late.wpm() <= 0.85 * base.wpm();
        let sloppy = late.fixes() >= 1.5 * base.fixes() && late.fixes() - base.fixes() >= 0.03;
        if (slow && late.fixes() >= base.fixes()) || sloppy {
            self.break_sent = true;
            return Some(Break::Tired {
                from: base.wpm().round() as u32,
                to: late.wpm().round() as u32,
                sloppy,
            });
        }
        None
    }

    /// Goals, records and streaks passed since the last call. Each is reported
    /// once: only the moment today's count crosses the mark.
    pub fn milestones(&mut self, now: DateTime<Local>) -> Vec<Milestone> {
        if now.date_naive() != self.day_date {
            return Vec::new();
        }
        let (old_c, new_c) = (self.told_chars, self.today_chars);
        let (old, new) = (self.told_words, self.today_words);
        self.told_chars = new_c;
        self.told_words = new;
        if (new <= old && new_c <= old_c) || !self.cfg.celebrate {
            return Vec::new();
        }
        let mut out = Vec::new();
        let goal = self.cfg.goal_words as u64;
        if goal > 0 && old < goal && new >= goal {
            out.push(Milestone::Goal(self.cfg.goal_words));
        }
        // A record needs a real day to beat (200 words or more).
        if self.best_day >= 200 && old <= self.best_day && new > self.best_day {
            out.push(Milestone::Record(self.best_day));
        }
        let streak = self.streak_before + 1;
        if old_c < ACTIVE_DAY_CHARS && new_c >= ACTIVE_DAY_CHARS && STREAK_MARKS.contains(&streak) {
            out.push(Milestone::Streak(streak));
        }
        for mark in LIFETIME_MARKS {
            if self.before_today + old < mark && self.before_today + new >= mark {
                out.push(Milestone::Lifetime(mark));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn tracker(name: &str) -> (Tracker, Arc<Store>) {
        let dir = std::env::temp_dir().join(format!("typetrace-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Arc::new(Store::open(dir));
        let now = Local.with_ymd_and_hms(2026, 3, 2, 10, 0, 0).unwrap();
        (Tracker::new(store.clone(), now), store)
    }

    /// Types `text` with `step` ms between keys. '<' is backspace, '^' is Ctrl+C.
    fn type_text(t: &mut Tracker, text: &str, app: &str, step: u32, clock: &mut u32) {
        let base = Local.with_ymd_and_hms(2026, 3, 2, 10, 0, 0).unwrap();
        for ch in text.chars() {
            *clock += step;
            let now = base + chrono::Duration::milliseconds(*clock as i64);
            let press = |t: &mut Tracker, vk: u16, down: bool| t.on_key(KeyEvent { vk, down, time: *clock }, app, now);
            match ch {
                '^' => {
                    press(t, 0xA2, true);
                    press(t, 0x43, true);
                    press(t, 0x43, false);
                    press(t, 0xA2, false);
                }
                _ => {
                    let vk = match ch {
                        ' ' => 0x20,
                        '<' => 0x08,
                        '.' => 0xBE,
                        '0'..='9' => ch as u16,
                        _ => ch.to_ascii_uppercase() as u16,
                    };
                    press(t, vk, true);
                    press(t, vk, false);
                }
            }
        }
    }

    #[test]
    fn counts_chars_pauses_and_words() {
        let (mut t, store) = tracker("basic");
        let mut clock = 0;
        type_text(&mut t, "the cat and the dog ", "code.exe", 200, &mut clock);
        t.flush();
        let mins = store.load_minutes();
        let chars: u32 = mins.iter().map(|m| m.c).sum();
        let pauses: u32 = mins.iter().map(|m| m.n[0]).sum();
        let pause_ms: u32 = mins.iter().map(|m| m.g[0]).sum();
        assert_eq!(chars, 20);
        assert_eq!(pauses, 19);
        assert_eq!(pause_ms, 19 * 200);
        let day = store.load_day(NaiveDate::from_ymd_opt(2026, 3, 2).unwrap());
        assert_eq!(day.words.get("the"), Some(&2));
        assert_eq!(day.words.get("and"), Some(&1));
        assert_eq!(day.pairs.get("th").map(|p| p[0]), Some(2));
        assert!(day.typos.is_empty());
    }

    #[test]
    fn passwords_and_unknown_words_are_never_stored() {
        let (mut t, store) = tracker("secret");
        let mut clock = 0;
        type_text(&mut t, "hunter2 zxqvbnk tr0ub4dor ", "chrome.exe", 150, &mut clock);
        t.flush();
        let day = store.load_day(NaiveDate::from_ymd_opt(2026, 3, 2).unwrap());
        assert!(day.words.is_empty(), "stored: {:?}", day.words);
        let all = std::fs::read_to_string(store.dir.join("days").join("2026-03-02.json")).unwrap();
        assert!(!all.contains("hunter") && !all.contains("zxqvbnk"));
    }

    #[test]
    fn backspace_marks_a_typo_and_shortcuts_are_named() {
        let (mut t, store) = tracker("typo");
        let mut clock = 0;
        type_text(&mut t, "teh<<he ^", "code.exe", 200, &mut clock);
        t.flush();
        let day = store.load_day(NaiveDate::from_ymd_opt(2026, 3, 2).unwrap());
        assert_eq!(day.words.get("the"), Some(&1));
        assert_eq!(day.typos.get("the"), Some(&1));
        assert_eq!(day.shortcuts.get("Ctrl+C"), Some(&1));
        let b: u32 = store.load_minutes().iter().map(|m| m.b).sum();
        assert_eq!(b, 2);
    }

    #[test]
    fn excluded_apps_and_pause_record_nothing() {
        let (mut t, store) = tracker("excluded");
        t.cfg.excluded = vec!["keepass.exe".into()];
        let mut clock = 0;
        type_text(&mut t, "the cat ", "keepass.exe", 200, &mut clock);
        t.cfg.paused = true;
        type_text(&mut t, "the cat ", "code.exe", 200, &mut clock);
        t.flush();
        assert!(store.load_minutes().is_empty());
    }

    #[test]
    fn average_speed_stays_after_typing_stops() {
        let (mut t, _) = tracker("avg");
        let mut clock = 0;
        type_text(&mut t, "the cat and the dog ", "code.exe", 200, &mut clock);
        // One key every 200 ms is 60 words a minute.
        let later = Local.with_ymd_and_hms(2026, 3, 2, 10, 5, 0).unwrap();
        let live = t.live(later);
        assert_eq!((live.wpm, live.typing, live.avg), (0, false, 60));
    }

    #[test]
    fn average_speed_is_all_time_and_survives_a_new_day() {
        let (mut t, store) = tracker("avg-all");
        let now = Local.with_ymd_and_hms(2026, 3, 2, 10, 0, 0).unwrap();
        let mut old = Minute {
            t: (now - chrono::Duration::days(3)).timestamp() / 60,
            a: "code.exe".into(),
            ..Default::default()
        };
        old.n[0] = 300;
        old.g[0] = 60_000; // 60 wpm, three days ago
        store.append_minutes(&[old]);
        t.reset(now);
        assert_eq!(t.live(now).avg, 60, "nothing typed today yet");
        assert_eq!(t.live(now + chrono::Duration::days(1)).avg, 60, "after midnight");
    }

    #[test]
    fn pause_shortcut_is_reported_and_not_counted() {
        let (mut t, store) = tracker("hotkey");
        let now = Local.with_ymd_and_hms(2026, 3, 2, 10, 0, 0).unwrap();
        let mut hits = Vec::new();
        for (vk, down) in [
            (0xA2, true),
            (0xA4, true),
            (0x50, true),
            (0x50, false),
            (0xA4, false),
            (0xA2, false),
            (0x50, true),
        ] {
            hits.push(t.on_key(KeyEvent { vk, down, time: 0 }, "code.exe", now));
        }
        assert_eq!(hits, [false, false, true, false, false, false, false]);
        t.flush();
        let day = store.load_day(NaiveDate::from_ymd_opt(2026, 3, 2).unwrap());
        assert!(day.shortcuts.is_empty(), "the pause shortcut must not be tallied");
        assert_eq!(day.keys.get(&0x50), Some(&1)); // only the plain P
    }

    #[test]
    fn slowing_down_in_a_long_stretch_suggests_a_break() {
        let (mut t, _) = tracker("tired");
        let base = Local.with_ymd_and_hms(2026, 3, 2, 10, 0, 0).unwrap();
        let mut clock = 0u32;
        // 21 minutes at 200 ms a key, then 5 minutes at 300 ms a key.
        while clock < 21 * 60_000 {
            type_text(&mut t, "the cat and the dog ", "code.exe", 200, &mut clock);
        }
        let at = |c: u32| base + chrono::Duration::milliseconds(c as i64);
        assert_eq!(t.break_due(at(clock)), None, "steady speed is not tiredness");
        let slow_from = clock;
        while clock < slow_from + 5 * 60_000 {
            type_text(&mut t, "the cat and the dog ", "code.exe", 300, &mut clock);
        }
        assert_eq!(
            t.break_due(at(clock)),
            Some(Break::Tired {
                from: 60,
                to: 40,
                sloppy: false
            })
        );
        assert_eq!(t.break_due(at(clock)), None, "only once per stretch");
        t.cfg.tired_break = false;
        t.break_sent = false;
        assert_eq!(t.break_due(at(clock)), None);
        t.cfg.break_minutes = 25;
        assert_eq!(t.break_due(at(clock)), Some(Break::Timed(25)));
    }

    #[test]
    fn milestones_fire_once_when_crossed() {
        let (mut t, store) = tracker("miles");
        let now = Local.with_ymd_and_hms(2026, 3, 2, 10, 0, 0).unwrap();
        // Two earlier days in a row; the bigger one had 240 words.
        let day = |back: i64, chars: u32| Minute {
            t: (now - chrono::Duration::days(back)).timestamp() / 60,
            a: "code.exe".into(),
            c: chars,
            ..Default::default()
        };
        store.append_minutes(&[day(2, 900), day(1, 1200)]);
        t.reset(now);
        t.cfg.goal_words = 10;
        let mut clock = 0;
        type_text(&mut t, "the cat and the dog ", "code.exe", 200, &mut clock);
        assert_eq!(t.milestones(now), vec![], "20 characters cross nothing");
        for _ in 0..4 {
            type_text(&mut t, "the cat and the dog ", "code.exe", 200, &mut clock);
        }
        // 100 characters: the goal of 10 words and a third day in a row.
        assert_eq!(t.milestones(now), vec![Milestone::Goal(10), Milestone::Streak(3)]);
        assert_eq!(t.milestones(now), vec![]);
        for _ in 0..56 {
            type_text(&mut t, "the cat and the dog ", "code.exe", 200, &mut clock);
        }
        // 305 words today beats 240; 420 + 305 is not yet 1,000 words.
        assert_eq!(t.milestones(now), vec![Milestone::Record(240)]);
        t.cfg.celebrate = false;
        for _ in 0..100 {
            type_text(&mut t, "the cat and the dog ", "code.exe", 200, &mut clock);
        }
        assert_eq!(t.milestones(now), vec![], "turned off");
    }

    #[test]
    fn own_words_are_cleaned_and_counted() {
        let (mut t, store) = tracker("own");
        let saved = store.save_own_words(&[
            "Namaste".into(),
            "accha ".into(),
            "p4ssword".into(),
            "x".into(),
            "two words".into(),
            "accha".into(),
        ]);
        assert_eq!(saved, ["accha", "namaste"]);
        assert_eq!(store.load_own_words(), saved);
        let mut clock = 0;
        type_text(&mut t, "namaste ", "code.exe", 200, &mut clock);
        t.reload_dict();
        type_text(&mut t, "namaste accha ", "code.exe", 200, &mut clock);
        t.flush();
        let day = store.load_day(NaiveDate::from_ymd_opt(2026, 3, 2).unwrap());
        assert_eq!((day.words.get("namaste"), day.words.get("accha")), (Some(&1), Some(&1)));
    }

    #[test]
    fn words_are_counted_at_spaces_not_guessed() {
        let (mut t, store) = tracker("realwords");
        let mut clock = 0;
        // Six words: long ones, a number, one with punctuation inside. 44 characters.
        type_text(
            &mut t,
            "international cooperation 2026 e.g. a hello ",
            "code.exe",
            200,
            &mut clock,
        );
        assert_eq!(
            t.live(Local.with_ymd_and_hms(2026, 3, 2, 10, 1, 0).unwrap())
                .today_words,
            6
        );
        t.flush();
        let mins = store.load_minutes();
        assert_eq!(mins.iter().map(|m| m.w.unwrap()).sum::<u32>(), 6);
        assert_eq!(mins.iter().map(|m| m.c).sum::<u32>(), 44);
    }

    #[test]
    fn slips_are_learned_from_corrections_and_then_suggested() {
        let (mut t, store) = tracker("slips");
        let mut clock = 0;
        // A swap of two letters that makes exactly one real word is suggested at once.
        type_text(&mut t, "becuase ", "code.exe", 200, &mut clock);
        assert_eq!(t.take_hint().as_deref(), Some("because"));
        assert_eq!(t.take_hint(), None);
        // "wierd" swaps into "wired" and "weird": two candidates, so no guess.
        type_text(&mut t, "wierd ", "code.exe", 200, &mut clock);
        assert_eq!(t.take_hint(), None);
        // Typed wrong, space, then fixed: backspace over the space and four letters.
        type_text(&mut t, "<<<<<eird ", "code.exe", 200, &mut clock);
        assert_eq!(t.slips(), vec![("wierd".into(), "weird".into(), 1)]);
        type_text(&mut t, "wierd ", "code.exe", 200, &mut clock);
        assert_eq!(t.take_hint(), None, "one correction is not yet a habit");
        // Fixed again, this time before the space.
        type_text(&mut t, "<<<<<<wierd<<<<eird wierd ", "code.exe", 200, &mut clock);
        assert_eq!(t.take_hint().as_deref(), Some("weird"));
        // Unknown words far from any correction are never kept.
        type_text(&mut t, "zxqvbnk<<<<<<<the ", "code.exe", 200, &mut clock);
        t.flush();
        assert_eq!(store.load_slips().len(), 1);
        t.cfg.suggest = false;
        type_text(&mut t, "becuase ", "code.exe", 200, &mut clock);
        assert_eq!(t.take_hint(), None, "turned off");
    }

    #[test]
    fn held_key_counts_once() {
        let (mut t, store) = tracker("repeat");
        let now = Local.with_ymd_and_hms(2026, 3, 2, 10, 0, 0).unwrap();
        for i in 0..10u32 {
            t.on_key(
                KeyEvent {
                    vk: 0x41,
                    down: true,
                    time: i * 30,
                },
                "code.exe",
                now,
            );
        }
        t.flush();
        assert_eq!(store.load_minutes()[0].c, 1);
    }
}
