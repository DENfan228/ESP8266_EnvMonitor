//! ESP8266 environment monitor: reads a DHT22, shows the values on two OLEDs,
//! sends them to the server over Wi-Fi and goes back to deep sleep.
//!
//! Everything is Rust: the drivers (`devices`), Wi-Fi (`wifi`, on the NONOS
//! SDK) and HTTP (`http`, on lwIP) call the Arduino core's and the SDK's C
//! APIs directly. Wi-Fi connects concurrently with the DHT22 warm-up.
//!
//! On the ESP8266 the crate is `no_std` and the Arduino core calls `setup()`.
//! On the host it uses `std`, and `sim` provides the same C functions as a
//! simulator, which is how the tests in tests/ and the benchmark run it.

#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", feature(asm_experimental_arch))]

mod arduino;
pub mod devices;
mod ffi;
mod gpio;
mod http;
mod i2c;
mod runtime;
mod system;
mod wifi;

#[cfg(not(target_os = "none"))]
pub mod sim;

#[cfg(not(target_os = "none"))]
pub use runtime::block_on;

use core::fmt::Write;

use embassy_futures::join::join;
use embassy_time::{Duration, Instant, Timer, with_deadline};
use heapless::String;

use devices::{Dht22, Display, Displays, Font};
use wifi::AccessPoint;

// Wi-Fi and server settings
const SSID: &str = "test_qubik";
const PASSWORD: &str = "12345678";
const SERVER_HOST: &str = "DENfan.pythonanywhere.com";
const SERVER_PATH: &str = "/update";

/// Deep sleep duration between measurements (µs).
pub const SLEEP_US: u64 = 30_000_000;
/// Maximum time to wait for the Wi-Fi connection.
pub const WIFI_TIMEOUT: Duration = Duration::from_secs(10);
/// Turn the OLEDs off (power-save mode) while the ESP sleeps. Lit, they keep
/// drawing current through deep sleep; off, the reading is only visible while
/// the device is awake.
pub const DISPLAYS_OFF_DURING_SLEEP: bool = true;

macro_rules! println {
    ($($arg:tt)*) => {{
        let mut line = String::<160>::new();
        let _ = writeln!(line, $($arg)*);
        system::serial_write(&line);
    }};
}

/// Arduino entry point, called once after boot. Never returns: the wake
/// cycle ends in deep sleep, which resets the chip.
#[unsafe(no_mangle)]
pub extern "C" fn setup() {
    system::serial_init();
    system::serial_write("\n");

    runtime::run(|spawner| spawner.spawn(app().unwrap()))
}

/// Arduino's main loop, never reached.
#[unsafe(export_name = "loop")]
pub extern "C" fn arduino_loop() {}

/// Access point cached in RTC memory (survives deep sleep). Knowing the
/// channel and BSSID lets the ESP connect without scanning.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WifiCache {
    crc: u32,
    pub channel: u8,
    pub bssid: [u8; 6],
    padding: u8, // size must be a multiple of 4 bytes
}

impl WifiCache {
    const WORDS: usize = size_of::<Self>() / 4;

    pub fn new(channel: u8, bssid: [u8; 6]) -> Self {
        Self { channel, bssid, ..Self::default() }
    }

    /// Reads the cache from RTC memory; `None` if it is missing or corrupted.
    pub fn load() -> Option<Self> {
        let mut words = [0u32; Self::WORDS];

        if !system::rtc_read(0, &mut words) {
            return None;
        }

        let cache: Self = unsafe { core::mem::transmute(words) };
        (cache.crc == cache.checksum()).then_some(cache)
    }

    pub fn store(mut self) {
        self.crc = self.checksum();

        let words: [u32; Self::WORDS] = unsafe { core::mem::transmute(self) };
        system::rtc_write(0, &words);
    }

    pub fn clear() {
        // crc = 0 does not match the CRC-32 of the zeroed fields
        system::rtc_write(0, &[0u32; Self::WORDS]);
    }

