//! Serial output, RTC memory and deep sleep, through the Arduino core's and
//! the SDK's C functions.

use core::ffi::c_void;
use core::sync::atomic::{AtomicUsize, Ordering};

use super::ffi;

static UART: AtomicUsize = AtomicUsize::new(0);

/// Sets up UART0 for output at 115200 baud (TX only, on the USB serial).
pub fn serial_init() {
    let uart = unsafe { ffi::uart_init(ffi::UART0, 115_200, ffi::UART_8N1, ffi::UART_TX_ONLY, 1, 0, false) };
    UART.store(uart as usize, Ordering::Relaxed);
}

/// Writes to the serial port; does nothing before `serial_init` (the core's
/// `uart_write` ignores a null UART).
pub fn serial_write(s: &str) {
    let uart = UART.load(Ordering::Relaxed) as *mut c_void;
    unsafe { ffi::uart_write(uart, s.as_ptr().cast(), s.len()) };
}

/// Reads RTC user memory (survives deep sleep), starting `offset` 4-byte
/// blocks into it.
pub fn rtc_read(offset: usize, words: &mut [u32]) -> bool {
    if offset + words.len() > ffi::RTC_USER_BLOCKS {
        return false;
    }

    unsafe {
        ffi::system_rtc_mem_read(ffi::RTC_USER_BLOCK + offset as u8, words.as_mut_ptr().cast(), (words.len() * 4) as u16)
    }
}

pub fn rtc_write(offset: usize, words: &[u32]) -> bool {
    if offset + words.len() > ffi::RTC_USER_BLOCKS {
        return false;
    }

    unsafe {
        ffi::system_rtc_mem_write(ffi::RTC_USER_BLOCK + offset as u8, words.as_ptr().cast(), (words.len() * 4) as u16)
    }
}

/// Deep-sleeps for `us`; the chip resets when it wakes (D0 must be wired to
/// RST), so this never returns.
pub fn deep_sleep(us: u64) -> ! {
    unsafe {
        ffi::system_deep_sleep_set_option(ffi::RF_DEFAULT);
        ffi::system_deep_sleep(us);
    }

    // The SDK starts the sleep once it gets control back.
    loop {
        unsafe { ffi::esp_suspend() };
    }
}
