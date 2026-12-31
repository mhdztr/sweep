//! Safety proof for `sweep clean` wiring: abort mutates nothing and creates no state dir.

#![cfg(unix)]

mod common;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt as _;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use sweep::ctx::Ctx;
use sweep::ui::Theme;
use sweep::ui::checklist::Selection;
use sweep::ui::tui::app::{App, HostInfo, TuiExit};
use sweep::ui::tui::events::handle_key;

#[test]
fn clean_abort_leaves_fixture_untouched() {
    let dir = tempfile::tempdir().expect("tempdir");
    common::scan_fixture(dir.path());
    let state = sweep::state::state_dir(dir.path());
    let before = common::manifest(dir.path());

    let ctx = Ctx::for_test(dir.path().to_path_buf());
    let out = sweep::scan::run(&ctx, Arc::new(AtomicBool::new(false)), None);
    let guards: BTreeMap<&str, String> = BTreeMap::new();
    let sel = Selection::new(&out.results, ctx.effective_preset(), false, false, &guards);
    let host = HostInfo {
        distro_name: "Arch".into(),
        hostname: "box".into(),
        root_total: 1000,
        root_used: 500,
        home: dir.path().to_path_buf(),
    };
    let mut app = App::from_scan(
        host,
        out,
        sel,
        guards,
        Theme {
            color: false,
            unicode: false,
        },
        true,
    );
    handle_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE),
    );
    assert_eq!(app.should_exit, Some(TuiExit::Abort));

    assert_eq!(
        before,
        common::manifest(dir.path()),
        "abort must not mutate anything under home"
    );
    assert!(!state.exists(), "abort must not create state dir");
}

#[test]
fn pty_abort_leaves_fixture_untouched() {
    let dir = tempfile::tempdir().expect("tempdir");
    common::scan_fixture(dir.path());
    let state = sweep::state::state_dir(dir.path());
    let before = common::manifest(dir.path());

    // SAFETY: standard POSIX PTY creation sequence.
    let (master, slave) = unsafe {
        let m = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
        assert!(m >= 0);
        assert_eq!(libc::grantpt(m), 0);
        assert_eq!(libc::unlockpt(m), 0);
        let name = libc::ptsname(m);
        assert!(!name.is_null());
        let s = libc::open(name, libc::O_RDWR | libc::O_NOCTTY);
        assert!(s >= 0);
        (OwnedFd::from_raw_fd(m), OwnedFd::from_raw_fd(s))
    };
    let master_raw = master.as_raw_fd();

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sweep"));
    cmd.args(["clean", "--no-color", "--no-unicode"])
        .env("SWEEP_HOME", dir.path())
        .env("SWEEP_TEST_GUARD", "1")
        .env("SWEEP_REDUCE_MOTION", "1")
        .stdin(Stdio::from(slave.try_clone().expect("clone stdin")))
        .stdout(Stdio::from(slave.try_clone().expect("clone stdout")))
        .stderr(Stdio::from(slave))
        .process_group(0);
    // SAFETY: attach controlling terminal.
    unsafe {
        cmd.pre_exec(|| {
            libc::ioctl(0, libc::TIOCSCTTY as _, 0);
            Ok(())
        });
    }
    let mut proc = cmd.spawn().expect("spawn");
    // SAFETY: set master non-blocking.
    unsafe {
        let flags = libc::fcntl(master_raw, libc::F_GETFL);
        libc::fcntl(master_raw, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
    let mut mf = std::fs::File::from(master);
    let mut buf = [0u8; 2048];
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut sent = false;
    loop {
        let n = mf.read(&mut buf).unwrap_or(0);
        if !sent && (n > 0 || Instant::now() + Duration::from_secs(3) >= deadline) {
            std::thread::sleep(Duration::from_millis(120));
            let _ = mf.write_all(b"q");
            let _ = mf.flush();
            sent = true;
        }
        if let Some(status) = proc.try_wait().expect("try_wait") {
            assert_eq!(status.code(), Some(2), "q abort must exit 2");
            break;
        }
        if Instant::now() >= deadline {
            let _ = proc.kill();
            let _ = proc.wait();
            panic!("PTY abort test timed out");
        }
        std::thread::sleep(Duration::from_millis(15));
    }

    assert_eq!(
        before,
        common::manifest(dir.path()),
        "PTY abort must not mutate anything under home"
    );
    assert!(!state.exists(), "PTY abort must not create state dir");
}
