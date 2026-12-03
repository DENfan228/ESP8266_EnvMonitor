//! ESP8266 environment monitor: reads a DHT22, shows the values on two OLEDs,
//! sends them to the server over Wi-Fi and goes back to deep sleep.
//!
//! The DHT22 and the OLEDs are driven from Rust (`devices`); Wi-Fi, HTTP and
//! system calls go through `rust_shim.cpp`. Wi-Fi connects concurrently with
//! the DHT22 warm-up.
//!
//! On the ESP8266 the crate is `no_std`. On the host it uses `std` and links
//! against the simulator in sim/ (see build.rs), which is how the tests in
//! tests/ and the benchmark run it.

#![cfg_attr(target_os = "none", no_std)]

mod arduino;
pub mod devices;
mod ffi;
mod gpio;
mod i2c;
mod runtime;

#[cfg(not(target_os = "none"))]
pub mod sim;

#[cfg(not(target_os = "none"))]
pub use runtime::block_on;

use core::ffi::{CStr, c_char};
use core::fmt::Write;

use embassy_futures::join::join;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer, with_deadline};
use heapless::String;

use devices::{Dht22, Display, Displays, Font};

// Wi-Fi and server settings
const SSID: &CStr = c"test_qubik";
const PASSWORD: &CStr = c"12345678";
const SERVER: &str = "http://DENfan.pythonanywhere.com/update";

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
        ffi::serial_write(&line);
    }};
}

static WIFI_GOT_IP: Signal<CriticalSectionRawMutex, ()> = Signal::new();

#[unsafe(no_mangle)]
pub extern "C" fn envmonitor_on_wifi_got_ip() {
    WIFI_GOT_IP.signal(());
}

#[unsafe(no_mangle)]
pub extern "C" fn envmonitor_main() -> ! {
    runtime::run(|spawner| spawner.spawn(app().unwrap()))
}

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
        
        if !unsafe { ffi::shim_rtc_read(0, words.as_mut_ptr(), size_of::<Self>()) } {
            return None;
        }
        
        let cache: Self = unsafe { core::mem::transmute(words) };
        (cache.crc == cache.checksum()).then_some(cache)
    }

    pub fn store(mut self) {
        self.crc = self.checksum();
        
        let mut words: [u32; Self::WORDS] = unsafe { core::mem::transmute(self) };
        unsafe { ffi::shim_rtc_write(0, words.as_mut_ptr(), size_of::<Self>()) };
    }

    /// The access point Wi-Fi is currently connected to.
    pub fn current() -> Self {
        let mut cache = Self::default();
        unsafe { ffi::shim_wifi_ap_info(&mut cache.channel, cache.bssid.as_mut_ptr()) };
        
        cache
    }

    pub fn clear() {
        // crc = 0 does not match the CRC-32 of the zeroed fields
        let mut words = [0u32; Self::WORDS];
        unsafe { ffi::shim_rtc_write(0, words.as_mut_ptr(), size_of::<Self>()) };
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

fn wifi_begin(ap: Option<&WifiCache>) {
    WIFI_GOT_IP.reset();
   
    let (channel, bssid) = match ap {
        Some(ap) => (ap.channel as i32, ap.bssid.as_ptr()),
        None => (0, core::ptr::null()),
    };

    unsafe { ffi::shim_wifi_begin(SSID.as_ptr(), PASSWORD.as_ptr(), channel, bssid) };
}

async fn connect_wifi(start: Instant, cached: bool) -> bool {
    let deadline = start + WIFI_TIMEOUT;

    // If the cached access point does not answer, drop the cache and retry
    // with a full scan within the same timeout.
    if cached {
        if with_deadline(start + WIFI_TIMEOUT / 2, WIFI_GOT_IP.wait()).await.is_ok() {
            println!("WiFi connected in {} ms", start.elapsed().as_millis());
            return true;
        }

        println!("Cached AP failed, rescanning");
        WifiCache::clear();

        unsafe { ffi::shim_wifi_disconnect(false) };
        wifi_begin(None);
    }

    let connected = with_deadline(deadline, WIFI_GOT_IP.wait()).await.is_ok();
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

fn send_reading(t: f32, h: f32) {
    let mut url = String::<128>::new();
    let _ = write!(url, "{SERVER}?t={t:.1}&h={h:.1}");
    println!("Sending request to: {url}");

    if url.push('\0').is_err() {
        println!("URL too long");
        return;
    }
    
    let code = unsafe { ffi::shim_http_get(url.as_ptr() as *const c_char) };
    if code > 0 {
        println!("HTTP Response code: {code}");
    } else {
        println!("Error code: {code}");
    }
}

#[embassy_executor::task]
async fn app() {
    let sleep_us = wake_cycle().await;

    ffi::deep_sleep(sleep_us)
}

/// Everything the device does while awake; returns how long to deep-sleep.
pub async fn wake_cycle() -> u64 {
    let start = Instant::now();

    unsafe { ffi::shim_wifi_init() };

    // Start connecting to Wi-Fi right away so it runs concurrently with
    // the sensor warm-up.
    let cached = WifiCache::load();
    match &cached {
        Some(ap) => println!("Connecting to WiFi (cached channel {})", ap.channel),
        None => println!("Connecting to WiFi (full scan)"),
    }
    
    wifi_begin(cached.as_ref());

    let mut displays = Displays::new();
    let (connected, (t, h)) = join(connect_wifi(start, cached.is_some()), measure(&mut displays)).await;

    if connected {
        WifiCache::current().store();
    }

    if connected && !t.is_nan() && !h.is_nan() {
        send_reading(t, h);
    } else {
        println!("WiFi Connection failed or Sensor Error!");
    }

    unsafe { ffi::shim_wifi_disconnect(true) };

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
