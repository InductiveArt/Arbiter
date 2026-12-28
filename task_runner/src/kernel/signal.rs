use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

static TERMINATED: AtomicBool = AtomicBool::new(false);

// Whether the host asked this process to stop.
pub fn terminated() -> bool {
    TERMINATED.load(Ordering::Relaxed)
}

// Makes the host's request to stop, a terminal's interrupt among them, set a
// flag instead of ending the process at once: a body stops at its next
// checkpoint and leaves its record, and a run stops what it has out.
#[cfg(unix)]
pub fn stop_on_signal() {
    extern "C" fn noted(_: libc::c_int) {
        TERMINATED.store(true, Ordering::Relaxed);
    }
    let handler = noted as extern "C" fn(libc::c_int) as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGINT, handler);
    }
}

#[cfg(not(unix))]
pub fn stop_on_signal() {}
