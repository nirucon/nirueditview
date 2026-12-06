//! What NIRUKIT's window does not do for NIRUEDITVIEW: full screen, files
//! dropped on the window (XDND), and a picture (image/png) or text from a
//! PDF on the clipboard. The window, keys and drawing are NIRUKIT's.
use nirukit::x::{Res, X};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::*;
use x11rb::wrapper::ConnectionExt as _;

pub struct Atoms {
    pub net_wm_state_fullscreen: Atom,
    pub png: Atom,
    pub uri_list: Atom,
    pub xdnd_aware: Atom,
    pub xdnd_position: Atom,
    pub xdnd_status: Atom,
    pub xdnd_drop: Atom,
    pub xdnd_finished: Atom,
    pub xdnd_selection: Atom,
    pub xdnd_copy: Atom,
    pub dnd_prop: Atom,
}

impl Atoms {
    /// Ask for every atom first and wait once: one round trip.
    pub fn intern(x: &X) -> Res<Self> {
        let names = [
            "_NET_WM_STATE_FULLSCREEN",
            "image/png",
            "text/uri-list",
            "XdndAware",
            "XdndPosition",
            "XdndStatus",
            "XdndDrop",
            "XdndFinished",
            "XdndSelection",
            "XdndActionCopy",
            "_NIRUEDITVIEW_DND",
        ];
        let cookies: Vec<_> = names
            .iter()
            .map(|n| x.c.intern_atom(false, n.as_bytes()))
            .collect::<Result<_, _>>()?;
        let mut g = Vec::with_capacity(names.len());
        for ck in cookies {
            g.push(ck.reply()?.atom);
        }
        Ok(Atoms {
            net_wm_state_fullscreen: g[0],
            png: g[1],
            uri_list: g[2],
            xdnd_aware: g[3],
            xdnd_position: g[4],
            xdnd_status: g[5],
            xdnd_drop: g[6],
            xdnd_finished: g[7],
            xdnd_selection: g[8],
            xdnd_copy: g[9],
            dnd_prop: g[10],
        })
    }

    /// Before the window is mapped: its class as before NIRUKIT (instance
    /// and class differ), XDND version 5, and no window icon (NIRUEDITVIEW
    /// has none of its own).
    pub fn setup(&self, x: &X) -> Res<()> {
        x.c.delete_property(x.win, x.atoms.net_wm_icon)?;
        x.c.change_property8(
            PropMode::REPLACE,
            x.win,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"nirueditview\0NIRUEDITVIEW\0",
        )?;
        x.c.change_property32(
            PropMode::REPLACE,
            x.win,
            self.xdnd_aware,
            AtomEnum::ATOM,
            &[5],
        )?;
        Ok(())
    }
}

/// What the app wants from the window; sent with [`Win::apply`] while the
/// app handles an X event.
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

    pub fn apply(&mut self, x: &X, a: &Atoms) {
        if self.fullscreen != self.sent_fullscreen {
            self.sent_fullscreen = self.fullscreen;
            // Ask the window manager for full screen (or back), EWMH style.
            let ev = ClientMessageEvent::new(
                32,
                x.win,
                x.atoms.net_wm_state,
                [
                    u32::from(self.fullscreen),
                    a.net_wm_state_fullscreen,
                    0,
                    1,
                    0,
                ],
            );
            let _ = x.c.send_event(
                false,
                x.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                ev,
            );
        }
        if std::mem::take(&mut self.claim_clipboard) {
            let _ = x.own_clipboard();
        }
        let _ = x.c.flush();
    }
}

/// Answer a paste: with the PNG bytes of a picture, or with text (from a
/// PDF) when there is text. Large pictures go in one property when the
/// server takes it (most do up to many megabytes).
pub fn answer(x: &X, a: &Atoms, e: &SelectionRequestEvent, png: &[u8], text: &str) {
    let k = &x.atoms;
    let prop = if e.property == x11rb::NONE {
        e.target
    } else {
        e.property
    };
    let string: Atom = AtomEnum::STRING.into();
    let ok = if e.target == k.targets {
        let offer = if text.is_empty() {
            vec![k.targets, a.png]
        } else {
            vec![k.targets, k.utf8, string]
        };
        x.c.change_property32(PropMode::REPLACE, e.requestor, prop, AtomEnum::ATOM, &offer)
            .is_ok()
    } else if (e.target == k.utf8 || e.target == string) && !text.is_empty() {
        let max = x.c.maximum_request_bytes().saturating_sub(64);
        text.len() <= max
            && x.c
                .change_property8(
                    PropMode::REPLACE,
                    e.requestor,
                    prop,
                    e.target,
                    text.as_bytes(),
                )
                .is_ok()
    } else if e.target == a.png && !png.is_empty() && text.is_empty() {
        let max = x.c.maximum_request_bytes().saturating_sub(64);
        png.len() <= max
            && x.c
                .change_property8(PropMode::REPLACE, e.requestor, prop, a.png, png)
                .is_ok()
    } else {
        false
    };
    let ev = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: e.time,
        requestor: e.requestor,
        selection: e.selection,
        target: e.target,
        property: if ok { prop } else { x11rb::NONE },
    };
    let _ = x.c.send_event(false, e.requestor, EventMask::NO_EVENT, ev);
    let _ = x.c.flush();
}

// ---------------------------------------------------------------- dropping

pub fn send_client(x: &X, to: Window, kind: Atom, data: [u32; 5]) {
    let ev = ClientMessageEvent::new(32, to, kind, data);
    let _ = x.c.send_event(false, to, EventMask::NO_EVENT, ev);
    let _ = x.c.flush();
}

pub fn request_drop(x: &X, a: &Atoms, time: u32) {
    let _ =
        x.c.convert_selection(x.win, a.xdnd_selection, a.uri_list, a.dnd_prop, time);
    let _ = x.c.flush();
}

pub fn take_drop(x: &X, a: &Atoms) -> Vec<u8> {
    x.c.get_property(true, x.win, a.dnd_prop, AtomEnum::ANY, 0, 1 << 24)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|r| r.value)
        .unwrap_or_default()
}

/// The keysym of a key as NIRUEDITVIEW has always read it: Shift picks the
/// second column; Caps Lock and AltGr do not change the bindings.
pub fn keysym(x: &X, keycode: u8, state: KeyButMask) -> u32 {
    let plain = u16::from(state) & !u16::from(KeyButMask::LOCK | KeyButMask::MOD5);
    x.keysym(keycode, KeyButMask::from(plain))
}

/// Local paths from a text/uri-list.
pub fn parse_uris(data: &[u8]) -> Vec<std::path::PathBuf> {
    String::from_utf8_lossy(data)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let rest = l.strip_prefix("file://")?;
            let path = rest.find('/').map(|i| &rest[i..])?;
            Some(std::path::PathBuf::from(percent_decode(path)))
        })
        .collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_uris_become_paths() {
        let p = parse_uris(b"file:///home/a/My%20Pictures/x.png\r\nfile://host/tmp/y.pdf\n# c\n");
        assert_eq!(
            p,
            vec![
                std::path::PathBuf::from("/home/a/My Pictures/x.png"),
                std::path::PathBuf::from("/tmp/y.pdf")
            ]
        );
    }
}
