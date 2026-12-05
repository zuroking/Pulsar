//! Global hotkey bindings.

use serde::{Deserialize, Serialize};

/// Windows virtual-key code of F6.
pub const VK_F6: u32 = 0x75;
/// Windows virtual-key code of Escape.
pub const VK_ESCAPE: u32 = 0x1B;

/// A global hotkey: one key plus modifiers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyBinding {
    /// Windows virtual-key code (the UI captures `KeyboardEvent.keyCode`,
    /// which is the same numbering).
    pub vk: u32,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Cosmetic label shown in the UI.
    pub label: String,
}

impl HotkeyBinding {
    /// A binding without modifiers.
    pub fn plain(vk: u32, label: impl Into<String>) -> Self {
        Self {
            vk,
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            label: label.into(),
        }
    }
}

/// Default start/stop hotkey: F6.
pub fn default_start_stop() -> HotkeyBinding {
    HotkeyBinding::plain(VK_F6, "F6")
}

/// Default emergency stop: Esc.
pub fn default_emergency_stop() -> HotkeyBinding {
    HotkeyBinding::plain(VK_ESCAPE, "Esc")
}
