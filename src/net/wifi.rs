//! Wi-Fi station mode through the NONOS SDK, making the same calls as the
//! Arduino core's `WiFi.mode(WIFI_STA)` and `WiFi.begin()` (with
//! `persistent(false)`, so nothing is written to flash).

use core::cell::Cell;

use critical_section::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer};

use crate::platform::ffi;

/// Channel and BSSID of an access point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessPoint {
    pub channel: u8,
    pub bssid: [u8; 6],
}

static GOT_IP: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static CONNECTED_TO: Mutex<Cell<Option<AccessPoint>>> = Mutex::new(Cell::new(None));

// The SDK switches modes asynchronously; WiFi.mode() waits up to 1 s too.
const MODE_CHANGE_TIMEOUT: Duration = Duration::from_secs(1);

/// Registers the SDK event handler. Call once before `begin`.
pub fn init() {
    unsafe { ffi::wifi_set_event_handler_cb(on_event) };
}

unsafe extern "C" fn on_event(event: *mut ffi::SystemEvent) {
    let event = unsafe { &*event };

    match event.event {
        ffi::EVENT_STAMODE_CONNECTED => {
            let info = unsafe { event.info.connected };
            let ap = AccessPoint {
                channel: info.channel,
                bssid: info.bssid,
            };

            critical_section::with(|cs| CONNECTED_TO.borrow(cs).set(Some(ap)));
        }
        ffi::EVENT_STAMODE_DISCONNECTED => {
            critical_section::with(|cs| CONNECTED_TO.borrow(cs).set(None));
        }
        ffi::EVENT_STAMODE_GOT_IP => GOT_IP.signal(()),
        _ => {}
    }
}

/// Starts connecting in station mode. With `ap`, connects straight to that
/// channel and BSSID instead of scanning. Returns false if the radio
/// couldn't be switched to station mode or the credentials are too long.
pub async fn begin(ssid: &str, password: &str, ap: Option<AccessPoint>) -> bool {
    if ssid.is_empty() || ssid.len() > 32 || password.len() > 64 {
        return false;
    }

    GOT_IP.reset();
    critical_section::with(|cs| CONNECTED_TO.borrow(cs).set(None));

    if !station_mode().await {
        return false;
    }

    let mut config = ffi::StationConfig {
        ssid: [0; 32],
        password: [0; 64],
        bssid_set: 0,
        bssid: [0; 6],
        threshold: ffi::FastScanThreshold {
            rssi: -127,
            authmode: if password.is_empty() {
                ffi::AUTH_OPEN
            } else {
                ffi::AUTH_WPA_PSK
            },
        },
    };

    config.ssid[..ssid.len()].copy_from_slice(ssid.as_bytes());
    config.password[..password.len()].copy_from_slice(password.as_bytes());

    if let Some(ap) = ap {
        config.bssid_set = 1;
        config.bssid = ap.bssid;
    }

    unsafe {
        ffi::ets_isr_mask(1 << ffi::ETS_UART_INUM);
        ffi::wifi_station_set_config_current(&mut config);
        ffi::wifi_station_connect();
        ffi::ets_isr_unmask(1 << ffi::ETS_UART_INUM);

        if let Some(ap) = ap
            && (1..=13).contains(&ap.channel)
        {
            ffi::wifi_set_channel(ap.channel);
        }

        ffi::wifi_station_dhcpc_start();
    }

    true
}

/// Wakes the radio (the Arduino core keeps it in forced sleep after boot)
/// and switches to station mode.
async fn station_mode() -> bool {
    unsafe {
        if ffi::wifi_fpm_get_sleep_type() != ffi::NONE_SLEEP_T {
            ffi::wifi_fpm_do_wakeup();
            ffi::wifi_fpm_close();
        }

        if ffi::wifi_get_opmode() == ffi::STATION_MODE {
            return true;
        }

        if !ffi::wifi_set_opmode_current(ffi::STATION_MODE) {
            return false;
        }
    }

    let deadline = Instant::now() + MODE_CHANGE_TIMEOUT;
    while unsafe { ffi::wifi_get_opmode() } != ffi::STATION_MODE {
        if Instant::now() >= deadline {
            return false;
        }

        Timer::after_millis(10).await;
    }

    true
}

/// Waits until DHCP has given the station an IP address.
pub async fn wait_for_ip() {
    GOT_IP.wait().await;
}

/// The access point the station associated with, if any.
pub fn connected_to() -> Option<AccessPoint> {
    critical_section::with(|cs| CONNECTED_TO.borrow(cs).get())
}

/// Disconnects; with `radio_off`, also switches the radio off.
pub fn disconnect(radio_off: bool) {
    unsafe {
        ffi::wifi_station_disconnect();

        if radio_off {
            ffi::wifi_set_opmode_current(ffi::NULL_MODE);
        }
    }
}
