//! Everything the dashboard shows, worked out from the stored counts.

use crate::model::{Config, DayAgg, Minute, GAP_EDGES_MS};
use crate::store::local_dt;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Timelike};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Clone, Copy)]
pub struct Acc {
    pub c: u64,
    pub k: u64,
    pub b: u64,
    pub n: [u64; 7],
    pub g: [u64; 7],
    /// Words counted at each space.
    pub w: u64,
    /// Characters of older records that have no word count.
    pub old_c: u64,
}

impl Acc {
    pub fn add(&mut self, m: &Minute) {
        self.c += m.c as u64;
        self.k += m.k as u64;
        self.b += m.b as u64;
        for i in 0..7 {
            self.n[i] += m.n[i] as u64;
            self.g[i] += m.g[i] as u64;
        }
        match m.w {
            Some(w) => self.w += w as u64,
            None => self.old_c += m.c as u64,
        }
    }
    /// Real words where they were counted; five characters a word for older records.
    pub fn words(&self) -> u64 {
        self.w + self.old_c / 5
    }
    /// Words per minute, counting only pauses up to `gap_secs` as typing time.
    /// For speed, one word is five characters, as in standard typing tests.
    pub fn wpm(&self, gap_secs: u32) -> f64 {
        let (mut n, mut ms) = (0u64, 0u64);
        for i in 0..7 {
            if GAP_EDGES_MS[i] <= gap_secs * 1000 {
                n += self.n[i];
                ms += self.g[i];
            }
        }
        if n < 5 || ms < 1000 {
            return 0.0;
        }
        (n as f64 / 5.0) / (ms as f64 / 60_000.0)
    }
}

fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

#[derive(Serialize, Default)]
pub struct AppRow {
    pub app: String,
    pub group: String,
    pub words: u64,
    pub pct: f64,
    pub wpm: f64,
}

#[derive(Serialize, Default)]
pub struct GroupRow {
    pub group: String,
    pub words: u64,
    pub pct: f64,
}

#[derive(Serialize, Default, Clone)]
pub struct Slot {
    pub words: u64,
    pub wpm: f64,
}

#[derive(Serialize, Default)]
pub struct Week {
    pub start: String,
    pub words: u64,
    pub wpm: f64,
}

#[derive(Serialize, Default)]
pub struct Pair {
    pub pair: String,
    pub ms: u32,
    pub n: u32,
}

#[derive(Serialize, Default)]
pub struct WordRow {
    pub word: String,
    pub n: u32,
    /// Share of times this word needed a correction, 0 to 100.
    pub rate: f64,
}

/// The last full week (Monday to Sunday), the week before it, and this week so far.
#[derive(Serialize, Default, Debug, PartialEq)]
pub struct WeekSummary {
    pub start: String,
    pub end: String,
    pub words: u64,
    pub wpm: f64,
    pub accuracy: f64,
    /// Days with typing, out of seven.
    pub active_days: u32,
    pub active_min: u32,
    pub top_group: String,
    pub top_pct: f64,
    pub best_day: String,
    pub best_day_words: u64,
    pub prev_words: u64,
    pub prev_wpm: f64,
    pub this_words: u64,
    pub this_wpm: f64,
}

