//! Embassy's time driver on the Arduino core's `micros64()`, with the timer
//! queue the executor's run loop drains.

use core::{cell::RefCell, task::Waker};

use critical_section::Mutex;
use embassy_time_driver::Driver;
use embassy_time_queue_utils::Queue;

use super::ffi;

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
        unsafe { ffi::micros64() }
    }

    fn schedule_wake(&self, at: u64, waker: &Waker) {
        critical_section::with(|cs| {
            self.queue.borrow_ref_mut(cs).schedule_wake(at, waker);
        });
    }
}
