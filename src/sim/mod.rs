//! Host-only simulator. It defines the C functions the firmware calls (`ffi`:
//! the Arduino core, the NONOS SDK, lwIP) on top of a simulated world with a
//! virtual clock, so the firmware runs unchanged on the host: the same Rust
//! code, the same FFI calls, the same callbacks. The DHT22 and the OLEDs (with
//! their I²C bus) are modeled at the pin level, so their drivers run for real.
//!
//! The functions below configure a scenario and observe the result; the tests
//! in tests/ and the benchmark (sim/main.rs) use them.

mod dht22;
mod frame;
mod lwip;
mod pins;
mod sdk;
mod ssd1306;
mod world;

use std::sync::Mutex;

pub use frame::Frame;
pub use world::Model;

use crate::drivers::display::{Display, Font, draw_text};
use crate::platform::ffi::{
    EVENT_STAMODE_CONNECTED, EVENT_STAMODE_GOT_IP, EventInfo, StaModeConnected, SystemEvent,
    WifiEventHandler,
};
use world::{Event, RTC_USER_OFFSET};

/// Fires a due event: calls the firmware's callback for it.
fn dispatch(event: Event) {
    match event {
        Event::WifiConnected => {
            let (handler, ssid, bssid, channel) = world::with(|w| {
                w.associated = true;
                let dhcp_us = w.model.dhcp_us;
                w.schedule(dhcp_us, Event::WifiGotIp);
                (w.event_handler, w.ssid, w.ap_bssid, w.ap_channel)
            });

            let ssid_len = ssid.iter().position(|&b| b == 0).unwrap_or(ssid.len()) as u8;
            let connected = StaModeConnected {
                ssid,
                ssid_len,
                bssid,
                channel,
            };

            wifi_event(
                handler,
                SystemEvent {
                    event: EVENT_STAMODE_CONNECTED,
                    info: EventInfo { connected },
                },
            );
        }
        Event::WifiGotIp => {
            let handler = world::with(|w| {
                w.connected = true;
                w.event_handler
            });

            wifi_event(
                handler,
                SystemEvent {
                    event: EVENT_STAMODE_GOT_IP,
                    info: EventInfo { _size: [0; 10] },
                },
            );
        }
        Event::DnsFound { found, arg, name } => lwip::dns_found(found, arg, &name),
        Event::TcpConnected { pcb } => lwip::tcp_connected(pcb),
        Event::TcpResponse { pcb } => {
            let status = world::with(|w| w.http_status);

            lwip::tcp_deliver(pcb, Some(lwip::response(status)));
            // The server closes right after answering.
            world::with(|w| w.schedule(0, Event::TcpRemoteClosed { pcb }));
        }
        Event::TcpRemoteClosed { pcb } => lwip::tcp_deliver(pcb, None),
    }
}

fn wifi_event(handler: Option<WifiEventHandler>, mut event: SystemEvent) {
    if let Some(handler) = handler {
        unsafe { handler(&mut event) };
    }
}

type DeepSleepHook = Box<dyn Fn(u64) + Send>;

static ON_DEEP_SLEEP: Mutex<Option<DeepSleepHook>> = Mutex::new(None);

fn deep_sleep_started(us: u64) {
    let hook = ON_DEEP_SLEEP
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    if let Some(hook) = hook.as_ref() {
        hook(us);
    }
}

// --- Scenario ---

/// Starts over: fresh world (clock, energy, radio, RTC memory, recorded
/// calls), default scenario, and the device models' state.
pub fn reset() {
    world::reset();
    pins::reset();
}

/// The model `reset` restores; `configure_model` changes last until then.
pub fn set_base_model(model: Model) {
    world::set_base_model(model);
}

pub fn model() -> Model {
    world::with(|w| w.model.clone())
}

pub fn configure_model(f: impl FnOnce(&mut Model)) {
    world::with(|w| f(&mut w.model));
}

