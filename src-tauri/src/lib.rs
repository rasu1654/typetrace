pub mod dict;
pub mod drill;
pub mod geom;
pub mod model;
pub mod platform;
pub mod stats;
pub mod store;
pub mod tracker;

use chrono::{Local, NaiveDate};
use model::Config;
use platform::{PillAction, PillState};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use store::Store;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tracker::{Break, Live, Milestone, Tracker};

struct AppState {
    tracker: Arc<Mutex<Tracker>>,
    store: Arc<Store>,
    pause_item: Mutex<Option<MenuItem<tauri::Wry>>>,
}

/// Opens the dashboard. Its web page is loaded only now and is fully unloaded
/// when the window is closed, so it costs no memory in the background.
/// Runs on its own thread because creating a window from a menu or tray
/// handler would block the app.
fn open_dashboard(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        // Open on the screen being used, sized to fit it.
        let screen = app
            .cursor_position()
            .ok()
            .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
            .or_else(|| app.primary_monitor().ok().flatten());
        let (mut size, mut min) = ((1180.0, 820.0), (720.0, 520.0));
        if let Some(m) = &screen {
            let (wa, scale) = (m.work_area(), m.scale_factor());
            (size, min) = geom::fit_window(size, min, (wa.size.width as f64 / scale, wa.size.height as f64 / scale));
        }
        let built = WebviewWindowBuilder::new(&app, "main", WebviewUrl::App("index.html".into()))
            .title("typetrace")
            .inner_size(size.0, size.1)
            .min_inner_size(min.0, min.1)
            .visible(false)
            .build();
        if let Ok(w) = built {
            if let (Some(m), Ok(o)) = (&screen, w.outer_size()) {
                let wa = m.work_area();
                let x = wa.position.x + (wa.size.width as i32 - o.width as i32).max(0) / 2;
                let y = wa.position.y + (wa.size.height as i32 - o.height as i32).max(0) / 2;
                let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
            }
            let _ = w.show();
            let _ = w.set_focus();
        }
    });
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).show();
}

/// 12345 becomes "12,345".
fn commas(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn break_text(b: Break) -> (String, String) {
    match b {
        Break::Timed(min) => (
            "Time for a short break".into(),
            format!("You have been typing steadily for {min} minutes. Rest your hands for a minute."),
        ),
        Break::Tired { from, to, sloppy } => (
            "You may be getting tired".into(),
            match (to < from, sloppy) {
                (true, true) => format!(
                    "Your speed has slipped from {from} to {to} wpm and you are correcting more. A short break helps."
                ),
                (true, false) => {
                    format!("Your speed has slipped from {from} to {to} wpm in this stretch. A short break helps.")
                }
                _ => "You are correcting more than when this stretch began. A short break helps.".into(),
            },
        ),
    }
}

fn milestone_text(m: Milestone) -> (String, String) {
    match m {
        Milestone::Goal(words) => (
            "Daily goal reached".into(),
            format!("{} words typed today.", commas(words as u64)),
        ),
        Milestone::Record(old) => (
            "New personal best".into(),
            format!("Today is your biggest typing day so far, past {} words.", commas(old)),
        ),
        Milestone::Streak(days) => (
            format!("{days}-day streak"),
            format!("You have typed {days} days in a row."),
        ),
        Milestone::Lifetime(words) => (
            format!("{} words", commas(words)),
            format!("typetrace has now counted {} words from you.", commas(words)),
        ),
    }
}

/// On the first typing of a new week, a short notice about the week that ended.
fn week_notice(app: &AppHandle, tracker: &Arc<Mutex<Tracker>>, now: chrono::DateTime<Local>) {
    use chrono::Datelike;
    let today = now.date_naive();
    let monday = (today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64)).to_string();
    let state = app.state::<AppState>();
    let (cfg, first) = {
        let mut t = tracker.lock().unwrap();
        if t.cfg.summary_week == monday {
            return;
        }
        let first = t.cfg.summary_week.is_empty();
        t.cfg.summary_week = monday;
        state.store.save_config(&t.cfg);
        (t.cfg.clone(), first)
    };
    // Right after installing or updating there is no "last time" to compare with.
    if first || !cfg.celebrate {
        return;
    }
    let w = stats::week_summary(&state.store.load_minutes(), &cfg, today);
    if w.words < 500 {
        return;
    }
    let mut body = format!(
        "{} words at {} wpm on {} of 7 days.",
        commas(w.words),
        w.wpm.round(),
        w.active_days
    );
    if w.prev_words >= 500 {
        let change = (100.0 * (w.words as f64 - w.prev_words as f64) / w.prev_words as f64).round();
        body.push_str(&format!(
            " {} {}% on the week before.",
            if change >= 0.0 { "Up" } else { "Down" },
            change.abs()
        ));
    }
    notify(app, "Your week in typing", &body);
}

