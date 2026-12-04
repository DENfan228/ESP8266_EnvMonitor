//! Whole wake cycles: Wi-Fi, sensor, displays, upload and the access-point
//! cache, with the timings from the simulator's default scenario.

mod common;

use common::*;
use envmonitor::drivers::Display;
use envmonitor::app::wifi_cache::WifiCache;
use envmonitor::config::{DISPLAYS_OFF_DURING_SLEEP, SLEEP_US};

fn cached_channel() -> Option<u8> {
    WifiCache::load().map(|cache| cache.channel)
}

/// The number in "WiFi connected in N ms" from the serial log.
fn logged_connect_ms() -> Option<u64> {
    let log = serial_output();
    let rest = log.split("WiFi connected in ").nth(1)?;

    rest.split(" ms").next()?.parse().ok()
}

// --- Normal operation ---

#[test]
fn first_wake_scans_uploads_and_caches_the_access_point() {
    let _sim = sim();

    assert_eq!(run_wake_cycle(), SLEEP_US);

    assert_eq!(wifi_begin_count(), 1);
    assert_eq!(last_begin_channel(), 0, "full scan");
    assert_eq!(http_request_count(), 1);
    assert_eq!(last_http_url(), "http://DENfan.pythonanywhere.com/update?t=21.5&h=48.2");
    assert_shows(Display::Temperature, "T: 21.5 C");
    assert_shows(Display::Humidity, "H: 48.2 %");

    let cache = WifiCache::load().expect("access point should be cached");
    assert_eq!((cache.channel, cache.bssid), (AP_CHANNEL, AP_BSSID));
}

#[test]
fn wifi_connects_while_the_sensor_warms_up() {
    let _sim = sim();

    run_wake_cycle();

    // Sequentially this would take 2 s warm-up + 3 s connect + 0.4 s HTTP.
    // Overlapped: connected at ~3 s, uploaded by ~3.4 s.
    let ms = elapsed_ms();
    assert!((3_000..3_500).contains(&ms), "awake for {ms} ms");
}

#[test]
fn cached_access_point_skips_the_scan() {
    let _sim = sim();
    WifiCache::new(AP_CHANNEL, AP_BSSID).store();

    run_wake_cycle();

    assert_eq!(wifi_begin_count(), 1);
    assert_eq!(last_begin_channel(), i32::from(AP_CHANNEL));
    assert_eq!(http_request_count(), 1);

    // Connected at ~1 s, so the 2 s sensor warm-up is now the bottleneck.
    let ms = elapsed_ms();
    assert!((2_000..2_700).contains(&ms), "awake for {ms} ms");
}

#[test]
fn second_wake_reuses_the_access_point_cached_by_the_first() {
    let _sim = sim();

    run_wake_cycle();
    let first_wake_ms = elapsed_ms();
    let first_wake_mas = energy_mas();

    // RTC memory survives deep sleep; everything else starts over.
    let rtc = WifiCache::load().expect("first wake should cache the access point");
    drop(_sim);
    let _sim = sim();
    rtc.store();

    run_wake_cycle();

    assert_eq!(last_begin_channel(), i32::from(AP_CHANNEL));
    assert!(elapsed_ms() < first_wake_ms, "{} ms vs {first_wake_ms} ms", elapsed_ms());
    assert!(energy_mas() < first_wake_mas, "{} mAs vs {first_wake_mas} mAs", energy_mas());
}

#[test]
fn log_reports_when_wifi_actually_connected() {
    let _sim = sim();
    WifiCache::new(AP_CHANNEL, AP_BSSID).store();

    run_wake_cycle();

    // Association + DHCP take 1 s; the sensor finishes later, at ~2.1 s.
    let ms = logged_connect_ms().expect("connect time should be logged");
    assert!((1_000..1_100).contains(&ms), "logged {ms} ms");
}

#[test]
fn radio_is_off_before_sleeping() {
    let _sim = sim();

    run_wake_cycle();

    assert!(!radio_on());
}

/// Whether the OLEDs should be lit during deep sleep, per the build option.
fn lit_during_sleep() -> bool {
    !DISPLAYS_OFF_DURING_SLEEP
}

#[test]
fn displays_during_sleep_follow_the_setting() {
    let _sim = sim();

    run_wake_cycle();

    assert_eq!(display_on(Display::Temperature), lit_during_sleep());
    assert_eq!(display_on(Display::Humidity), lit_during_sleep());
    assert_shows(Display::Temperature, "T: 21.5 C"); // still in display memory
}