/// The access point the firmware connects to (default: available, channel
/// 6, BSSID 02:00:00:00:00:01). Not available = no network in range.
pub fn set_access_point(available: bool, channel: u8, bssid: [u8; 6]) {
    world::with(|w| {
        w.ap_available = available;
        w.ap_channel = channel;
        w.ap_bssid = bssid;
    });
}

/// What the DHT22 measures (default 21.5 °C, 48.2 %). NaN makes the sensor
/// not answer at all.
pub fn set_sensor(temperature: f32, humidity: f32) {
    world::with(|w| {
        w.temperature = temperature;
        w.humidity = humidity;
    });
}

/// Status code the server answers with (default 200).
pub fn set_http_status(status: u16) {
    world::with(|w| w.http_status = status);
}

/// Whether the DHT22 and OLED modules have pull-up resistors on their lines
/// (default: yes, as most modules do). Without them only the ESP8266's
/// internal pull-ups can pull a released line high.
pub fn set_external_pullups(present: bool) {
    pins::set_external_pullups(present);
}

/// Echo the firmware's serial output to stdout.
pub fn set_serial_echo(echo: bool) {
    world::with(|w| w.serial_echo = echo);
}

/// Called with the sleep duration when the firmware enters deep sleep.
pub fn on_deep_sleep(hook: impl Fn(u64) + Send + 'static) {
    *ON_DEEP_SLEEP
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Box::new(hook));
}

// --- RTC memory ---

/// The 512 bytes of RTC user memory (what survives deep sleep).
pub fn rtc_user_memory() -> Vec<u8> {
    world::with(|w| w.rtc[RTC_USER_OFFSET..].to_vec())
}

pub fn set_rtc_user_memory(bytes: &[u8]) {
    world::with(|w| {
        let user = &mut w.rtc[RTC_USER_OFFSET..];
        let len = bytes.len().min(user.len());
        user[..len].copy_from_slice(&bytes[..len]);
    });
}

pub fn corrupt_rtc_user_byte(index: usize) {
    world::with(|w| w.rtc[RTC_USER_OFFSET + index] ^= 0xFF);
}

// --- Observations ---

pub fn now_us() -> u64 {
    world::with(|w| w.now_us)
}

/// Energy used since the last reset, in mA·s.
pub fn energy_mas() -> f64 {
    world::with(|w| w.energy_mas)
}

/// How many times the firmware started a Wi-Fi connection.
pub fn wifi_begin_count() -> u32 {
    world::with(|w| w.begin_count)
}

/// Channel set for the last connection attempt (0 = full scan).
pub fn last_begin_channel() -> u8 {
    world::with(|w| w.last_begin_channel)
}

pub fn radio_on() -> bool {
    world::with(|w| w.radio_on())
}

pub fn http_request_count() -> u32 {
    world::with(|w| w.http_requests)
}

/// URL of the last HTTP request ("" if none).
pub fn last_http_url() -> String {
    world::with(|w| w.last_url.clone())
}

/// Open TCP connections (the firmware should have closed them all).
pub fn open_connections() -> usize {
    world::with(|w| w.pcbs.len())
}

/// Everything the firmware wrote to the serial port since the last reset.
pub fn serial_output() -> String {
    world::with(|w| w.serial.clone())
}

/// How many times the firmware drove an open-drain line (DHT22 data, I²C)
/// high instead of releasing it. On the board that shorts the line whenever
/// the device pulls it low.
pub fn drive_conflicts() -> u32 {
    pins::drive_conflicts()
}

/// What a display's controller currently holds in its memory.
pub fn display_frame(display: Display) -> Frame {
    pins::display_frame(display as usize)
}

/// Whether a display is lit (false in power-save mode).
pub fn display_on(display: Display) -> bool {
    world::with(|w| w.display_on[display as usize])
}

pub fn displays_on() -> usize {
    world::with(|w| w.display_on.iter().filter(|&&on| on).count())
}

/// The frame a display should hold after `Displays::show(_, font, y, text)`.
pub fn render(font: Font, y: i32, text: &str) -> Frame {
    let mut frame = Frame::default();
    draw_text(&mut frame, font, y, text);

    frame
}
