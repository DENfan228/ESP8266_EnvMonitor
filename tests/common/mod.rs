//! Shared helpers for the tests. The firmware runs unchanged against the
//! simulator in src/sim, which provides the C functions it calls (Arduino
//! core, NONOS SDK, lwIP) with a virtual clock, so a whole wake cycle runs in
//! milliseconds. The DHT22 and the OLEDs are modeled at the pin level, so
//! their drivers run for real.
//!
//! Default scenario (src/sim/world.rs): access point on channel 6; scanning,
//! association and DHCP take 3 s together, and a known channel and BSSID skip
//! the 2 s scan; the HTTP request takes 0.4 s; the sensor reads 21.5 °C and
//! 48.2 %.

#![allow(dead_code)] // each test file uses a different subset

use std::sync::{Mutex, MutexGuard};

use envmonitor::drivers::{Display, Font};
use envmonitor::sim;

pub const AP_CHANNEL: u8 = 6;
pub const AP_BSSID: [u8; 6] = [0x02, 0x00, 0x00, 0x00, 0x00, 0x01];

static SIM: Mutex<()> = Mutex::new(());

/// The simulator and Embassy's statics are global, so tests within a file run
/// one at a time. Holding the guard also starts from a fresh simulated world.
pub fn sim() -> MutexGuard<'static, ()> {
    let guard = SIM.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    sim::reset();

    guard
}

// --- Scenario ---

pub fn no_access_point() {
    sim::set_access_point(false, 0, [0; 6]);
}

pub fn sensor(temperature: f32, humidity: f32) {
    sim::set_sensor(temperature, humidity);
}

/// Modules without pull-up resistors: only the ESP8266's internal pull-ups
/// hold the lines high.
pub fn no_external_pullups() {
    sim::set_external_pullups(false);
}

pub fn http_status(status: u16) {
    sim::set_http_status(status);
}

/// Wi-Fi and HTTP timings in ms; `http` is the whole request (DNS, TCP
/// handshake and response).
pub fn timing_ms(scan: u64, associate: u64, dhcp: u64, http: u64) {
    sim::configure_model(|m| {
        m.scan_us = scan * 1000;
        m.associate_us = associate * 1000;
        m.dhcp_us = dhcp * 1000;
        m.http_us = (http * 1000).saturating_sub(m.dns_us + m.tcp_connect_us);
    });
}

/// Flips a byte of RTC user memory (the Wi-Fi cache lives at its start).
pub fn corrupt_rtc_byte(index: usize) {
    sim::corrupt_rtc_user_byte(index);
}

// --- Observations ---

pub fn elapsed_ms() -> u64 {
    sim::now_us() / 1000
}

pub fn wifi_begin_count() -> u32 {
    sim::wifi_begin_count()
}

/// Channel set for the last connection attempt (0 = full scan).
pub fn last_begin_channel() -> i32 {
    i32::from(sim::last_begin_channel())
}

/// How many times the firmware drove an open-drain line high.
pub fn drive_conflicts() -> u32 {
    sim::drive_conflicts()
}

pub fn radio_on() -> bool {
    sim::radio_on()
}

pub fn http_request_count() -> u32 {
    sim::http_request_count()
}

pub fn last_http_url() -> String {
    sim::last_http_url()
}

/// Asserts that a display's memory holds exactly `text` in the large font,
/// as `show_reading` draws it. On failure both frames are printed as ASCII art.
pub fn assert_shows(display: Display, text: &str) {
    assert_shows_in(display, Font::Large, 26, text);
}

pub fn assert_shows_in(display: Display, font: Font, y: i32, text: &str) {
    assert_eq!(sim::display_frame(display), sim::render(font, y, text), "{display:?} display should show {text:?}");
}

/// Whether a display is lit (false in power-save mode).
pub fn display_on(display: Display) -> bool {
    sim::display_on(display)
}

pub fn energy_mas() -> f64 {
    sim::energy_mas()
}

pub fn serial_output() -> String {
    sim::serial_output()
}

/// Runs one wake cycle to completion and returns the requested sleep time.
pub fn run_wake_cycle() -> u64 {
    envmonitor::block_on(envmonitor::app::wake_cycle())
}
