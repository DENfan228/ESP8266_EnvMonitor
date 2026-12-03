//! Functions implemented in `rust_shim.cpp` on top of the Arduino core.

use core::ffi::c_char;

unsafe extern "C" {
    pub fn shim_micros64() -> u64;
    pub fn shim_delay(ms: u32);
    pub fn shim_irq_disable() -> u32;
    pub fn shim_irq_restore(state: u32);
    pub fn shim_serial_write(data: *const u8, len: usize);
    pub fn shim_rtc_read(offset: u32, data: *mut u32, size: usize) -> bool;
    pub fn shim_rtc_write(offset: u32, data: *mut u32, size: usize) -> bool;
    pub fn shim_deep_sleep(us: u64);

    pub fn shim_wifi_init();
    pub fn shim_wifi_begin(ssid: *const c_char, password: *const c_char, channel: i32, bssid: *const u8);
    pub fn shim_wifi_disconnect(wifi_off: bool);
    pub fn shim_wifi_ap_info(channel: *mut u8, bssid: *mut u8);
    pub fn shim_http_get(url: *const c_char) -> i32;
}

pub fn serial_write(s: &str) {
    unsafe { shim_serial_write(s.as_ptr(), s.len()) }
}

pub fn deep_sleep(us: u64) -> ! {
    unsafe { shim_deep_sleep(us) };
    // ESP.deepSleep() does not return, but the compiler cannot know that.
    loop {
        unsafe { shim_delay(1000) };
    }
}
