//! Real-PTY smoke tests for the Ratatui `sweep clean` TUI.
//!
//! Spawns the real `sweep` binary attached to a pseudo-terminal inside a
//! sandboxed `SWEEP_HOME`, waits briefly for the alternate-screen TUI frame,
//! sends `q` / `Esc`, and verifies clean exit code `2` with zero hang.

#![cfg(unix)]

mod common;

use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn openpty() -> (OwnedFd, OwnedFd) {
    // SAFETY: standard POSIX PTY open/grant/unlock/ptsname/open sequence.
    unsafe {
        let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
        assert!(master >= 0, "posix_openpt failed");
        assert_eq!(libc::grantpt(master), 0, "grantpt failed");
        assert_eq!(libc::unlockpt(master), 0, "unlockpt failed");
        let name = libc::ptsname(master);
        assert!(!name.is_null(), "ptsname failed");
        let slave = libc::open(name, libc::O_RDWR | libc::O_NOCTTY);
        assert!(slave >= 0, "open(slave) failed");
        let ws = libc::winsize {
            ws_row: 30,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        libc::ioctl(slave, libc::TIOCSWINSZ, &ws);
        (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave))
    }
}

fn spawn_clean_in_pty(home: &std::path::Path, key_bytes: &[u8]) -> (i32, Vec<u8>) {
    let (master, slave) = openpty();
    let master_raw = master.as_raw_fd();
    let slave_raw = slave.as_raw_fd();

    let mut child = Command::new(env!("CARGO_BIN_EXE_sweep"));
    child
        .args(["clean", "--dry-run", "--no-color", "--no-unicode"])
        .env("SWEEP_HOME", home)
        .env("SWEEP_TEST_GUARD", "1")
        .env("SWEEP_REDUCE_MOTION", "1")
        .stdin(Stdio::from(slave.try_clone().expect("clone slave stdin")))
        .stdout(Stdio::from(slave.try_clone().expect("clone slave stdout")))
        .stderr(Stdio::from(slave))
        .process_group(0);

    // SAFETY: setsid + TIOCSCTTY in pre_exec attaches the PTY as controlling terminal.
    unsafe {
        child.pre_exec(move || {
            libc::ioctl(0, libc::TIOCSCTTY as _, 0);
            let _ = slave_raw;
            Ok(())
        });
    }

    let mut proc = child.spawn().expect("spawn sweep clean in pty");

    // Put master non-blocking so drain never hangs.
    // SAFETY: fcntl F_GETFL/F_SETFL on owned valid master fd.
    unsafe {
        let flags = libc::fcntl(master_raw, libc::F_GETFL);
        libc::fcntl(master_raw, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }

    let mut master_file = std::fs::File::from(master);
    let mut output = Vec::new();
    let mut buf = [0u8; 4096];

    // Wait briefly for the TUI to enter alternate screen and render.
    let render_deadline = Instant::now() + Duration::from_secs(3);
    let mut sent = false;
    let exit_deadline = Instant::now() + Duration::from_secs(6);

    loop {
        match master_file.read(&mut buf) {
            Ok(0) => {}
            Ok(n) => output.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => {}
        }

        if !sent && (!output.is_empty() || Instant::now() >= render_deadline) {
            std::thread::sleep(Duration::from_millis(120));
            let _ = master_file.write_all(key_bytes);
            let _ = master_file.flush();
            sent = true;
        }

        if let Some(status) = proc.try_wait().expect("try_wait") {
            let code = status.code().unwrap_or(-1);
            // Drain any final bytes.
            for _ in 0..5 {
                match master_file.read(&mut buf) {
                    Ok(n) if n > 0 => output.extend_from_slice(&buf[..n]),
                    _ => break,
                }
            }
            return (code, output);
        }

        if Instant::now() >= exit_deadline {
            let _ = proc.kill();
            let _ = proc.wait();
            panic!(
                "PTY child timed out after sending {:?}; captured {} bytes",
                key_bytes,
                output.len()
            );
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

#[test]
fn pty_clean_enters_alternate_screen_and_aborts_on_q() {
    let dir = tempfile::tempdir().expect("tempdir");
    common::scan_fixture(dir.path());
    let (code, output) = spawn_clean_in_pty(dir.path(), b"q");
    assert_eq!(code, 2, "q must abort with exit 2; got {code}");
    let text = String::from_utf8_lossy(&output);
    assert!(
        text.contains("\x1b[?1049h"),
        "expected alternate screen enter sequence in PTY output"
    );
    assert!(
        text.contains("\x1b[?1049l"),
        "expected alternate screen leave sequence on exit"
    );
}

#[test]
fn pty_clean_aborts_on_esc() {
    let dir = tempfile::tempdir().expect("tempdir");
    common::scan_fixture(dir.path());
    let (code, _output) = spawn_clean_in_pty(dir.path(), b"\x1b");
    assert_eq!(code, 2, "esc must abort with exit 2; got {code}");
}
