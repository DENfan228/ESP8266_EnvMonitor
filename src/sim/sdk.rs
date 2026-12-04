//! The Arduino core's, the NONOS SDK's and the ROM's C functions that the
//! firmware calls (see `ffi`), on top of the simulated world.

use std::ffi::{c_char, c_int, c_void};
use std::io::Write;

use super::world::{self, Event, RTC_BYTES};
use crate::platform::ffi::{STATION_MODE, StationConfig, WifiEventHandler};

// --- Arduino core ---

#[unsafe(no_mangle)]
pub extern "C" fn micros64() -> u64 {
    world::with(|w| w.now_us)
}

#[unsafe(no_mangle)]
pub extern "C" fn delay(ms: u32) {
    let us = if ms == 0 {
        world::with(|w| w.model.yield_us)
    } else {
        u64::from(ms) * 1000
    };
    world::advance(us);
}

#[unsafe(no_mangle)]
pub extern "C" fn delayMicroseconds(us: u32) {
    world::advance(u64::from(us));
}

#[unsafe(no_mangle)]
pub extern "C" fn uart_init(
    _uart: c_int,
    _baud: c_int,
    _config: c_int,
    _mode: c_int,
    _tx_pin: c_int,
    _rx_size: usize,
    _invert: bool,
) -> *mut c_void {
    // Any non-null handle will do.
    std::ptr::NonNull::<c_void>::dangling().as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn uart_write(_uart: *mut c_void, data: *const c_char, len: usize) -> usize {
    let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) };
    let text = String::from_utf8_lossy(bytes);

    let echo = world::with(|w| {
        w.serial.push_str(&text);
        w.serial_echo
    });

    if echo {
        let _ = std::io::stdout().write_all(bytes);
    }

    len
}

#[unsafe(no_mangle)]
pub extern "C" fn esp_suspend() {
    world::advance(1_000_000);
}

// --- Wi-Fi ---

#[unsafe(no_mangle)]
pub extern "C" fn wifi_fpm_get_sleep_type() -> u32 {
    world::with(|w| u32::from(w.forced_sleep))
}

#[unsafe(no_mangle)]
pub extern "C" fn wifi_fpm_do_wakeup() {}

#[unsafe(no_mangle)]
pub extern "C" fn wifi_fpm_close() {
    world::with(|w| w.forced_sleep = false);
}

#[unsafe(no_mangle)]
pub extern "C" fn wifi_get_opmode() -> u8 {
    world::with(|w| w.opmode)
}

#[unsafe(no_mangle)]
pub extern "C" fn wifi_set_opmode_current(mode: u8) -> bool {
    world::with(|w| {
        w.opmode = mode;
        if mode == 0 {
            w.associated = false;
            w.connected = false;
            w.cancel_wifi_events();
        }
    });

    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wifi_station_set_config_current(config: *mut StationConfig) -> bool {
    let config = unsafe { *config };

    world::with(|w| {
        w.ssid = config.ssid;
        w.target_bssid = (config.bssid_set != 0).then_some(config.bssid);
    });

    true
}

/// Connects after a full scan, or not at all if the configured BSSID isn't
/// the access point's. `wifi_set_channel` can then shorten a targeted attempt.
#[unsafe(no_mangle)]
pub extern "C" fn wifi_station_connect() -> bool {
    world::with(|w| {
        w.begin_count += 1;
        w.last_begin_channel = 0;
        w.associated = false;
        w.connected = false;
        w.cancel_wifi_events();

        let reachable = w.ap_available
            && w.opmode == STATION_MODE
            && w.target_bssid.is_none_or(|bssid| bssid == w.ap_bssid);
        if reachable {
            let delay = w.model.scan_us + w.model.associate_us;
            w.schedule(delay, Event::WifiConnected);
        }
    });

    true
}

/// With a known channel and BSSID the station skips the scan; on the wrong
/// channel it never finds the access point.
#[unsafe(no_mangle)]
pub extern "C" fn wifi_set_channel(channel: u8) -> bool {
    world::with(|w| {
        w.last_begin_channel = channel;

        if w.target_bssid.is_some() && w.wifi_connection_pending() {
            w.cancel_wifi_events();
            if channel == w.ap_channel {
                let delay = w.model.associate_us;
                w.schedule(delay, Event::WifiConnected);
            }
        }
    });

    true
}

#[unsafe(no_mangle)]
pub extern "C" fn wifi_station_dhcpc_start() -> bool {
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn wifi_station_disconnect() -> bool {
    world::with(|w| {
        w.associated = false;
        w.connected = false;
        w.cancel_wifi_events();
    });

    true
}

#[unsafe(no_mangle)]
pub extern "C" fn wifi_set_event_handler_cb(handler: WifiEventHandler) {
    world::with(|w| w.event_handler = Some(handler));
}

// --- RTC memory and deep sleep ---

fn rtc_range(block: u8, size: u16) -> Option<std::ops::Range<usize>> {
    let start = usize::from(block) * 4;
    let end = start + usize::from(size);

    (end <= RTC_BYTES).then_some(start..end)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn system_rtc_mem_read(block: u8, data: *mut c_void, size: u16) -> bool {
    let Some(range) = rtc_range(block, size) else {
        return false;
    };

    let out = unsafe { std::slice::from_raw_parts_mut(data.cast::<u8>(), range.len()) };
    world::with(|w| out.copy_from_slice(&w.rtc[range]));

    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn system_rtc_mem_write(block: u8, data: *const c_void, size: u16) -> bool {
    let Some(range) = rtc_range(block, size) else {
        return false;
    };

    let input = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), range.len()) };
    world::with(|w| w.rtc[range].copy_from_slice(input));

    true
}

#[unsafe(no_mangle)]
pub extern "C" fn system_deep_sleep_set_option(_option: u8) -> bool {
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn system_deep_sleep(us: u64) -> bool {
    world::with(|w| w.deep_sleep_us = Some(us));
    super::deep_sleep_started(us);

    true
}

// --- ROM ---

#[unsafe(no_mangle)]
pub extern "C" fn ets_isr_mask(_mask: u32) {}

#[unsafe(no_mangle)]
pub extern "C" fn ets_isr_unmask(_mask: u32) {}
