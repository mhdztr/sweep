//! Minimal SIGINT interruption flag and RAII guard for mutating executions.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

static INTERRUPTED: AtomicBool = AtomicBool::new(false);
static SIGNAL_GUARD_LOCK: Mutex<()> = Mutex::new(());

/// Returns `true` once SIGINT has been received since the last [`arm`].
pub fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::Relaxed)
}

/// Clears the recorded SIGINT flag.
pub fn clear_interrupted() {
    INTERRUPTED.store(false, Ordering::Relaxed);
}

fn on_sigint() {
    INTERRUPTED.store(true, Ordering::Relaxed);
}

extern "C" fn sigint_handler(_sig: libc::c_int) {
    on_sigint();
}

fn zero_sigaction() -> libc::sigaction {
    // SAFETY: `sigaction` is a plain C struct; zero-init is valid before setting fields.
    let mut sa: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: `sa_mask` is a valid out-pointer inside `sa`.
    unsafe {
        libc::sigemptyset(&mut sa.sa_mask);
    }
    sa
}

/// RAII guard installing a SIGINT handler and restoring the previous disposition on drop.
pub struct SignalGuard {
    saved_int: libc::sigaction,
    _lock: MutexGuard<'static, ()>,
}

impl SignalGuard {
    pub fn install() -> io::Result<Self> {
        let lock = SIGNAL_GUARD_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut saved_int = zero_sigaction();
        let mut int = zero_sigaction();
        int.sa_sigaction = sigint_handler as *const () as libc::sighandler_t;
        // SAFETY: `int` is fully initialized with an async-signal-safe handler and `saved_int` is a valid out-pointer.
        unsafe {
            if libc::sigaction(libc::SIGINT, &int, &mut saved_int) != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(Self {
            saved_int,
            _lock: lock,
        })
    }
}

impl Drop for SignalGuard {
    fn drop(&mut self) {
        // SAFETY: `self.saved_int` holds the prior disposition saved in `install`.
        unsafe {
            libc::sigaction(libc::SIGINT, &self.saved_int, std::ptr::null_mut());
        }
    }
}

/// Clears any stale SIGINT flag and installs [`SignalGuard`].
pub fn arm() -> io::Result<SignalGuard> {
    clear_interrupted();
    SignalGuard::install()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_and_guard_install_and_restore_cleanly() {
        let guard = arm().expect("install signal guard");
        assert!(!interrupted());
        on_sigint();
        assert!(interrupted());
        clear_interrupted();
        assert!(!interrupted());
        drop(guard);
    }
}