pub fn week_summary(minutes: &[Minute], cfg: &Config, today: NaiveDate) -> WeekSummary {
    let gap = cfg.gap_secs;
    let this_monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let start = this_monday - Duration::weeks(1);
    let prev_start = this_monday - Duration::weeks(2);
    let (mut last, mut prev, mut this) = (Acc::default(), Acc::default(), Acc::default());
    let mut by_day: BTreeMap<NaiveDate, Acc> = BTreeMap::new();
    let mut groups: BTreeMap<String, u64> = BTreeMap::new();
    let mut active: BTreeSet<i64> = BTreeSet::new();
    for m in minutes {
        let d = crate::store::local_date(m.t);
        if d >= this_monday && d <= today {
            this.add(m);
        } else if d >= start && d < this_monday {
            last.add(m);
            by_day.entry(d).or_default().add(m);
            *groups.entry(cfg.group_of(&m.a)).or_default() += m.c as u64;
            if m.c > 0 {
                active.insert(m.t);
            }
        } else if d >= prev_start && d < start {
            prev.add(m);
        }
    }
    let mut w = WeekSummary {
        start: start.to_string(),
        end: (this_monday - Duration::days(1)).to_string(),
        words: last.words(),
        wpm: r1(last.wpm(gap)),
        accuracy: if last.c > 0 {
            r1((100.0 - 100.0 * last.b as f64 / last.c as f64).max(0.0))
        } else {
            0.0
        },
        active_days: by_day.values().filter(|a| a.c >= ACTIVE_DAY_CHARS).count() as u32,
        active_min: active.len() as u32,
        prev_words: prev.words(),
        prev_wpm: r1(prev.wpm(gap)),
        this_words: this.words(),
        this_wpm: r1(this.wpm(gap)),
        ..Default::default()
    };
    if let Some((d, a)) = by_day.iter().max_by_key(|(d, a)| (a.words(), std::cmp::Reverse(**d))) {
        w.best_day = d.to_string();
        w.best_day_words = a.words();
    }
    if let Some((g, c)) = groups
        .iter()
        .max_by_key(|(g, c)| (**c, std::cmp::Reverse((*g).clone())))
    {
        if last.c > 0 {
            w.top_group = g.clone();
            w.top_pct = r1(100.0 * *c as f64 / last.c as f64);
        }
    }
    w
}

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// A few plain sentences about what stands out in the chosen period.
fn insights(s: &Stats, by_app: &BTreeMap<&str, Acc>) -> Vec<String> {
    let mut out = Vec::new();
    let name = |a: &str| a.strip_suffix(".exe").unwrap_or(a).to_string();

    // Fastest and slowest app.
    let mut apps: Vec<&AppRow> = s.apps.iter().filter(|a| a.words >= 100 && a.wpm > 0.0).collect();
    apps.sort_by(|a, b| b.wpm.total_cmp(&a.wpm));
    if let (Some(fast), Some(slow)) = (apps.first(), apps.last()) {
        if fast.wpm - slow.wpm >= 5.0 {
            out.push(format!(
                "You type fastest in {} ({} wpm) and slowest in {} ({} wpm).",
                name(&fast.app),
                fast.wpm.round(),
                name(&slow.app),
                slow.wpm.round()
            ));
        }
    }

    // Fastest and slowest hour.
    let mut hrs: Vec<(usize, &Slot)> = s
        .hours
        .iter()
        .enumerate()
        .filter(|(_, h)| h.words >= 100 && h.wpm > 0.0)
        .collect();
    hrs.sort_by(|a, b| b.1.wpm.total_cmp(&a.1.wpm));
    if hrs.len() >= 3 {
        let (fast, slow) = (hrs[0], hrs[hrs.len() - 1]);
        if fast.1.wpm - slow.1.wpm >= 5.0 {
            out.push(format!(
                "Your fastest hour is around {:02}:00 ({} wpm). Around {:02}:00 you slow to {} wpm.",
                fast.0,
                fast.1.wpm.round(),
                slow.0,
                slow.1.wpm.round()
            ));
        }
    }

    // Part of the day with the most words.
    let parts = [
        ("in the morning", 5..12),
        ("in the afternoon", 12..17),
        ("in the evening", 17..22),
    ];
    let total: u64 = s.hours.iter().map(|h| h.words).sum();
    if total >= 200 {
        let mut shares: Vec<(&str, u64)> = parts
            .iter()
            .map(|(n, r)| (*n, s.hours[r.clone()].iter().map(|h| h.words).sum()))
            .collect();
        let day: u64 = shares.iter().map(|p| p.1).sum();
        shares.push(("at night", total - day));
        let top = shares.iter().max_by_key(|p| p.1).unwrap();
        out.push(format!(
            "{}% of your words are typed {}.",
            (100.0 * top.1 as f64 / total as f64).round(),
            top.0
        ));
    }

    // Busiest weekday, once the period covers each weekday more than once.
    if s.range == "30d" || s.range == "all" {
        let total: u64 = s.weekdays.iter().map(|d| d.words).sum();
        let used = s.weekdays.iter().filter(|d| d.words > 0).count();
        if let Some((i, d)) = s.weekdays.iter().enumerate().max_by_key(|(_, d)| d.words) {
            if used >= 3 && total >= 500 {
                out.push(format!(
                    "{} is your busiest day, with {}% of your words.",
                    WEEKDAYS[i],
                    (100.0 * d.words as f64 / total as f64).round()
                ));
            }
        }
    }

    // The app with clearly more corrections than usual.
    if s.chars >= 1000 && s.bksp > 0 {
        let overall = s.bksp as f64 / s.chars as f64;
        let worst = by_app
            .iter()
            .filter(|(_, a)| a.c >= 500 && a.b > 0)
            .max_by(|a, b| (a.1.b as f64 / a.1.c as f64).total_cmp(&(b.1.b as f64 / b.1.c as f64)));
        if let Some((app, a)) = worst {
            let rate = a.b as f64 / a.c as f64;
            if rate >= 1.3 * overall && by_app.len() > 1 {
                out.push(format!(
                    "You correct most in {}: about 1 key in {} is a backspace.",
                    name(app),
                    (1.0 / rate).round().max(2.0)
                ));
            }
        }
    }

    // Speed over the last four weeks against the four before.
    let mean = |w: &[Week]| {
        let v: Vec<f64> = w.iter().map(|w| w.wpm).filter(|x| *x > 0.0).collect();
        if v.len() >= 2 {
            Some(v.iter().sum::<f64>() / v.len() as f64)
        } else {
            None
        }
    };
    if s.weeks.len() >= 8 {
        let n = s.weeks.len();
        if let (Some(now), Some(before)) = (mean(&s.weeks[n - 4..]), mean(&s.weeks[n - 8..n - 4])) {
            let diff = (now - before).round();
            if diff.abs() >= 2.0 {
                out.push(format!(
                    "Over the last four weeks your speed is {} {} wpm on the four weeks before.",
                    if diff > 0.0 { "up" } else { "down" },
                    diff.abs()
                ));
            }
        }
    }
    out.truncate(5);
    out
}

