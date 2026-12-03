//! Platform traits implemented on top of the Arduino core (through the shim):
//! critical sections for `critical-section`, and the time driver for
//! `embassy-time`.

use core::{cell::RefCell, task::Waker};

use critical_section::{Mutex, RawRestoreState};
use embassy_time_driver::Driver;
use embassy_time_queue_utils::Queue;

use crate::ffi;

// The lx106 core has no compare-and-swap, so the target spec disables CAS and
// Embassy falls back to critical sections, implemented here by masking
// interrupts.
struct InterruptCriticalSection;
critical_section::set_impl!(InterruptCriticalSection);

unsafe impl critical_section::Impl for InterruptCriticalSection {
    unsafe fn acquire() -> RawRestoreState {
        unsafe { ffi::shim_irq_disable() }
    }

    unsafe fn release(state: RawRestoreState) {
        unsafe { ffi::shim_irq_restore(state) }
    }
}

embassy_time_driver::time_driver_impl!(static DRIVER: TimeDriver = TimeDriver {
    queue: Mutex::new(RefCell::new(Queue::new())),
});

/// Wakes expired timers and returns the next deadline (u64::MAX if none).
pub(crate) fn next_expiration(now: u64) -> u64 {
    critical_section::with(|cs| DRIVER.queue.borrow_ref_mut(cs).next_expiration(now))
}

struct TimeDriver {
    queue: Mutex<RefCell<Queue>>,
}

impl Driver for TimeDriver {
    fn now(&self) -> u64 {
        unsafe { ffi::shim_micros64() }
    }

    fn schedule_wake(&self, at: u64, waker: &Waker) {
        critical_section::with(|cs| {
            self.queue.borrow_ref_mut(cs).schedule_wake(at, waker);
        });
    }
}
