//! A file dropped on NIRUEDITVIEW from another program (XDND 5), against a
//! real X server: this test is the drag source, as a file manager is. The
//! window says it takes the drop, asks for `text/uri-list`, says it is done
//! and opens the picture. Runs only in a private display with
//! NIRUEDITVIEW_XVFB set:
//!
//!     tests/drop.sh [DISPLAY_NUMBER]
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

fn bin() -> String {
    std::env::var("NIRUEDITVIEW_TEST_BIN")
        .unwrap_or_else(|_| env!("CARGO_BIN_EXE_nirueditview").to_string())
}

fn atom(c: &RustConnection, name: &str) -> Atom {
    c.intern_atom(false, name.as_bytes())
        .unwrap()
        .reply()
        .unwrap()
        .atom
}

fn prop(c: &RustConnection, w: Window, a: Atom) -> Vec<u8> {
    c.get_property(false, w, a, AtomEnum::ANY, 0, 1024)
        .ok()
        .and_then(|r| r.reply().ok())
        .map(|r| r.value)
        .unwrap_or_default()
}

struct Prog {
    child: Child,
    dir: std::path::PathBuf,
}

impl Drop for Prog {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The main window of the program: WM_CLASS nirueditview, XdndAware.
fn find_window(c: &RustConnection, root: Window, aware: Atom) -> Option<Window> {
    let tree = c.query_tree(root).ok()?.reply().ok()?;
    tree.children.into_iter().find(|&w| {
        prop(c, w, AtomEnum::WM_CLASS.into()) == b"nirueditview\0NIRUEDITVIEW\0"
            && !prop(c, w, aware).is_empty()
            && c.get_window_attributes(w)
                .ok()
                .and_then(|r| r.reply().ok())
                .is_some_and(|a| a.map_state == MapState::VIEWABLE)
    })
}

/// Events of the source connection until `f` gives a value (10 s at most).
fn pump<T>(c: &RustConnection, what: &str, mut f: impl FnMut(Event) -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        c.flush().unwrap();
        while let Some(ev) = c.poll_for_event().unwrap() {
            if let Some(v) = f(ev) {
                return v;
            }
        }
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_file_dropped_from_another_program_opens() {
    if std::env::var_os("NIRUEDITVIEW_XVFB").is_none() {
        eprintln!("skipped: NIRUEDITVIEW_XVFB is not set (tests/drop.sh)");
        return;
    }
    let dir = std::env::temp_dir().join(format!("nirueditview-drop-{}", std::process::id()));
    let home = dir.join("home");
    std::fs::create_dir_all(home.join("Pictures")).unwrap();
    // A small picture with a space in its name (percent-encoded in the URI).
    let pic = home.join("Pictures/dropped picture.png");
    let st = Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x240",
        ])
        .args(["-frames:v", "1"])
        .arg(&pic)
        .status()
        .expect("ffmpeg");
    assert!(st.success());
    let child = Command::new(bin())
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .spawn()
        .unwrap();
    let _prog = Prog {
        child,
        dir: dir.clone(),
    };

    let (c, screen) = x11rb::connect(None).unwrap();
    let root = c.setup().roots[screen].root;
    let a = |n: &str| atom(&c, n);
    let (aware, enter, position, status, drop, finished, selection, copy, uri_list) = (
        a("XdndAware"),
        a("XdndEnter"),
        a("XdndPosition"),
        a("XdndStatus"),
        a("XdndDrop"),
        a("XdndFinished"),
        a("XdndSelection"),
        a("XdndActionCopy"),
        a("text/uri-list"),
    );
    let name = a("_NET_WM_NAME");
    let mut target = 0;
    let end = Instant::now() + Duration::from_secs(10);
    while target == 0 {
        target = find_window(&c, root, aware).unwrap_or(0);
        assert!(Instant::now() < end, "no NIRUEDITVIEW window");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        prop(&c, target, aware),
        5u32.to_ne_bytes(),
        "XDND version 5"
    );

    // The source: a window of ours that owns XdndSelection.
    let src = c.generate_id().unwrap();
    c.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        src,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_OUTPUT,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )
    .unwrap();
    c.set_selection_owner(src, selection, x11rb::CURRENT_TIME)
        .unwrap();
    let send = |kind: Atom, d: [u32; 5]| {
        c.send_event(
            false,
            target,
            EventMask::NO_EVENT,
            ClientMessageEvent::new(32, target, kind, d),
        )
        .unwrap();
        c.flush().unwrap();
    };
    send(enter, [src, 5 << 24, uri_list, 0, 0]);
    send(position, [src, 0, (200 << 16) | 150, 0, copy]);
    let (accept, action) = pump(&c, "XdndStatus", |ev| match ev {
        Event::ClientMessage(e) if e.type_ == status => {
            let d = e.data.as_data32();
            assert_eq!(d[0], target);
            Some((d[1] & 1 == 1, d[4]))
        }
        _ => None,
    });
    assert!(accept, "the window does not take the drop");
    assert_eq!(action, copy);
    send(drop, [src, 0, 0, 0, 0]);
    // The window asks for the files and says it is done.
    let uri = format!("file://{}\r\n", pic.to_str().unwrap().replace(' ', "%20"));
    let mut served = false;
    let ok = pump(&c, "XdndFinished", |ev| match ev {
        Event::SelectionRequest(e) => {
            assert_eq!(e.selection, selection);
            assert_eq!(e.target, uri_list);
            c.change_property8(
                PropMode::REPLACE,
                e.requestor,
                e.property,
                uri_list,
                uri.as_bytes(),
            )
            .unwrap();
            let n = SelectionNotifyEvent {
                response_type: SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: e.time,
                requestor: e.requestor,
                selection: e.selection,
                target: e.target,
                property: e.property,
            };
            c.send_event(false, e.requestor, EventMask::NO_EVENT, n)
                .unwrap();
            c.flush().unwrap();
            served = true;
            None
        }
        Event::ClientMessage(e) if e.type_ == finished => {
            let d = e.data.as_data32();
            assert_eq!(d[0], target);
            Some((d[1] & 1 == 1, d[2]))
        }
        _ => None,
    });
    assert_eq!(ok, (true, copy), "XdndFinished: done, copied");
    // The data is asked for before the drop is finished, and may be
    // answered after: keep serving until the picture is open.
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        while let Some(ev) = c.poll_for_event().unwrap() {
            if let Event::SelectionRequest(e) = ev {
                c.change_property8(
                    PropMode::REPLACE,
                    e.requestor,
                    e.property,
                    uri_list,
                    uri.as_bytes(),
                )
                .unwrap();
                let n = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: e.time,
                    requestor: e.requestor,
                    selection: e.selection,
                    target: e.target,
                    property: e.property,
                };
                c.send_event(false, e.requestor, EventMask::NO_EVENT, n)
                    .unwrap();
                c.flush().unwrap();
                served = true;
            }
        }
        let title = String::from_utf8_lossy(&prop(&c, target, name)).into_owned();
        if title.contains("dropped picture.png") {
            break;
        }
        assert!(
            Instant::now() < end,
            "the dropped picture did not open (title {title:?}, asked for: {served})"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(served);
}