#[derive(Serialize, Default)]
pub struct SlipRow {
    pub wrong: String,
    pub right: String,
    pub n: u32,
}

#[derive(Serialize, Default)]
pub struct Stats {
    pub range: String,
    pub gap_secs: u32,
    pub has_data: bool,
    pub wpm: f64,
    pub wpm_today: f64,
    /// Today is faster than this share of your earlier days (0 to 100).
    pub pct_days: Option<u32>,
    pub best_wpm: f64,
    /// Slowest day on record (days with enough typing only).
    pub slow_wpm: f64,
    pub best_wpm_date: String,
    pub avg_wpm: f64,
    pub words: u64,
    pub words_prev: Option<u64>,
    pub keys: u64,
    pub chars: u64,
    pub bksp: u64,
    /// 100 minus backspaces per 100 characters.
    pub accuracy: f64,
    pub today_words: u64,
    pub goal: u32,
    pub apps: Vec<AppRow>,
    pub groups: Vec<GroupRow>,
    pub heat: Vec<(String, u64)>,
    pub streak: u32,
    pub longest_streak: u32,
    pub hours: Vec<Slot>,
    pub weekdays: Vec<Slot>,
    pub weeks: Vec<Week>,
    pub best_day_words: u64,
    pub best_day_date: String,
    pub sessions: u32,
    pub longest_session_min: u32,
    pub avg_session_min: f64,
    pub active_min: u32,
    pub keymap: BTreeMap<u16, u32>,
    pub shortcuts: Vec<(String, u32)>,
    pub slow_pairs: Vec<Pair>,
    pub fast_pairs: Vec<Pair>,
    pub typos: Vec<WordRow>,
    pub top_words: Vec<WordRow>,
    /// Misspellings the user has corrected to the same word more than once.
    pub slips: Vec<SlipRow>,
    pub week: WeekSummary,
    /// Plain sentences about what stands out in this period.
    pub insights: Vec<String>,
}

/// A day counts for the streak from this many typed characters.
pub const ACTIVE_DAY_CHARS: u64 = 100;

