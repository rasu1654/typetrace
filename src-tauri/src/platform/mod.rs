//! The parts that differ per operating system: reading key presses, naming
//! the app in front, starting with the system, and drawing the edge pill.
//! To support another system, add files next to `windows.rs` and `pill.rs`
//! with the same functions.

use crate::tracker::Live;

/// Everything the edge pill needs to draw itself.
#[derive(Clone, Debug)]
pub struct PillState {
    pub live: Live,
    /// Accent colour as red, green, blue.
    pub accent: (u8, u8, u8),
    /// "left", "right", "top" or "bottom".
    pub edge: String,
    /// Position along that edge, 0 to 1.
    pub pos: f64,
    pub visible: bool,
    /// The likely right word for a slip just typed; empty when there is none.
    /// While set, the pill opens by itself and shows it.
    pub hint: String,
    /// Top-left corner of the screen the pill sits on; None means the main screen.
    pub screen: Option<(i32, i32)>,
}

/// What the user did on the pill.
#[derive(Clone, Debug)]
pub enum PillAction {
    TogglePause,
    OpenDashboard,
    /// Dragged and dropped: the new edge, the position along it, and the
    /// top-left corner of the screen it now belongs to.
    Moved(String, f64, Option<(i32, i32)>),
}

#[cfg(windows)]
mod pill;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use pill::{pill_start, pill_update, wake_existing};
#[cfg(windows)]
pub use windows::*;

#[cfg(not(windows))]
mod unsupported {
    use super::{PillAction, PillState};
    use crate::tracker::KeyEvent;
    use std::sync::mpsc::Sender;

    pub fn start_capture(_tx: Sender<KeyEvent>) {}
    pub fn foreground_app() -> String {
        String::new()
    }
    pub fn already_running() -> bool {
        false
    }
    pub fn autostart_enabled() -> bool {
        false
    }
    pub fn set_autostart(_on: bool) -> Result<(), String> {
        Err("Start with the system is not supported here yet.".into())
    }
    pub fn trim_memory() {}
    pub fn ensure_start_menu_shortcut() -> bool {
        false
    }
    pub fn wake_existing() {}
    pub fn pill_start(_state: PillState, _on_action: Box<dyn Fn(PillAction) + Send + Sync>) {}
    pub fn pill_update(_change: impl FnOnce(&mut PillState)) {}
}
#[cfg(not(windows))]
pub use unsupported::*;
