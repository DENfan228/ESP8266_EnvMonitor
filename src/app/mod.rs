//! What the device does each time it wakes up: connect to Wi-Fi while the
//! sensor warms up, read and show the values, upload them, and go back to
//! deep sleep.

mod connect;
mod measure;
mod upload;
pub mod wifi_cache;

pub use measure::show_reading;

use embassy_futures::join::join;
use embassy_time::Instant;

use crate::config::{DISPLAYS_OFF_DURING_SLEEP, SLEEP_US};
use crate::drivers::Displays;
use crate::net::wifi;
use crate::platform::system;
use connect::connect_wifi;
use measure::measure;
use upload::send_reading;
use wifi_cache::WifiCache;

/// The firmware's only task: one wake cycle, then deep sleep.
#[embassy_executor::task]
pub(crate) async fn task() {
    let sleep_us = wake_cycle().await;

    system::deep_sleep(sleep_us)
}

/// Everything the device does while awake; returns how long to deep-sleep.
pub async fn wake_cycle() -> u64 {
    let start = Instant::now();

    wifi::init();

    // Start connecting to Wi-Fi right away so it runs concurrently with
    // the sensor warm-up.
    let cached = WifiCache::load();
    match &cached {
        Some(ap) => log!("Connecting to WiFi (cached channel {})", ap.channel),
        None => log!("Connecting to WiFi (full scan)"),
    }

    let mut displays = Displays::new();
    let (connected, (t, h)) = join(connect_wifi(start, cached), measure(&mut displays)).await;

    if connected && let Some(ap) = wifi::connected_to() {
        WifiCache::new(ap.channel, ap.bssid).store();
    }

    if connected && !t.is_nan() && !h.is_nan() {
        send_reading(t, h).await;
    } else {
        log!("WiFi Connection failed or Sensor Error!");
    }

    wifi::disconnect(true);

    if DISPLAYS_OFF_DURING_SLEEP {
        displays.power_save(true);
    }

    log!(
        "Awake for {} ms. Going to deep sleep for {} s...",
        start.elapsed().as_millis(),
        SLEEP_US / 1_000_000
    );

    SLEEP_US
}
