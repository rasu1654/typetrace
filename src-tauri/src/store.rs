//! Plain files in the data folder, readable in any text editor:
//!   config.json
//!   minutes/YYYY-MM.jsonl   one `Minute` per line, append-only
//!   days/YYYY-MM-DD.json    one `DayAgg` per day
//!   wordlists/*.txt         optional extra dictionaries added by the user

use crate::model::{Config, DayAgg, Minute};
use chrono::{DateTime, Local, NaiveDate, TimeZone, Utc};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct Store {
    pub dir: PathBuf,
}

const OWN_WORDS: &str = "my-words.txt";

pub fn local_date(t_min: i64) -> NaiveDate {
    local_dt(t_min).date_naive()
}

pub fn local_dt(t_min: i64) -> DateTime<Local> {
    Local.timestamp_opt(t_min * 60, 0).earliest().unwrap_or_else(Local::now)
}

fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

impl Store {
    /// `TYPETRACE_DIR` overrides the default `%APPDATA%\typetrace`.
    pub fn default_dir() -> PathBuf {
        if let Ok(d) = std::env::var("TYPETRACE_DIR") {
            return PathBuf::from(d);
        }
        let base = std::env::var("APPDATA")
            .or_else(|_| std::env::var("XDG_DATA_HOME"))
            .or_else(|_| std::env::var("HOME"))
            .unwrap_or_else(|_| ".".into());
        PathBuf::from(base).join("typetrace")
    }

    pub fn open(dir: PathBuf) -> Store {
        let _ = fs::create_dir_all(dir.join("minutes"));
        let _ = fs::create_dir_all(dir.join("days"));
        let _ = fs::create_dir_all(dir.join("wordlists"));
        Store { dir }
    }

    pub fn load_config(&self) -> Config {
        let mut cfg: Config = fs::read(self.dir.join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        cfg.sanitize();
        cfg
    }

    pub fn save_config(&self, cfg: &Config) {
        if let Ok(b) = serde_json::to_vec_pretty(cfg) {
            let _ = write_atomic(&self.dir.join("config.json"), &b);
        }
    }

    pub fn append_minutes(&self, minutes: &[Minute]) {
        let mut by_file: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for m in minutes {
            let month = Utc
                .timestamp_opt(m.t * 60, 0)
                .earliest()
                .map(|d| d.format("%Y-%m").to_string())
                .unwrap_or_else(|| "unknown".into());
            if let Ok(mut line) = serde_json::to_vec(m) {
                line.push(b'\n');
                by_file.entry(month).or_default().extend(line);
            }
        }
        for (month, data) in by_file {
            let path = self.dir.join("minutes").join(format!("{month}.jsonl"));
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = f.write_all(&data);
            }
        }
    }

