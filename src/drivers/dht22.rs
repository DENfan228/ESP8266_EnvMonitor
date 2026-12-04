//! DHT22 temperature and humidity sensor on D6, through the dht-sensor crate
//! over an open-drain pin.

use dht_sensor::dht22;

use super::gpio::{D6, Delay, Pin};

/// DHT22 on D6.
pub struct Dht22 {
    pin: Pin,
}

impl Dht22 {
    pub fn new() -> Self {
        Self {
            pin: Pin::open_drain(D6),
        }
    }

    /// Returns (temperature °C, relative humidity %); both NaN if the read
    /// failed (no response or bad checksum).
    pub fn read(&mut self) -> (f32, f32) {
        // The sensor answers with 26-70 µs pulses, so interrupts (Wi-Fi
        // included) are masked for the ~5 ms the read takes.
        let reading = critical_section::with(|_| dht22::blocking::read(&mut Delay, &mut self.pin));

        match reading {
            Ok(reading) => (reading.temperature, reading.relative_humidity),
            Err(_) => (f32::NAN, f32::NAN),
        }
    }
}

impl Default for Dht22 {
    fn default() -> Self {
        Self::new()
    }
}
