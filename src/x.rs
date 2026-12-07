//! What NIRUKIT's window does not do for NIRUEDITVIEW: the wishes for the
//! window (full screen, title, the clipboard) the shell takes, and the keys
//! as this viewer reads them. Drops and the clipboard are NIRUKIT's X layer.
use nirukit::x::X;
use x11rb::protocol::xproto::*;

/// What the app wants from the window; the shell takes full screen
/// (`App::take_fullscreen`) and the clipboard (`App::update`).
#[derive(Default)]
pub struct Win {
    pub fullscreen: bool,
    pub sent_fullscreen: bool,
    pub title: String,
    pub claim_clipboard: bool,
}

impl Win {
    pub fn toggle_fullscreen(&mut self) {
        self.fullscreen = !self.fullscreen;
    }

    pub fn set_title(&mut self, t: &str) {
        self.title.clear();
        self.title.push_str(t);
    }
}

/// The keysym of a key as NIRUEDITVIEW has always read it: Shift picks the
/// second column; Caps Lock and AltGr do not change the bindings.
pub fn keysym(x: &X, keycode: u8, state: KeyButMask) -> u32 {
    let plain = u16::from(state) & !u16::from(KeyButMask::LOCK | KeyButMask::MOD5);
    x.keysym(keycode, KeyButMask::from(plain))
}

/// Keysyms used by the app.
pub mod keys {
    pub const ESCAPE: u32 = 0xff1b;
    pub const RETURN: u32 = 0xff0d;
    pub const KP_ENTER: u32 = 0xff8d;
    pub const BACKSPACE: u32 = 0xff08;
    pub const DELETE: u32 = 0xffff;
    pub const LEFT: u32 = 0xff51;
    pub const UP: u32 = 0xff52;
    pub const RIGHT: u32 = 0xff53;
    pub const DOWN: u32 = 0xff54;
    pub const PRIOR: u32 = 0xff55;
    pub const NEXT: u32 = 0xff56;
    pub const HOME: u32 = 0xff50;
    pub const END: u32 = 0xff57;
    pub const F1: u32 = 0xffbe;
    pub const F11: u32 = 0xffc8;
    pub const KP_ADD: u32 = 0xffab;
    pub const KP_SUBTRACT: u32 = 0xffad;
}
