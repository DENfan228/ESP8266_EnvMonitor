//! The access-point cache kept in RTC memory across deep sleep.

mod common;

use common::*;
use envmonitor::app::wifi_cache::{WifiCache, crc32};

#[test]
fn crc32_matches_standard_check_values() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b"a"), 0xE8B7_BE43);
    assert_eq!(crc32(b""), 0);
}

#[test]
fn cache_fits_whole_rtc_words() {
    assert_eq!(size_of::<WifiCache>() % 4, 0);
}

#[test]
fn cache_round_trips_through_rtc_memory() {
    let _sim = sim();

    WifiCache::new(AP_CHANNEL, AP_BSSID).store();

    let loaded = WifiCache::load().expect("cache should be valid");
    assert_eq!((loaded.channel, loaded.bssid), (AP_CHANNEL, AP_BSSID));
}

#[test]
fn storing_again_replaces_the_previous_cache() {
    let _sim = sim();

    WifiCache::new(1, [0xAA; 6]).store();
    WifiCache::new(11, [0xBB; 6]).store();

    let loaded = WifiCache::load().expect("cache should be valid");
    assert_eq!((loaded.channel, loaded.bssid), (11, [0xBB; 6]));
}

#[test]
fn zeroed_rtc_memory_is_not_a_valid_cache() {
    let _sim = sim();

    assert_eq!(WifiCache::load(), None);
}

#[test]
fn cleared_cache_is_invalid() {
    let _sim = sim();

    WifiCache::new(AP_CHANNEL, AP_BSSID).store();
    WifiCache::clear();

    assert_eq!(WifiCache::load(), None);
}

#[test]
fn corrupted_cache_is_rejected() {
    // Layout: crc (bytes 0-3), channel (4), bssid (5-10), padding (11)
    for (index, field) in [(0, "crc"), (4, "channel"), (5, "first BSSID byte"), (10, "last BSSID byte")] {
        let _sim = sim();

        WifiCache::new(AP_CHANNEL, AP_BSSID).store();
        corrupt_rtc_byte(index);

        assert_eq!(WifiCache::load(), None, "corrupted {field}");
    }
}
