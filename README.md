# typetrace

**See how you really type. Get faster, slip less, and look after your hands. All on your own PC.**

[![build](https://github.com/rasu1654/typetrace/actions/workflows/build.yml/badge.svg)](https://github.com/rasu1654/typetrace/actions/workflows/build.yml)
![platform: Windows](https://img.shields.io/badge/platform-Windows-1f9e8f)
![license: MIT](https://img.shields.io/badge/license-MIT-1f9e8f)

typetrace is a free, open-source typing coach for Windows. It sits quietly in your tray, learns how you type in every app you use, and turns that into clear numbers and small, useful nudges. It never keeps what you type, and it has no network code at all, so nothing ever leaves your computer.

![The typetrace dashboard](docs/insights.png)

*Every picture in this page uses made-up demo numbers.*

## What you get

| You want to... | typetrace gives you... |
|---|---|
| Know how fast you really type | A speed that comes from your real work in every app, not from a one-minute test |
| See where your typing time goes | Your words split by app and by kind of work: coding, chat, email, documents |
| Build a daily typing habit | A goal ring, a streak counter and 26 weeks of activity at a glance |
| Fix the mistakes you keep making | A one-minute drill made from *your* slowest letters and *your* most corrected words |
| Stop repeating the same typo | The right word shown the moment you repeat a slip you have fixed before |
| Type for years without strain | A break reminder that notices when you are slowing down or getting sloppy |
| Keep your typing private | Counts and timing only, plain files you can read, nothing sent anywhere |

## Know your real speed, not a one-minute test score

Typing tests measure how fast you type when you are being tested. typetrace measures how fast you type when you are working.

- **One honest number.** Your speed is worked out from your real typing, in every app, all day. Time spent thinking or reading is left out, so the number reflects your hands, not your coffee breaks.
- **A fair comparison.** typetrace compares today with *your own* earlier days ("faster than 78% of your earlier days") and shows where today sits between your slowest and best day. There are no strangers and no leaderboards.
- **Your rules.** Decide how long a pause ends a typing burst (1 to 30 seconds). Change it and every past day is recalculated, with no history lost.
- **The basics at a glance.** Words typed, accuracy, time spent typing, and how each compares with the period before.

## See where your typing time goes

![Where you type, and the activity calendar](docs/where-you-type.png)

Open **Where you type** to see how your words split across apps and kinds of work. Curious how much of your day is code, chat or email? How fast you are in each? It is all there, and you can move any app into another group or hide an app completely.

## Build a typing habit you can see

- A **daily goal ring** shows how close you are to your word goal today.
- A **streak** counts the days in a row you typed, with your longest streak next to it.
- A **26-week calendar** makes a quiet week look quiet and a busy month look busy.
- A short Windows notice when you reach your goal, beat your biggest day, hit a streak mark (3, 7, 14, 30 days and on) or pass a word milestone. One switch turns all notices off.

## Spot patterns, and know when you are at your best

![Typing by hour and weekday](docs/patterns.png)

- **Hour of day and day of week** show when you do most of your typing and when you are fastest.
- **Speed and words over 12 weeks** show whether you are really improving.
- **Personal records** keep your biggest day, fastest day and longest streak.
- **What stands out** writes the findings in plain sentences, for example *"Your fastest hour is around 10:00"* or *"You type fastest in code (60 wpm) and slowest in whatsapp (40 wpm)"*.
- **Last week** sums up your last full week and compares it with the week before. On your first typing of a new week you get a one-line summary notice.

![What stands out, and last week](docs/week.png)

## Fix your weak spots in about a minute

![A practice drill in progress](docs/practice-drill.png)

typetrace notices which letter pairs slow you down and which words you keep correcting. The **practice drill** turns them into 30 words to type, so you spend your practice time on *your* weak spots instead of random text.

![The result of a drill, compared with your usual speed](docs/practice-result.png)

When you finish, you see your speed and accuracy next to your usual speed, and the words you slipped on. Typing inside typetrace is never added to your statistics, so practice cannot distort your numbers.

## Stop repeating the same typo

![Slips typetrace has learned from your corrections](docs/practice-slips.png)

Every time you misspell a word and then fix it yourself, typetrace remembers the pair. After you have fixed the same slip twice, the edge meter shows the right word the next time you repeat it. It also catches swapped letters ("becuase") when only one real word fits.

typetrace only *suggests*. It never types or changes anything in your apps, so it can never alter a command, a password or a name. One switch turns it off.

## Look after your hands

- **Tiredness-aware breaks.** After 20 minutes of steady typing, typetrace compares your last few minutes with the start of the stretch. If you have slowed down clearly, or you are correcting far more than before, it suggests a short break. At most once per stretch.
- **A timer, if you prefer.** Set a number of minutes of steady typing before a reminder.

## Know your keyboard

![Keyboard heatmap and most used shortcuts](docs/keyboard.png)

The heatmap shades every key by how often you press it. The shortcut list shows the combinations you rely on most. Spot the shortcuts you overuse, the keys you hammer, and the ones you never touch.

## Always in view, never in the way

![The edge meter at rest, open, and suggesting a word](docs/edge-meter.png)

A slim pill sits on the edge of your screen and takes almost no space. Hover it and it opens:

- your **live speed while you type**, and your **all-time average** when you stop,
- today's **words** and progress towards your goal,
- a **pause** button and a button that opens the dashboard.

Drag it to any edge or corner of any screen and it stays there, including on a second monitor. When you repeat a slip, it opens by itself for a few seconds and shows the right word.

## You stay in control

- **Pause anywhere:** press **Ctrl+Alt+P**, or pause for 15 minutes or an hour from the tray icon. Timed pauses end by themselves.
- **Never record some apps:** list a password manager or banking app and it is skipped completely.
- **Your words, your list:** add names, product terms or words in other languages under **Settings > Your own words**.
- **Export everything** as CSV or JSON, or **delete** a range of days or all data, with a button.
- **Dark and light themes** and an accent colour of your choice.

![Settings](docs/settings.png)

![The same dashboard in the light theme](docs/insights-light.png)

## Your typing stays yours

typetrace is built so that what you typed cannot be rebuilt from what it keeps.

| What typetrace keeps | What it never keeps |
|---|---|
| Per minute and per app: key presses, characters, finished words, backspaces, and the length of pauses between keys | The order of the keys you press |
| Per day: how often each key and each shortcut was pressed | Text, sentences, clipboard contents |
| Per day: how often each letter pair was typed, and how fast | Passwords, names, codes, anything containing a digit |
| Per day: a tally of words, **only** for words found in the built-in word list | Any word that is not in the word list |
| Your slips (can be turned off): a misspelling with the listed word you corrected it to, only when the two differ by one or two letters | Any other unknown word, corrected or not |
| | Window titles, web addresses, file names |

**How the word tally stays safe.** The letters of the word you are typing live in memory only. When you press space, the word is looked up in the word list. If it is there, its counter goes up by one. If not, it is dropped. Either way the letters are thrown away.

- Keys sent by other programs (paste tools, dictation, automation) are ignored.
- All data is plain text in `%APPDATA%\typetrace`. Open the files in any editor and check for yourself.
- typetrace has **no network code**: no account, no sync, no telemetry, no update check.
- The whole source is here. Because it listens to the keyboard system-wide, some antivirus tools may ask about it. That is the reason the code is open.
- One limit worth knowing: Windows does not let a normal program see keys typed into windows that run as administrator, so those are not counted.

## Light on your PC

typetrace is built to cost almost nothing while it runs in the background.

| State | Memory |
|---|---|
| In the tray with the edge meter showing, dashboard closed | about 3 MB private memory (Task Manager's working set shows 13 to 16 MB), one process |
| Dashboard window open | about 200 MB (the Windows web engine, WebView2, that draws it) |

The dashboard is loaded only while its window is open and is fully unloaded when you close it. The edge meter is drawn directly by Windows, not as a web page, so it does not keep the web engine alive. Figures were measured on Windows 11 with the release build, over a four-hour log of the running app.

## Works the way Windows users expect

- **Any screen.** The dashboard opens centred on the screen you are using and fits it, down to small laptop screens. The edge meter follows each screen's scaling (100%, 125%, 150% and so on).
- **Any account.** Everything is per user, so no administrator rights are needed, and each person who signs in gets their own copy and their own data.
- **Easy to find.** On first run typetrace adds itself to the Start menu, so typing "typetrace" in Windows search finds it. Starting it again while it runs in the tray simply opens the dashboard.
- **Start with Windows** is one switch in Settings. It starts hidden in the tray.

## Install

Download the installer from the [Releases](https://github.com/rasu1654/typetrace/releases) page and run it. It installs for the current user only and needs no administrator rights. typetrace is built and tested on Windows 11; Windows 10 should work too, and the installer fetches Microsoft's WebView2 if it is missing.

The installer is not code-signed, so Windows SmartScreen may show a warning the first time. Choose **More info** and then **Run anyway**, or build it yourself (below).

## How speed is measured

Real typing is full of pauses for thinking and reading, so speed is measured over typing bursts only. A pause longer than the limit you choose (1, 2, 3, 5, 10 or 30 seconds; 5 by default) does not count as typing time. For speed, one word is five characters, the usual typing-test rule, so your number compares with typing tests. The "words typed" totals are real words, counted each time a run of letters or digits ends with a space, Enter or Tab.

The pause lengths are stored in buckets, so changing the limit recalculates every past day.

## Build it yourself

You need [Rust](https://rustup.rs) and the [Tauri prerequisites for Windows](https://tauri.app/start/prerequisites/). No Node.js is needed: the interface is plain HTML, CSS and JavaScript in `ui/`.

```powershell
cd src-tauri
cargo test --lib
cargo run
```

To build the installer:

```powershell
cargo install tauri-cli --version "^2" --locked
cargo tauri build
```

To work on the interface without the app, serve the `ui` folder and open it in a browser. It then shows demo numbers from `ui/demo.js`. Add `?tab=Practice&range=7d&theme=light&drill=run` to the address to pick the view.

## Layout of the code

| Path | What it holds |
|---|---|
| `src-tauri/src/tracker.rs` | Turns key presses into counts. The only place typed letters exist, briefly, in memory. |
| `src-tauri/src/model.rs` | The stored records and the settings. |
| `src-tauri/src/store.rs` | Reading and writing the plain-text data files. |
| `src-tauri/src/stats.rs` | Every number the dashboard shows. |
| `src-tauri/src/dict.rs` | The word list lookup (searched in place, so it takes no memory). |
| `src-tauri/src/drill.rs` | Picks the words for a practice drill. |
| `src-tauri/src/platform/` | The Windows-only parts: keyboard listener, name of the app in front, start with Windows, and the natively drawn edge meter (`pill.rs`). |
| `src-tauri/src/geom.rs` | Where the edge meter sits and which edge it docks to. |
| `src-tauri/src/lib.rs` | The app shell: windows, tray, commands. |
| `src-tauri/resources/words.txt` | The built-in word list (about 79,000 words, kept sorted). |
| `src-tauri/resources/common.txt` | Everyday words used to fill practice drills. |
| `src-tauri/resources/NOTICE.txt` | Where the word list comes from and its licence notices. |
| `ui/` | The dashboard. |

## Adding words

The built-in list holds about 79,000 English words in American and British spelling, built from the [SCOWL](https://wordlist.aspell.net) dictionaries (see `src-tauri/resources/NOTICE.txt`). Names, abbreviations and anything with an apostrophe are not in it. To count more words, add them under **Settings > Your own words**. For whole lists, or words in another language, you can also put `.txt` files with one or more words per line into `%APPDATA%\typetrace\wordlists` and restart typetrace.

## Other systems

Only Windows is supported for now. Everything specific to Windows is in `src-tauri/src/platform/` (`windows.rs` and `pill.rs`); a port needs the same functions for another system. Contributions are welcome.

## License

[MIT](LICENSE). The word list is derived from SCOWL; its notices are in `src-tauri/resources/NOTICE.txt`.