fn accent_rgb(hex: &str) -> (u8, u8, u8) {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x1f9e8f);
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Pushes the settings that affect the pill (colour, place, shown or hidden) to it.
fn sync_pill(cfg: &Config) {
    let cfg = cfg.clone();
    platform::pill_update(move |p| {
        p.accent = accent_rgb(&cfg.accent);
        p.edge = cfg.pill_edge;
        p.pos = cfg.pill_pos;
        p.visible = cfg.pill;
        p.screen = cfg.pill_screen.map(|s| (s[0], s[1]));
        p.live.paused = cfg.paused;
        p.live.goal = cfg.goal_words;
    });
}

/// Pauses or resumes. `minutes` above 0 makes the pause end by itself.
fn apply_paused(app: &AppHandle, paused: bool, minutes: i64) {
    let state = app.state::<AppState>();
    let cfg = {
        let mut t = state.tracker.lock().unwrap();
        t.cfg.paused = paused;
        t.cfg.pause_until = if paused && minutes > 0 {
            Local::now().timestamp() + minutes * 60
        } else {
            0
        };
        state.store.save_config(&t.cfg);
        t.cfg.clone()
    };
    sync_pill(&cfg);
    if let Some(item) = state.pause_item.lock().unwrap().as_ref() {
        let _ = item.set_text(if paused { "Resume tracking" } else { "Pause tracking" });
    }
    let _ = app.emit("config", ());
}

#[tauri::command]
fn get_stats(range: String, state: State<AppState>) -> stats::Stats {
    let (cfg, slips) = {
        let mut t = state.tracker.lock().unwrap();
        t.flush();
        (t.cfg.clone(), t.slips())
    };
    let mut s = stats::compute(
        &state.store.load_minutes(),
        &state.store.load_days(),
        &cfg,
        Local::now(),
        &range,
    );
    s.slips = slips
        .into_iter()
        .take(12)
        .map(|(wrong, right, n)| stats::SlipRow { wrong, right, n })
        .collect();
    s
}

#[tauri::command]
fn get_config(state: State<AppState>) -> Config {
    state.tracker.lock().unwrap().cfg.clone()
}

#[tauri::command]
fn set_config(mut cfg: Config, app: AppHandle, state: State<AppState>) -> Config {
    cfg.sanitize();
    let paused_changed = {
        let mut t = state.tracker.lock().unwrap();
        // The pill's place is set by dragging it, never by the settings page.
        cfg.pill_edge = t.cfg.pill_edge.clone();
        cfg.pill_pos = t.cfg.pill_pos;
        cfg.pill_screen = t.cfg.pill_screen;
        cfg.shortcut_made = t.cfg.shortcut_made;
        cfg.pause_until = t.cfg.pause_until;
        cfg.summary_week = t.cfg.summary_week.clone();
        let changed = t.cfg.paused != cfg.paused;
        t.cfg = cfg.clone();
        state.store.save_config(&cfg);
        changed
    };
    sync_pill(&cfg);
    if paused_changed {
        apply_paused(&app, cfg.paused, 0);
    } else {
        let _ = app.emit("config", ());
    }
    cfg
}

/// Pauses tracking for a number of minutes, after which it resumes by itself.
#[tauri::command]
fn pause_for(minutes: i64, app: AppHandle) {
    apply_paused(&app, true, minutes.clamp(1, 24 * 60));
}

#[tauri::command]
fn get_live(state: State<AppState>) -> Live {
    state.tracker.lock().unwrap().live(Local::now())
}

#[tauri::command]
fn export_data(format: String, state: State<AppState>) -> Result<String, String> {
    state.tracker.lock().unwrap().flush();
    let docs = std::env::var("USERPROFILE")
        .map(|p| std::path::PathBuf::from(p).join("Documents"))
        .ok()
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| state.store.dir.clone());
    state.store.export(&format, &docs).map(|p| p.display().to_string())
}

/// Deletes all data, or only the days from `from` to `to` (YYYY-MM-DD).
#[tauri::command]
fn delete_data(from: Option<String>, to: Option<String>, state: State<AppState>) -> Result<(), String> {
    let mut t = state.tracker.lock().unwrap();
    t.flush();
    match (from, to) {
        (Some(f), Some(to)) => {
            let parse = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| format!("Not a date: {s}"));
            let (f, to) = (parse(&f)?, parse(&to)?);
            if f > to {
                return Err("The first date is after the last date.".into());
            }
            state.store.delete_range(f, to);
        }
        _ => state.store.delete_all(),
    }
    t.reset(Local::now());
    Ok(())
}