pub fn compute(
    minutes: &[Minute],
    days: &BTreeMap<NaiveDate, DayAgg>,
    cfg: &Config,
    now: DateTime<Local>,
    range: &str,
) -> Stats {
    let gap = cfg.gap_secs;
    let today = now.date_naive();
    let span: Option<i64> = match range {
        "today" => Some(1),
        "7d" => Some(7),
        "30d" => Some(30),
        _ => None,
    };
    let from = span.map(|n| today - Duration::days(n - 1));
    let prev_from = span.map(|n| today - Duration::days(2 * n - 1));
    let in_range = |d: NaiveDate| from.is_none_or(|f| d >= f) && d <= today;

    let mut by_day: BTreeMap<NaiveDate, Acc> = BTreeMap::new();
    let mut by_week: BTreeMap<NaiveDate, Acc> = BTreeMap::new();
    let mut by_app: BTreeMap<&str, Acc> = BTreeMap::new();
    let mut hours = [Acc::default(); 24];
    let mut weekdays = [Acc::default(); 7];
    let mut total = Acc::default();
    let mut all = Acc::default();
    let mut prev = Acc::default();
    let mut active: BTreeSet<i64> = BTreeSet::new();

    for m in minutes {
        let dt = local_dt(m.t);
        let d = dt.date_naive();
        by_day.entry(d).or_default().add(m);
        let monday = d - Duration::days(d.weekday().num_days_from_monday() as i64);
        by_week.entry(monday).or_default().add(m);
        all.add(m);
        if in_range(d) {
            total.add(m);
            by_app.entry(m.a.as_str()).or_default().add(m);
            hours[dt.hour() as usize].add(m);
            weekdays[d.weekday().num_days_from_monday() as usize].add(m);
            if m.c > 0 {
                active.insert(m.t);
            }
        } else if let (Some(pf), Some(f)) = (prev_from, from) {
            if d >= pf && d < f {
                prev.add(m);
            }
        }
    }

    let mut s = Stats {
        range: range.to_string(),
        gap_secs: gap,
        has_data: all.c > 0,
        wpm: r1(total.wpm(gap)),
        avg_wpm: r1(all.wpm(gap)),
        words: total.words(),
        words_prev: span.map(|_| prev.words()),
        keys: total.k,
        chars: total.c,
        bksp: total.b,
        accuracy: if total.c > 0 {
            r1((100.0 - 100.0 * total.b as f64 / total.c as f64).max(0.0))
        } else {
            0.0
        },
        goal: cfg.goal_words,
        ..Default::default()
    };

    // Today against your own earlier days.
    let today_acc = by_day.get(&today).copied().unwrap_or_default();
    s.today_words = today_acc.words();
    s.wpm_today = r1(today_acc.wpm(gap));
    let past: Vec<f64> = by_day
        .iter()
        .filter(|(d, a)| **d != today && a.c >= 200)
        .map(|(_, a)| a.wpm(gap))
        .filter(|w| *w > 0.0)
        .collect();
    if today_acc.c >= 200 && s.wpm_today > 0.0 && past.len() >= 3 {
        let slower = past.iter().filter(|w| **w < today_acc.wpm(gap)).count();
        s.pct_days = Some((100.0 * slower as f64 / past.len() as f64).round() as u32);
    }
    for (d, a) in &by_day {
        let w = a.wpm(gap);
        if a.c >= 500 && w > 0.0 && (s.slow_wpm == 0.0 || w < s.slow_wpm) {
            s.slow_wpm = r1(w);
        }
        if a.c >= 500 && w > s.best_wpm {
            s.best_wpm = r1(w);
            s.best_wpm_date = d.to_string();
        }
        if a.words() > s.best_day_words {
            s.best_day_words = a.words();
            s.best_day_date = d.to_string();
        }
    }

    // Where you type.
    let denom = total.c.max(1) as f64;
    let mut groups: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for (app, a) in &by_app {
        if a.c == 0 {
            continue;
        }
        let group = cfg.group_of(app);
        let g = groups.entry(group.clone()).or_default();
        g.0 += a.c;
        g.1 += a.words();
        s.apps.push(AppRow {
            app: app.to_string(),
            group,
            words: a.words(),
            pct: r1(100.0 * a.c as f64 / denom),
            wpm: r1(a.wpm(gap)),
        });
    }
    s.apps.sort_by(|a, b| b.pct.total_cmp(&a.pct).then(a.app.cmp(&b.app)));
    s.groups = groups
        .into_iter()
        .map(|(group, (c, words))| GroupRow {
            group,
            words,
            pct: r1(100.0 * c as f64 / denom),
        })
        .collect();
    s.groups.sort_by(|a, b| b.pct.total_cmp(&a.pct));

    // Streak grid: the last 53 weeks, oldest first.
    let is_active = |d: NaiveDate| by_day.get(&d).is_some_and(|a| a.c >= ACTIVE_DAY_CHARS);
    for i in (0..371).rev() {
        let d = today - Duration::days(i);
        s.heat.push((d.to_string(), by_day.get(&d).map_or(0, |a| a.words())));
    }
    let mut d = if is_active(today) {
        today
    } else {
        today - Duration::days(1)
    };
    while is_active(d) {
        s.streak += 1;
        d -= Duration::days(1);
    }
    let (mut run, mut last): (u32, Option<NaiveDate>) = (0, None);
    for (d, a) in &by_day {
        if a.c < ACTIVE_DAY_CHARS {
            continue;
        }
        run = if last == Some(*d - Duration::days(1)) {
            run + 1
        } else {
            1
        };
        last = Some(*d);
        s.longest_streak = s.longest_streak.max(run);
    }

    // Time patterns.
    let slot = |a: &Acc| Slot {
        words: a.words(),
        wpm: r1(a.wpm(gap)),
    };
    s.hours = hours.iter().map(slot).collect();
    s.weekdays = weekdays.iter().map(slot).collect();
    let this_monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    for i in (0..12).rev() {
        let start = this_monday - Duration::weeks(i);
        let a = by_week.get(&start).copied().unwrap_or_default();
        s.weeks.push(Week {
            start: start.to_string(),
            words: a.words(),
            wpm: r1(a.wpm(gap)),
        });
    }

    // Sessions: stretches of typing with no break longer than five minutes.
    s.active_min = active.len() as u32;
    let (mut start, mut prev_t, mut total_len) = (None::<i64>, 0i64, 0u32);
    let mut close = |start: i64, end: i64, s: &mut Stats| {
        let len = (end - start + 1) as u32;
        s.sessions += 1;
        s.longest_session_min = s.longest_session_min.max(len);
        total_len += len;
    };
    for t in &active {
        match start {
            Some(st) if *t - prev_t > 5 => {
                close(st, prev_t, &mut s);
                start = Some(*t);
            }
            None => start = Some(*t),
            _ => {}
        }
        prev_t = *t;
    }
    if let Some(st) = start {
        close(st, prev_t, &mut s);
    }
    if s.sessions > 0 {
        s.avg_session_min = r1(total_len as f64 / s.sessions as f64);
    }

    // Keys, shortcuts, letter pairs, words.
    let mut agg = DayAgg::default();
    for (d, a) in days {
        if in_range(*d) {
            agg.merge(a);
        }
    }
    s.keymap = agg.keys;
    s.shortcuts = agg.shortcuts.into_iter().collect();
    s.shortcuts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    s.shortcuts.truncate(12);

    let mut pairs: Vec<Pair> = agg
        .pairs
        .iter()
        .filter(|(_, v)| v[0] >= 15)
        .map(|(p, v)| Pair {
            pair: p.clone(),
            ms: v[1] / v[0],
            n: v[0],
        })
        .collect();
    pairs.sort_by(|a, b| a.ms.cmp(&b.ms).then(a.pair.cmp(&b.pair)));
    s.fast_pairs = pairs
        .iter()
        .take(8)
        .map(|p| Pair {
            pair: p.pair.clone(),
            ..*p
        })
        .collect();
    pairs.reverse();
    pairs.truncate(8);
    s.slow_pairs = pairs;

    let rate = |w: &str, n: u32| {
        let typed = agg.words.get(w).copied().unwrap_or(n).max(1);
        r1(100.0 * n as f64 / typed as f64)
    };
    s.typos = agg
        .typos
        .iter()
        .map(|(w, n)| WordRow {
            word: w.clone(),
            n: *n,
            rate: rate(w, *n),
        })
        .collect();
    s.typos.sort_by(|a, b| b.n.cmp(&a.n).then(a.word.cmp(&b.word)));
    s.typos.truncate(10);
    s.top_words = agg
        .words
        .iter()
        .map(|(w, n)| WordRow {
            word: w.clone(),
            n: *n,
            rate: rate(w, agg.typos.get(w).copied().unwrap_or(0)),
        })
        .collect();
    s.top_words.sort_by(|a, b| b.n.cmp(&a.n).then(a.word.cmp(&b.word)));
    s.top_words.truncate(12);
    s.week = week_summary(minutes, cfg, today);
    s.insights = insights(&s, &by_app);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn minute(dt: DateTime<Local>, app: &str, chars: u32, ms_per_char: u32) -> Minute {
        let mut m = Minute {
            t: dt.timestamp() / 60,
            a: app.into(),
            k: chars,
            c: chars,
            ..Default::default()
        };
        m.n[0] = chars;
        m.g[0] = chars * ms_per_char;
        m
    }

    #[test]
    fn wpm_uses_only_pauses_inside_the_gap_setting() {
        let mut a = Acc::default();
        a.n[0] = 300; // 300 characters at 200 ms each: one minute
        a.g[0] = 60_000;
        a.n[4] = 10; // ten pauses of 8 seconds
        a.g[4] = 80_000;
        assert_eq!(a.wpm(5).round(), 60.0);
        assert!(a.wpm(10) < 30.0);
        assert_eq!(Acc::default().wpm(5), 0.0);
    }

    #[test]
    fn streak_shares_and_percentile() {
        let now = Local.with_ymd_and_hms(2026, 3, 10, 18, 0, 0).unwrap();
        let mut mins = Vec::new();
        // Five days in a row; today is the fastest.
        for back in 0..5 {
            let day = now - Duration::days(back);
            let speed = if back == 0 { 150 } else { 250 };
            mins.push(minute(day, "code.exe", 300, speed));
            mins.push(minute(day - Duration::minutes(30), "chrome.exe", 100, speed));
        }
        let s = compute(&mins, &BTreeMap::new(), &Config::default(), now, "7d");
        assert_eq!(s.streak, 5);
        assert_eq!(s.longest_streak, 5);
        assert_eq!(s.words, 400);
        assert_eq!(s.pct_days, Some(100));
        assert_eq!(s.apps[0].app, "code.exe");
        assert_eq!(s.apps[0].pct, 75.0);
        assert_eq!(s.groups[0].group, "Coding");
        assert_eq!(s.sessions, 10);
        assert_eq!(s.heat.len(), 371);
        assert_eq!(s.heat.last().unwrap().1, 80);
        let t = compute(&mins, &BTreeMap::new(), &Config::default(), now, "today");
        assert_eq!(t.words, 80);
        assert_eq!(t.words_prev, Some(80));
        assert_eq!(t.wpm_today.round(), 80.0);
    }

    #[test]
    fn real_word_counts_replace_the_five_character_guess() {
        let now = Local.with_ymd_and_hms(2026, 3, 10, 18, 0, 0).unwrap();
        let mut counted = minute(now, "code.exe", 300, 200);
        counted.w = Some(48); // 300 characters that were really 48 words
        let old = minute(now - Duration::days(1), "code.exe", 300, 200);
        let s = compute(&[counted, old], &BTreeMap::new(), &Config::default(), now, "7d");
        assert_eq!((s.today_words, s.words), (48, 48 + 60));
        assert_eq!(s.wpm_today.round(), 60.0, "speed keeps the five-character standard");
        assert_eq!(s.groups[0].words, 108);
    }

    #[test]
    fn week_summary_and_sentences() {
        // Wednesday 11 March 2026: last week is 2 to 8 March.
        let now = Local.with_ymd_and_hms(2026, 3, 11, 18, 0, 0).unwrap();
        let at = |day: u32, hour: u32| Local.with_ymd_and_hms(2026, 3, day, hour, 0, 0).unwrap();
        let mut mins = Vec::new();
        for day in 2..=6 {
            // 600 characters at 60 wpm in the editor, 600 at 40 wpm in chat.
            mins.push(minute(at(day, 10), "code.exe", 600, 200));
            let mut chat = minute(at(day, 20), "whatsapp.exe", 600, 300);
            chat.b = 120;
            mins.push(chat);
        }
        mins.push(minute(at(4, 14), "code.exe", 500, 200)); // Wednesday is the big day
        mins.push(minute(at(10, 10), "code.exe", 250, 200)); // this week
        mins.push(minute(at(1, 10), "code.exe", 1000, 200)); // the week before (Sunday)
        let s = compute(&mins, &BTreeMap::new(), &Config::default(), now, "30d");
        let w = &s.week;
        assert_eq!((w.start.as_str(), w.end.as_str()), ("2026-03-02", "2026-03-08"));
        assert_eq!((w.words, w.active_days, w.active_min), (1300, 5, 11));
        assert_eq!((w.best_day.as_str(), w.best_day_words), ("2026-03-04", 340));
        assert_eq!((w.top_group.as_str(), w.prev_words, w.this_words), ("Coding", 200, 50));
        assert_eq!(
            s.insights[0],
            "You type fastest in code (60 wpm) and slowest in whatsapp (40 wpm)."
        );
        assert!(
            s.insights
                .contains(&"You correct most in whatsapp: about 1 key in 5 is a backspace.".to_string()),
            "{:?}",
            s.insights
        );
        assert!(
            s.insights
                .iter()
                .any(|x| x.ends_with("of your words are typed in the morning.")),
            "{:?}",
            s.insights
        );
    }
}