    fn access_point(&self) -> AccessPoint {
        AccessPoint { channel: self.channel, bssid: self.bssid }
    }

    fn checksum(&self) -> u32 {
        let mut data = [self.channel, 0, 0, 0, 0, 0, 0];

        data[1..].copy_from_slice(&self.bssid);
        crc32(&data)
    }
}

/// Standard CRC-32 (IEEE 802.3).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;

    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }

    !crc
}

async fn connect_wifi(start: Instant, cached: Option<WifiCache>) -> bool {
    let deadline = start + WIFI_TIMEOUT;

    if !wifi::begin(SSID, PASSWORD, cached.map(|cache| cache.access_point())).await {
        println!("WiFi couldn't start");
        return false;
    }

    // If the cached access point does not answer, drop the cache and retry
    // with a full scan within the same timeout.
    if cached.is_some() {
        if with_deadline(start + WIFI_TIMEOUT / 2, wifi::wait_for_ip()).await.is_ok() {
            println!("WiFi connected in {} ms", start.elapsed().as_millis());
            return true;
        }

        println!("Cached AP failed, rescanning");
        WifiCache::clear();

        wifi::disconnect(false);
        wifi::begin(SSID, PASSWORD, None).await;
    }

    let connected = with_deadline(deadline, wifi::wait_for_ip()).await.is_ok();
    if connected {
        println!("WiFi connected in {} ms", start.elapsed().as_millis());
    }

    connected
}

async fn measure(displays: &mut Displays) -> (f32, f32) {
    // Give the sensor time to take a reading; the timer starts now, so drawing
    // the status below overlaps with it.
    let warm_up = Timer::after_secs(2);
    let mut dht = Dht22::new();

    // Initial status on the displays
    displays.show(Display::Temperature, Font::Small, 18, "Connecting WiFi...");
    displays.show(Display::Humidity, Font::Small, 18, "Reading DHT22...");

    warm_up.await;

    let (t, h) = dht.read();

    show_reading(displays, t, h);

    (t, h)
}

/// Shows the reading on both displays.
pub fn show_reading(displays: &mut Displays, t: f32, h: f32) {
    let mut text = String::<16>::new();

    if t.is_nan() {
        let _ = write!(text, "T: -- C");
    } else {
        let _ = write!(text, "T: {t:.1} C");
    }

    displays.show(Display::Temperature, Font::Large, 26, &text);

    text.clear();

    if h.is_nan() {
        let _ = write!(text, "H: -- %");
    } else {
        let _ = write!(text, "H: {h:.1} %");
    }

    displays.show(Display::Humidity, Font::Large, 26, &text);
}

async fn send_reading(t: f32, h: f32) {
    let mut path = String::<64>::new();
    let _ = write!(path, "{SERVER_PATH}?t={t:.1}&h={h:.1}");
    println!("Sending request to: http://{SERVER_HOST}{path}");

    match http::get(SERVER_HOST, &path).await {
        Ok(status) => println!("HTTP Response code: {status}"),
        Err(error) => println!("HTTP request failed: {error:?}"),
    }
}

#[embassy_executor::task]
async fn app() {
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
        Some(ap) => println!("Connecting to WiFi (cached channel {})", ap.channel),
        None => println!("Connecting to WiFi (full scan)"),
    }

    let mut displays = Displays::new();
    let (connected, (t, h)) = join(connect_wifi(start, cached), measure(&mut displays)).await;

    if connected && let Some(ap) = wifi::connected_to() {
        WifiCache::new(ap.channel, ap.bssid).store();
    }

    if connected && !t.is_nan() && !h.is_nan() {
        send_reading(t, h).await;
    } else {
        println!("WiFi Connection failed or Sensor Error!");
    }

    wifi::disconnect(true);

    if DISPLAYS_OFF_DURING_SLEEP {
        displays.power_save(true);
    }

    println!(
        "Awake for {} ms. Going to deep sleep for {} s...",
        start.elapsed().as_millis(),
        SLEEP_US / 1_000_000
    );

    SLEEP_US
}