/// A fresh practice drill built from the slowest letter pairs and the most
/// corrected words of the last 30 days.
#[tauri::command]
fn get_drill(state: State<AppState>) -> drill::Drill {
    let cfg = {
        let mut t = state.tracker.lock().unwrap();
        t.flush();
        t.cfg.clone()
    };
    let now = Local::now();
    let s = stats::compute(&state.store.load_minutes(), &state.store.load_days(), &cfg, now, "30d");
    let pairs: Vec<String> = s.slow_pairs.iter().map(|p| p.pair.clone()).collect();
    let typos: Vec<String> = s.typos.iter().map(|w| w.word.clone()).collect();
    let seed = now.timestamp_nanos_opt().unwrap_or(1) as u64;
    let t = state.tracker.lock().unwrap();
    let common: Vec<&str> = dict::Dict::common().collect();
    let all: Vec<&str> = t.dict().all().collect();
    drill::build(&common, &all, &pairs, &typos, seed)
}

#[tauri::command]
fn get_words(state: State<AppState>) -> Vec<String> {
    state.store.load_own_words()
}

/// Replaces the user's own word list; these words are tallied from now on.
#[tauri::command]
fn set_words(words: Vec<String>, state: State<AppState>) -> Vec<String> {
    let clean = state.store.save_own_words(&words);
    state.tracker.lock().unwrap().reload_dict();
    clean
}

#[tauri::command]
fn get_autostart() -> bool {
    platform::autostart_enabled()
}

#[tauri::command]
fn set_autostart(on: bool) -> Result<(), String> {
    platform::set_autostart(on)
}

#[tauri::command]
fn data_dir(state: State<AppState>) -> String {
    state.store.dir.display().to_string()
}