    fn minute_files(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(self.dir.join("minutes"))
            .map(|rd| {
                rd.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    pub fn load_minutes(&self) -> Vec<Minute> {
        let mut out = Vec::new();
        for p in self.minute_files() {
            if let Ok(text) = fs::read_to_string(&p) {
                out.extend(text.lines().filter_map(|l| serde_json::from_str::<Minute>(l).ok()));
            }
        }
        out
    }

    fn day_path(&self, d: NaiveDate) -> PathBuf {
        self.dir.join("days").join(format!("{}.json", d.format("%Y-%m-%d")))
    }

    pub fn load_day(&self, d: NaiveDate) -> DayAgg {
        fs::read(self.day_path(d))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_day(&self, d: NaiveDate, agg: &DayAgg) {
        if let Ok(b) = serde_json::to_vec(agg) {
            let _ = write_atomic(&self.day_path(d), &b);
        }
    }

    pub fn load_days(&self) -> BTreeMap<NaiveDate, DayAgg> {
        let mut out = BTreeMap::new();
        if let Ok(rd) = fs::read_dir(self.dir.join("days")) {
            for p in rd.filter_map(|e| e.ok().map(|e| e.path())) {
                let date = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                if let (Some(d), true) = (date, p.extension().is_some_and(|x| x == "json")) {
                    out.insert(d, self.load_day(d));
                }
            }
        }
        out
    }

    /// Extra dictionary words from `wordlists/*.txt` (one or more words per line).
    pub fn load_wordlists(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(self.dir.join("wordlists")) {
            for p in rd.filter_map(|e| e.ok().map(|e| e.path())) {
                if p.extension().is_some_and(|x| x == "txt") {
                    if let Ok(text) = fs::read_to_string(&p) {
                        out.extend(text.split_whitespace().map(|w| w.to_lowercase()));
                    }
                }
            }
        }
        out
    }

    /// Learned slips: misspelling to (right word, times corrected).
    pub fn load_slips(&self) -> BTreeMap<String, (String, u32)> {
        fs::read(self.dir.join("slips.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_slips(&self, slips: &BTreeMap<String, (String, u32)>) {
        if let Ok(b) = serde_json::to_vec_pretty(slips) {
            let _ = write_atomic(&self.dir.join("slips.json"), &b);
        }
    }

    /// The words the user added in Settings, kept in `wordlists/my-words.txt`.
    pub fn load_own_words(&self) -> Vec<String> {
        let text = fs::read_to_string(self.dir.join("wordlists").join(OWN_WORDS)).unwrap_or_default();
        text.split_whitespace().map(str::to_string).collect()
    }

    /// Saves the user's own words and returns them cleaned: lower case,
    /// letters a to z only, 2 to 20 letters, sorted, no repeats.
    pub fn save_own_words(&self, words: &[String]) -> Vec<String> {
        let mut clean: Vec<String> = words
            .iter()
            .map(|w| w.trim().to_lowercase())
            .filter(|w| (2..=20).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()))
            .collect();
        clean.sort();
        clean.dedup();
        clean.truncate(5000);
        let _ = fs::create_dir_all(self.dir.join("wordlists"));
        let _ = fs::write(self.dir.join("wordlists").join(OWN_WORDS), clean.join("\n"));
        clean
    }

    /// Removes every record whose local date is within `from..=to`.
    pub fn delete_range(&self, from: NaiveDate, to: NaiveDate) {
        for p in self.minute_files() {
            let Ok(text) = fs::read_to_string(&p) else { continue };
            let kept: Vec<&str> = text
                .lines()
                .filter(|l| match serde_json::from_str::<Minute>(l) {
                    Ok(m) => {
                        let d = local_date(m.t);
                        d < from || d > to
                    }
                    Err(_) => false,
                })
                .collect();
            if kept.is_empty() {
                let _ = fs::remove_file(&p);
            } else {
                let mut data = kept.join("\n");
                data.push('\n');
                let _ = write_atomic(&p, data.as_bytes());
            }
        }
        for d in self.load_days().keys() {
            if *d >= from && *d <= to {
                let _ = fs::remove_file(self.day_path(*d));
            }
        }
    }

    pub fn delete_all(&self) {
        for p in self.minute_files() {
            let _ = fs::remove_file(p);
        }
        for d in self.load_days().keys() {
            let _ = fs::remove_file(self.day_path(*d));
        }
        let _ = fs::remove_file(self.dir.join("slips.json"));
    }

    /// Writes everything to one file in `out_dir` and returns its path.
    pub fn export(&self, format: &str, out_dir: &Path) -> Result<PathBuf, String> {
        let stamp = Local::now().format("%Y%m%d-%H%M%S");
        let minutes = self.load_minutes();
        let (name, data) = if format == "csv" {
            let mut s = String::from("local_time,app,keys,chars,backspaces,words");
            for e in crate::model::GAP_EDGES_MS {
                s.push_str(&format!(",pause_ms_under_{e},pauses_under_{e}"));
            }
            s.push('\n');
            for m in &minutes {
                s.push_str(&format!(
                    "{},\"{}\",{},{},{},{}",
                    local_dt(m.t).format("%Y-%m-%d %H:%M"),
                    m.a.replace('"', "\"\""),
                    m.k,
                    m.c,
                    m.b,
                    m.w.map(|w| w.to_string()).unwrap_or_default()
                ));
                for i in 0..7 {
                    s.push_str(&format!(",{},{}", m.g[i], m.n[i]));
                }
                s.push('\n');
            }
            (format!("typetrace-export-{stamp}.csv"), s.into_bytes())
        } else {
            let days: BTreeMap<String, DayAgg> = self
                .load_days()
                .into_iter()
                .map(|(d, a)| (d.format("%Y-%m-%d").to_string(), a))
                .collect();
            let v = serde_json::json!({ "minutes": minutes, "days": days });
            (
                format!("typetrace-export-{stamp}.json"),
                serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?,
            )
        };
        let path = out_dir.join(name);
        fs::write(&path, data).map_err(|e| e.to_string())?;
        Ok(path)
    }
}
