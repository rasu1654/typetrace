use crate::tracker::KeyEvent;
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, SetWindowsHookExW, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

static SENDER: OnceLock<Mutex<Sender<KeyEvent>>> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Called by Windows for every key press. It only forwards the key code and
/// time; keys produced by other programs (pasting tools, dictation) are skipped.
unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
        let msg = wparam as u32;
        let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        if (down || up) && kb.flags & LLKHF_INJECTED == 0 {
            if let Some(tx) = SENDER.get() {
                if let Ok(tx) = tx.lock() {
                    let _ = tx.send(KeyEvent {
                        vk: kb.vkCode as u16,
                        down,
                        time: kb.time,
                    });
                }
            }
        }
    }
    CallNextHookEx(null_mut(), code, wparam, lparam)
}

/// Starts a thread that listens for key presses system-wide.
pub fn start_capture(tx: Sender<KeyEvent>) {
    let _ = SENDER.set(Mutex::new(tx));
    std::thread::spawn(|| unsafe {
        let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), null_mut(), 0);
        if h.is_null() {
            eprintln!("typetrace: could not start the keyboard listener");
            return;
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}
    });
}

/// Program name of the window in front, lower case, such as "chrome.exe".
pub fn foreground_app() -> String {
    thread_local! {
        static CACHE: std::cell::RefCell<(isize, String)> = const { std::cell::RefCell::new((0, String::new())) };
    }
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return String::new();
        }
        let key = hwnd as isize;
        if let Some(hit) = CACHE.with(|c| {
            let c = c.borrow();
            (c.0 == key && !c.1.is_empty()).then(|| c.1.clone())
        }) {
            return hit;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return "unknown".into();
        }
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(proc);
        if ok == 0 {
            return "unknown".into();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = path.rsplit(['\\', '/']).next().unwrap_or("unknown").to_lowercase();
        CACHE.with(|c| *c.borrow_mut() = (key, name.clone()));
        name
    }
}

/// True if another copy of typetrace is already running for this user.
pub fn already_running() -> bool {
    unsafe {
        let name = wide("Local\\typetrace-single-instance");
        let h = CreateMutexW(null(), 0, name.as_ptr());
        !h.is_null() && GetLastError() == ERROR_ALREADY_EXISTS
    }
}

/// Puts a typetrace entry in the user's Start menu, so Windows search finds
/// it by name. Returns true if the entry exists afterwards.
pub fn ensure_start_menu_shortcut() -> bool {
    use std::os::windows::process::CommandExt;
    let (Ok(appdata), Ok(exe)) = (std::env::var("APPDATA"), std::env::current_exe()) else {
        return false;
    };
    let dir = std::path::Path::new(&appdata).join("Microsoft\\Windows\\Start Menu\\Programs");
    let lnk = dir.join("typetrace.lnk");
    if lnk.exists() {
        return true;
    }
    if !dir.is_dir() {
        return false;
    }
    let q = |p: &std::path::Path| p.display().to_string().replace('\'', "''");
    let work = exe.parent().map(q).unwrap_or_default();
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.Description='typetrace: typing speed and analytics';$s.Save()",
        q(&lnk),
        q(&exe),
        work
    );
    let ok = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .creation_flags(0x0800_0000) // no console window
        .status()
        .is_ok_and(|s| s.success());
    ok && lnk.exists()
}

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

pub fn autostart_enabled() -> bool {
    unsafe {
        let (key, val) = (wide(RUN_KEY), wide("typetrace"));
        let mut size = 0u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut size,
        ) == 0
    }
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    unsafe {
        let (key, val) = (wide(RUN_KEY), wide("typetrace"));
        let rc = if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd = wide(&format!("\"{}\" --hidden", exe.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                val.as_ptr(),
                REG_SZ,
                cmd.as_ptr() as *const _,
                (cmd.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr())
        };
        // 2 = the value was already absent.
        if rc == 0 || (!on && rc == 2) {
            Ok(())
        } else {
            Err(format!("Windows refused the change (code {rc})."))
        }
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> *mut core::ffi::c_void;
    fn SetProcessWorkingSetSize(process: *mut core::ffi::c_void, min: usize, max: usize) -> i32;
}

/// Asks Windows to take back memory this process is no longer using
/// (for example after the dashboard was closed).
pub fn trim_memory() {
    unsafe {
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
