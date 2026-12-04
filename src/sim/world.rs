//! The simulated world: a virtual clock with an event queue, one Wi-Fi access
//! point, an HTTP server, the DHT22's readings, the OLEDs' power state, RTC
//! memory and a current-draw model for estimating energy use.
//!
//! The lock is never held while calling back into the firmware, so firmware
//! callbacks can call the simulated C functions freely.

use std::collections::HashMap;
use std::ffi::CString;
use std::sync::{Mutex, MutexGuard};

use crate::platform::ffi::{DnsFoundFn, TcpConnectedFn, TcpErrFn, TcpRecvFn, WifiEventHandler};

/// Timing and current-draw model of a NodeMCU v2 with a DHT22 and two SSD1306
/// OLEDs. Estimates from datasheets and typical published measurements, not
/// measurements of this board.
#[derive(Clone, Debug)]
pub struct Model {
    /// Scanning all 2.4 GHz channels for the access point.
    pub scan_us: u64,
    /// Authentication and association once the channel and BSSID are known.
    pub associate_us: u64,
    /// Getting an IP address over DHCP.
    pub dhcp_us: u64,
    /// Resolving the server's name.
    pub dns_us: u64,
    /// TCP handshake with the server.
    pub tcp_connect_us: u64,
    /// From sending the HTTP request to receiving the response.
    pub http_us: u64,
    /// Shortest time delay(0) takes, so idle loops still move the clock.
    pub yield_us: u64,

    /// ESP8266 CPU at 80 MHz with the radio off ("modem sleep"), mA.
    pub cpu_ma: f64,
    /// Added while the radio is on (receiving, plus transmit bursts), mA.
    pub radio_ma: f64,
    /// Added on top of the radio while a TCP connection is open, mA.
    pub http_extra_ma: f64,
    /// One lit SSD1306 showing a line of text, awake or asleep, mA.
    pub oled_ma: f64,
    /// Whole board in deep sleep, excluding the OLEDs, mA. On a NodeMCU the
    /// USB-UART chip, regulator and LED dominate (the ESP8266 needs ~20 µA).
    pub sleep_ma: f64,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            scan_us: 2_000_000,
            associate_us: 300_000,
            dhcp_us: 700_000,
            dns_us: 20_000,
            tcp_connect_us: 80_000,
            http_us: 300_000,
            yield_us: 100,
            cpu_ma: 15.0,
            radio_ma: 55.0,
            http_extra_ma: 15.0,
            oled_ma: 5.0,
            sleep_ma: 10.0,
        }
    }
}

pub(crate) enum Event {
    WifiConnected,
    WifiGotIp,
    DnsFound {
        found: DnsFoundFn,
        arg: usize,
        name: CString,
    },
    TcpConnected {
        pcb: usize,
    },
    TcpResponse {
        pcb: usize,
    },
    TcpRemoteClosed {
        pcb: usize,
    },
}

impl Event {
    fn is_wifi(&self) -> bool {
        matches!(self, Event::WifiConnected | Event::WifiGotIp)
    }
}

struct Scheduled {
    at: u64,
    seq: u64,
    event: Event,
}

#[derive(Default)]
pub(crate) struct Pcb {
    pub arg: usize,
    pub recv: Option<TcpRecvFn>,
    pub err: Option<TcpErrFn>,
    pub connected: Option<TcpConnectedFn>,
    pub request: Vec<u8>,
    pub responded: bool,
}

pub(crate) const RTC_BYTES: usize = 768;
pub(crate) const RTC_USER_OFFSET: usize = 256;
pub(crate) const AP_BSSID: [u8; 6] = [0x02, 0x00, 0x00, 0x00, 0x00, 0x01];
pub(crate) const AP_CHANNEL: u8 = 6;
pub(crate) const SERVER_IP: u32 = u32::from_le_bytes([10, 0, 0, 1]);

pub(crate) struct World {
    pub now_us: u64,
    pub energy_mas: f64,
    pub model: Model,
    pub base_model: Model,

    pub ap_available: bool,
    pub ap_channel: u8,
    pub ap_bssid: [u8; 6],
    pub temperature: f32,
    pub humidity: f32,
    pub http_status: u16,

    pub opmode: u8,
    pub forced_sleep: bool,
    pub ssid: [u8; 32],
    pub target_bssid: Option<[u8; 6]>,
    pub associated: bool,
    pub connected: bool,
    pub begin_count: u32,
    pub last_begin_channel: u8,
    pub event_handler: Option<WifiEventHandler>,