/// Receives key presses, updates the counts, and keeps the tray and pill fresh.
fn worker(app: AppHandle, tracker: Arc<Mutex<Tracker>>, rx: mpsc::Receiver<tracker::KeyEvent>) {
    let mut last_flush = Instant::now();
    let mut last_tick = Instant::now();
    let mut last_live = Live::default();
    let mut last_until = 0i64;
    let mut last_tip = String::new();
    let mut week_day: Option<NaiveDate> = None;
    let mut hint_until: Option<Instant> = None;
    // Typing inside typetrace's own window (drills, settings) is not counted.
    let own = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    loop {
        match rx.recv_timeout(Duration::from_millis(1000)) {
            Ok(ev) => {
                let mut app_name = platform::foreground_app();
                if app_name == own {
                    app_name.clear();
                }
                let (toggle, hint) = {
                    let mut t = tracker.lock().unwrap();
                    (t.on_key(ev, &app_name, Local::now()), t.take_hint())
                };
                if let Some(word) = hint {
                    // Show the likely right word on the pill for a few seconds.
                    hint_until = Some(Instant::now() + Duration::from_secs(4));
                    platform::pill_update(|p| p.hint = word);
                }
                if toggle {
                    let paused = !tracker.lock().unwrap().cfg.paused;
                    apply_paused(&app, paused, 0);
                    notify(
                        &app,
                        if paused {
                            "typetrace paused"
                        } else {
                            "typetrace resumed"
                        },
                        if paused {
                            "Nothing is counted until you resume (Ctrl+Alt+P)."
                        } else {
                            "Counting your typing again."
                        },
                    );
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if hint_until.is_some_and(|t| Instant::now() >= t) {
            hint_until = None;
            platform::pill_update(|p| p.hint.clear());
        }
        if last_tick.elapsed() < Duration::from_millis(900) {
            continue;
        }
        last_tick = Instant::now();
        let now = Local::now();
        // A timed pause that has run out ends here.
        let until = {
            let t = tracker.lock().unwrap();
            if t.cfg.paused {
                t.cfg.pause_until
            } else {
                0
            }
        };
        if until > 0 && now.timestamp() >= until {
            apply_paused(&app, false, 0);
        }
        let (live, due, reached) = {
            let mut t = tracker.lock().unwrap();
            if last_flush.elapsed() > Duration::from_secs(30) {
                t.flush();
                last_flush = Instant::now();
            }
            (t.live(now), t.break_due(now), t.milestones(now))
        };
        for m in reached {
            let (title, body) = milestone_text(m);
            notify(&app, &title, &body);
        }
        // Once a day, when the user is at the keyboard, see if a new week began.
        if live.today_words > 0 && week_day != Some(now.date_naive()) {
            week_day = Some(now.date_naive());
            week_notice(&app, &tracker, now);
        }
        let tip_until = if live.paused { until } else { 0 };
        if live != last_live || tip_until != last_until {
            last_live = live;
            last_until = tip_until;
            platform::pill_update(|p| p.live = live);
            let tip = if live.paused && until > 0 {
                format!(
                    "typetrace: paused until {}",
                    store::local_dt(until / 60).format("%H:%M")
                )
            } else if live.paused {
                "typetrace: paused".to_string()
            } else {
                format!("typetrace: {} words today", live.today_words)
            };
            if tip != last_tip {
                if let Some(tray) = app.tray_by_id("main") {
                    let _ = tray.set_tooltip(Some(&tip));
                }
                last_tip = tip;
            }
        }
        if let Some(b) = due {
            let (title, body) = break_text(b);
            notify(&app, &title, &body);
        }
    }
}

pub fn run() {
    if platform::already_running() {
        // Started again by hand (Start menu, shortcut): show the running one's
        // dashboard. A start at sign-in (--hidden) just does nothing.
        if !std::env::args().any(|a| a == "--hidden") {
            platform::wake_existing();
        }
        return;
    }
    let store = Arc::new(Store::open(Store::default_dir()));
    let tracker = Arc::new(Mutex::new(Tracker::new(store.clone(), Local::now())));
    let hidden = std::env::args().any(|a| a == "--hidden");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .manage(AppState {
            tracker: tracker.clone(),
            store,
            pause_item: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_stats,
            get_config,
            set_config,
            get_live,
            export_data,
            delete_data,
            get_autostart,
            set_autostart,
            data_dir,
            get_drill,
            pause_for,
            get_words,
            set_words
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let (cfg, live) = {
                let t = tracker.lock().unwrap();
                (t.cfg.clone(), t.live(Local::now()))
            };

            let open = MenuItem::with_id(app, "open", "Open dashboard", true, None::<&str>)?;
            let pause = MenuItem::with_id(
                app,
                "pause",
                if cfg.paused {
                    "Resume tracking"
                } else {
                    "Pause tracking"
                },
                true,
                None::<&str>,
            )?;
            let pause15 = MenuItem::with_id(app, "pause15", "Pause for 15 minutes", true, None::<&str>)?;
            let pause60 = MenuItem::with_id(app, "pause60", "Pause for 1 hour", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit typetrace", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &pause, &pause15, &pause60, &quit])?;
            *app.state::<AppState>().pause_item.lock().unwrap() = Some(pause);

            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("typetrace")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => open_dashboard(app),
                    "pause" => {
                        let paused = app.state::<AppState>().tracker.lock().unwrap().cfg.paused;
                        apply_paused(app, !paused, 0);
                    }
                    "pause15" => apply_paused(app, true, 15),
                    "pause60" => apply_paused(app, true, 60),
                    "quit" => {
                        app.state::<AppState>().tracker.lock().unwrap().flush();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        open_dashboard(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            // The edge pill is a plain Windows window, not a web page.
            let pill_app = handle.clone();
            platform::pill_start(
                PillState {
                    live,
                    accent: accent_rgb(&cfg.accent),
                    edge: cfg.pill_edge.clone(),
                    pos: cfg.pill_pos,
                    visible: cfg.pill,
                    hint: String::new(),
                    screen: cfg.pill_screen.map(|s| (s[0], s[1])),
                },
                Box::new(move |action| match action {
                    PillAction::OpenDashboard => open_dashboard(&pill_app),
                    PillAction::TogglePause => {
                        let paused = pill_app.state::<AppState>().tracker.lock().unwrap().cfg.paused;
                        apply_paused(&pill_app, !paused, 0);
                    }
                    PillAction::Moved(edge, pos, screen) => {
                        let state = pill_app.state::<AppState>();
                        let mut t = state.tracker.lock().unwrap();
                        t.cfg.pill_edge = edge;
                        t.cfg.pill_pos = pos;
                        t.cfg.pill_screen = screen.map(|s| [s.0, s.1]);
                        state.store.save_config(&t.cfg);
                    }
                }),
            );

            if !hidden {
                open_dashboard(&handle);
            }

            // Once, so Windows search can find typetrace by name.
            if !cfg.shortcut_made {
                let h = handle.clone();
                std::thread::spawn(move || {
                    if platform::ensure_start_menu_shortcut() {
                        let state = h.state::<AppState>();
                        let mut t = state.tracker.lock().unwrap();
                        t.cfg.shortcut_made = true;
                        state.store.save_config(&t.cfg);
                    }
                });
            }

            let (tx, rx) = mpsc::channel();
            platform::start_capture(tx);
            let t = tracker.clone();
            std::thread::spawn(move || worker(handle, t, rx));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("typetrace could not start");

    app.run(|handle, event| match event {
        // Closing the dashboard must not quit: the tracker lives on in the tray.
        RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        // Once the dashboard is gone, hand its memory back to Windows.
        RunEvent::WindowEvent {
            event: WindowEvent::Destroyed,
            ..
        } => {
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(3));
                platform::trim_memory();
            });
        }
        RunEvent::Exit => handle.state::<AppState>().tracker.lock().unwrap().flush(),
        _ => {}
    });
}
