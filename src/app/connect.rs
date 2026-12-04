//! Connecting to Wi-Fi, straight to the cached access point when there is
//! one, with a full scan as the fallback.

use embassy_time::{Instant, with_deadline};

use super::wifi_cache::WifiCache;
use crate::config::{PASSWORD, SSID, WIFI_TIMEOUT};
use crate::net::wifi;

/// Connects and waits for an IP address, giving up `WIFI_TIMEOUT` after
/// `start`. Returns whether the station got an address.
pub(super) async fn connect_wifi(start: Instant, cached: Option<WifiCache>) -> bool {
    let deadline = start + WIFI_TIMEOUT;

    if !wifi::begin(SSID, PASSWORD, cached.map(|cache| cache.access_point())).await {
        log!("WiFi couldn't start");
        return false;
    }

    // If the cached access point does not answer, drop the cache and retry
    // with a full scan within the same timeout.
    if cached.is_some() {
        if with_deadline(start + WIFI_TIMEOUT / 2, wifi::wait_for_ip()).await.is_ok() {
            log!("WiFi connected in {} ms", start.elapsed().as_millis());
            return true;
        }

        log!("Cached AP failed, rescanning");
        WifiCache::clear();

        wifi::disconnect(false);
        wifi::begin(SSID, PASSWORD, None).await;
    }

    let connected = with_deadline(deadline, wifi::wait_for_ip()).await.is_ok();
    if connected {
        log!("WiFi connected in {} ms", start.elapsed().as_millis());
    }

    connected
}