    events: Vec<Scheduled>,
    next_seq: u64,

    pub pcbs: HashMap<usize, Pcb>,
    pub http_requests: u32,
    pub last_url: String,

    pub display_on: [bool; 2],
    pub serial: String,
    pub serial_echo: bool,
    pub rtc: [u8; RTC_BYTES],
    pub deep_sleep_us: Option<u64>,
}

impl World {
    fn new(base_model: Model) -> Self {
        Self {
            now_us: 0,
            energy_mas: 0.0,
            model: base_model.clone(),
            base_model,
            ap_available: true,
            ap_channel: AP_CHANNEL,
            ap_bssid: AP_BSSID,
            temperature: 21.5,
            humidity: 48.2,
            http_status: 200,
            // The Arduino core boots with Wi-Fi off and in forced sleep.
            opmode: 0,
            forced_sleep: true,
            ssid: [0; 32],
            target_bssid: None,
            associated: false,
            connected: false,
            begin_count: 0,
            last_begin_channel: 0,
            event_handler: None,
            events: Vec::new(),
            next_seq: 0,
            pcbs: HashMap::new(),
            http_requests: 0,
            last_url: String::new(),
            // OLEDs keep their power and state through the ESP's deep sleep,
            // so they start the cycle lit unless put into power-save mode.
            display_on: [true, true],
            serial: String::new(),
            serial_echo: false,
            rtc: [0; RTC_BYTES],
            deep_sleep_us: None,
        }
    }

    pub fn radio_on(&self) -> bool {
        self.opmode != 0 && !self.forced_sleep
    }

    fn current_ma(&self) -> f64 {
        let m = &self.model;
        let mut ma = m.cpu_ma;

        if self.radio_on() {
            ma += m.radio_ma;
        }

        if !self.pcbs.is_empty() {
            ma += m.http_extra_ma;
        }

        ma + self.display_on.iter().filter(|&&on| on).count() as f64 * m.oled_ma
    }

    fn move_clock_to(&mut self, at: u64) {
        if at > self.now_us {
            self.energy_mas += self.current_ma() * (at - self.now_us) as f64 / 1e6;
            self.now_us = at;
        }
    }

    pub fn schedule(&mut self, delay_us: u64, event: Event) {
        let seq = self.next_seq;
        self.next_seq += 1;

        self.events.push(Scheduled {
            at: self.now_us + delay_us,
            seq,
            event,
        });
    }

    /// Drops the pending Wi-Fi connection events (a new attempt, a
    /// disconnect or the radio going off).
    pub fn cancel_wifi_events(&mut self) {
        self.events.retain(|scheduled| !scheduled.event.is_wifi());
    }

    pub fn wifi_connection_pending(&self) -> bool {
        self.events
            .iter()
            .any(|scheduled| scheduled.event.is_wifi())
    }

    /// Takes the earliest event due by `target`, moving the clock to it.
    fn pop_due(&mut self, target: u64) -> Option<Event> {
        let index = self
            .events
            .iter()
            .enumerate()
            .filter(|(_, scheduled)| scheduled.at <= target)
            .min_by_key(|(_, scheduled)| (scheduled.at, scheduled.seq))
            .map(|(index, _)| index)?;

        let scheduled = self.events.remove(index);
        self.move_clock_to(scheduled.at);

        Some(scheduled.event)
    }
}

static WORLD: Mutex<Option<World>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<World>> {
    WORLD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn with<R>(f: impl FnOnce(&mut World) -> R) -> R {
    let mut guard = lock();
    let world = guard.get_or_insert_with(|| World::new(Model::default()));

    f(world)
}

/// Starts over with a fresh world, keeping the base model.
pub(crate) fn reset() {
    let mut guard = lock();
    let base_model = guard
        .as_ref()
        .map_or_else(Model::default, |world| world.base_model.clone());

    *guard = Some(World::new(base_model));
}

pub(crate) fn set_base_model(model: Model) {
    with(|world| {
        world.base_model = model.clone();
        world.model = model;
    });
}

/// Moves the clock forward by `us`, firing the events that fall due.
pub(crate) fn advance(us: u64) {
    let target = with(|world| world.now_us + us);

    while let Some(event) = with(|world| world.pop_due(target)) {
        super::dispatch(event);
    }

    with(|world| world.move_clock_to(target));
}