#[test]
fn displays_during_sleep_follow_the_setting_even_without_network() {
    let _sim = sim();
    no_access_point();

    run_wake_cycle();

    assert_eq!(display_on(Display::Temperature), lit_during_sleep());
    assert_eq!(display_on(Display::Humidity), lit_during_sleep());
}

#[test]
fn negative_temperature_is_uploaded_with_its_sign() {
    let _sim = sim();
    sensor(-7.5, 81.0);

    run_wake_cycle();

    assert_eq!(last_http_url(), "http://DENfan.pythonanywhere.com/update?t=-7.5&h=81.0");
}

// --- Failures ---

#[test]
fn stale_cache_falls_back_to_a_full_scan() {
    let _sim = sim();
    WifiCache::new(11, AP_BSSID).store(); // the access point moved to channel 6

    run_wake_cycle();

    assert_eq!(wifi_begin_count(), 2);
    assert_eq!(last_begin_channel(), 0, "retried with a scan");
    assert_eq!(http_request_count(), 1);
    assert_eq!(cached_channel(), Some(AP_CHANNEL), "cache updated");
    assert!(serial_output().contains("Cached AP failed, rescanning"));

    // The cached attempt gives up at 5 s, then the scan connects 3 s later.
    let ms = elapsed_ms();
    assert!((8_000..8_600).contains(&ms), "awake for {ms} ms");
}

#[test]
fn cache_for_a_different_access_point_falls_back_to_a_full_scan() {
    let _sim = sim();
    WifiCache::new(AP_CHANNEL, [0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x01]).store();

    run_wake_cycle();

    assert_eq!(wifi_begin_count(), 2);
    assert_eq!(WifiCache::load().map(|c| c.bssid), Some(AP_BSSID));
}

#[test]
fn no_network_gives_up_after_the_timeout() {
    let _sim = sim();
    no_access_point();

    assert_eq!(run_wake_cycle(), SLEEP_US);

    assert_eq!(http_request_count(), 0);
    assert_eq!(WifiCache::load(), None);
    assert!(!radio_on());
    assert!(serial_output().contains("WiFi Connection failed or Sensor Error!"));

    let ms = elapsed_ms();
    assert!((10_000..10_100).contains(&ms), "awake for {ms} ms");
}

#[test]
fn stale_cache_and_no_network_still_give_up_after_the_timeout() {
    let _sim = sim();
    WifiCache::new(AP_CHANNEL, AP_BSSID).store();
    no_access_point();

    run_wake_cycle();

    assert_eq!(wifi_begin_count(), 2, "cached attempt, then a scan");
    assert_eq!(WifiCache::load(), None, "stale cache is dropped");
    assert_eq!(http_request_count(), 0);

    let ms = elapsed_ms();
    assert!((10_000..10_100).contains(&ms), "awake for {ms} ms");
}

#[test]
fn connection_slower_than_the_timeout_is_abandoned() {
    let _sim = sim();
    timing_ms(2_000, 300, 9_000, 400); // DHCP server is very slow

    run_wake_cycle();

    assert_eq!(http_request_count(), 0);
    assert_eq!(WifiCache::load(), None);

    let ms = elapsed_ms();
    assert!((10_000..10_100).contains(&ms), "awake for {ms} ms");
}

#[test]
fn connection_just_inside_the_timeout_still_uploads() {
    let _sim = sim();
    timing_ms(2_000, 300, 7_500, 400); // connected at 9.8 s

    run_wake_cycle();

    assert_eq!(http_request_count(), 1);
    assert_eq!(cached_channel(), Some(AP_CHANNEL));
}

#[test]
fn failed_sensor_read_is_not_uploaded() {
    let _sim = sim();
    sensor(f32::NAN, f32::NAN);

    assert_eq!(run_wake_cycle(), SLEEP_US);

    assert_eq!(http_request_count(), 0);
    assert_shows(Display::Temperature, "T: -- C");
    assert_shows(Display::Humidity, "H: -- %");
    assert_eq!(cached_channel(), Some(AP_CHANNEL), "Wi-Fi still connected and cached");
}

#[test]
fn server_error_still_caches_the_access_point_and_sleeps() {
    let _sim = sim();
    http_status(500);

    assert_eq!(run_wake_cycle(), SLEEP_US);

    assert_eq!(http_request_count(), 1);
    assert_eq!(cached_channel(), Some(AP_CHANNEL));
    assert!(serial_output().contains("HTTP Response code: 500"));
}
