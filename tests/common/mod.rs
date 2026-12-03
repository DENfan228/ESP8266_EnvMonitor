//! Shared helpers for the tests. The crate runs against the simulator in sim/
//! (linked by build.rs) through the real rust_shim.cpp, with a virtual clock,
//! so a whole wake cycle runs in milliseconds. The DHT22 and the OLEDs are
//! modeled at the pin level (src/sim), so their Rust drivers run for real.
//!
//! Default scenario (sim/world.cpp, sim/model.h): access point on channel 6,
//! full scan + association + DHCP takes 3 s, a known channel and BSSID skip
//! the 2 s scan, HTTP takes 0.4 s, the sensor reads 21.5 °C / 48.2 %.

#![allow(dead_code)] // each test file uses a different subset

use std::ffi::{CStr, c_char};
use std::sync::{Mutex, MutexGuard};

use envmonitor::devices::{Display, Font};

pub const AP_CHANNEL: u8 = 6;
pub const AP_BSSID: [u8; 6] = [0x02, 0x00, 0x00, 0x00, 0x00, 0x01];

mod ffi {
    use std::ffi::c_char;

    unsafe extern "C" {
        pub fn sim_reset();
        pub fn sim_set_access_point(available: bool, channel: i32, bssid: *const u8);
        pub fn sim_set_sensor(temperature: f32, humidity: f32);
        pub fn sim_set_http_status(status: i32);
        pub fn sim_set_timing_ms(scan: u32, associate: u32, dhcp: u32, http: u32);
        pub fn sim_now_us() -> u64;
        pub fn sim_wifi_begin_count() -> i32;
        pub fn sim_last_begin_channel() -> i32;
        pub fn sim_radio_on() -> bool;
        pub fn sim_http_request_count() -> i32;
        pub fn sim_last_http_url() -> *const c_char;
        pub fn sim_energy_mas() -> f64;
        pub fn sim_serial_output() -> *const c_char;
        pub fn sim_rtc_memory() -> *mut u8;
    }
}

static SIM: Mutex<()> = Mutex::new(());

/// The simulator and Embassy's statics are global, so tests within a file run
/// one at a time. Holding the guard also starts from a fresh simulated world.
pub fn sim() -> MutexGuard<'static, ()> {
    let guard = SIM.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    unsafe { ffi::sim_reset() };
    envmonitor::sim::reset();

    guard
}

fn c_string(ptr: *const c_char) -> String {
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap().to_owned()
}

// --- Scenario ---

pub fn no_access_point() {
    unsafe { ffi::sim_set_access_point(false, 0, std::ptr::null()) };
}

pub fn sensor(temperature: f32, humidity: f32) {
    unsafe { ffi::sim_set_sensor(temperature, humidity) };
}

pub fn http_status(status: i32) {
    unsafe { ffi::sim_set_http_status(status) };
}

pub fn timing_ms(scan: u32, associate: u32, dhcp: u32, http: u32) {
    unsafe { ffi::sim_set_timing_ms(scan, associate, dhcp, http) };
}

pub fn corrupt_rtc_byte(index: usize) {
    unsafe { *ffi::sim_rtc_memory().add(index) ^= 0xFF };
}

// --- Observations ---

pub fn elapsed_ms() -> u64 {
    let us = unsafe { ffi::sim_now_us() };

    us / 1000
}

pub fn wifi_begin_count() -> i32 {
    unsafe { ffi::sim_wifi_begin_count() }
}

/// Channel passed to the last WiFi.begin() (0 = full scan).
pub fn last_begin_channel() -> i32 {
    unsafe { ffi::sim_last_begin_channel() }
}

pub fn radio_on() -> bool {
    unsafe { ffi::sim_radio_on() }
}

pub fn http_request_count() -> i32 {
    unsafe { ffi::sim_http_request_count() }
}

pub fn last_http_url() -> String {
    c_string(unsafe { ffi::sim_last_http_url() })
}

/// Asserts that a display's memory holds exactly `text` in the large font,
/// as `show_reading` draws it. On failure both frames are printed as ASCII art.
pub fn assert_shows(display: Display, text: &str) {
    assert_shows_in(display, Font::Large, 26, text);
}

pub fn assert_shows_in(display: Display, font: Font, y: i32, text: &str) {
    assert_eq!(
        envmonitor::sim::display_frame(display),
        envmonitor::sim::render(font, y, text),
        "{display:?} display should show {text:?}"
    );
}

/// Whether a display is lit (false in power-save mode).
pub fn display_on(display: Display) -> bool {
    envmonitor::sim::display_on(display)
}

pub fn energy_mas() -> f64 {
    unsafe { ffi::sim_energy_mas() }
}

pub fn serial_output() -> String {
    c_string(unsafe { ffi::sim_serial_output() })
}

/// Runs one wake cycle to completion and returns the requested sleep time.
pub fn run_wake_cycle() -> u64 {
    envmonitor::block_on(envmonitor::wake_cycle())
}
