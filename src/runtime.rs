//! Embassy executor run loop for the ESP8266 Arduino core, which yields to the
//! SDK (Wi-Fi, watchdog) whenever no task is ready, plus the panic handler.
//! The critical-section and time-driver implementations live in `arduino.rs`.

use core::mem::MaybeUninit;
use core::ptr::addr_of_mut;
use core::sync::atomic::{AtomicBool, Ordering};

use embassy_executor::{Spawner, raw};

use crate::{arduino, ffi};

// Longest time to stay in delay() before polling again. Wake-ups from SDK
// callbacks (e.g. Wi-Fi got IP) are noticed within this window.
const MAX_IDLE_MS: u64 = 10;

static PENDING: AtomicBool = AtomicBool::new(true);

#[unsafe(export_name = "__pender")]
fn pender(_context: *mut ()) {
    PENDING.store(true, Ordering::Release);
}

static mut EXECUTOR: MaybeUninit<raw::Executor> = MaybeUninit::uninit();

pub fn run(init: impl FnOnce(Spawner)) -> ! {
    let executor: &'static raw::Executor =
        unsafe { (*addr_of_mut!(EXECUTOR)).write(raw::Executor::new(core::ptr::null_mut())) };

    init(executor.spawner());

    loop {
        step(executor);
    }
}

/// Polls the ready tasks once, then, if none was woken meanwhile, sleeps in
/// delay() until the next timer (at most MAX_IDLE_MS).
fn step(executor: &'static raw::Executor) {
    PENDING.store(false, Ordering::Release);
    unsafe { executor.poll() };

    let now = embassy_time_driver::now();
    let next = arduino::next_expiration(now);

    if PENDING.load(Ordering::Acquire) {
        return;
    }

    let idle_ms = (next.saturating_sub(now) / 1000).min(MAX_IDLE_MS);
    unsafe { ffi::delay(idle_ms as u32) };
}

/// Runs a future to completion on a fresh executor, driving the simulator's
/// clock the same way the firmware's run loop does. Host only.
#[cfg(not(target_os = "none"))]
pub fn block_on<T: 'static>(future: impl Future<Output = T> + 'static) -> T {
    use std::cell::RefCell;
    use std::rc::Rc;

    // Guards against a test that would otherwise wait forever.
    const MAX_SIMULATED_US: u64 = 600_000_000;

    let executor: &'static raw::Executor =
        Box::leak(Box::new(raw::Executor::new(core::ptr::null_mut())));

    let output = Rc::new(RefCell::new(None));
    let slot = output.clone();

    // A fresh task slot per call: a finished task can't be respawned while a
    // timer it set (e.g. an unexpired with_deadline) is still queued.
    let task = Box::leak(Box::new(raw::TaskStorage::new()));
    let token = task
        .spawn(|| async move {
            *slot.borrow_mut() = Some(future.await);
        })
        .unwrap();
    executor.spawner().spawn(token);

    loop {
        step(executor);

        if let Some(value) = output.borrow_mut().take() {
            return value;
        }

        assert!(
            embassy_time_driver::now() < MAX_SIMULATED_US,
            "future did not complete within {} simulated seconds",
            MAX_SIMULATED_US / 1_000_000
        );
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    use core::fmt::Write;

    let mut msg = heapless::String::<160>::new();
    let _ = writeln!(msg, "\npanic: {info}");

    crate::system::serial_write(&msg);
    crate::system::deep_sleep(crate::SLEEP_US)
}
