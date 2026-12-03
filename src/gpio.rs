//! Open-drain GPIO pins and microsecond delays as `embedded-hal` types, for
//! the DHT22 and the bit-banged I²C buses.
//!
//! On the ESP8266 these call the Arduino core's C functions directly (no shim
//! needed); on the host they drive the device models in `sim`.

use core::convert::Infallible;

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{ErrorType, InputPin, OutputPin};

/// NodeMCU pin names (GPIO numbers).
pub const D1: u8 = 5;
pub const D2: u8 = 4;
pub const D5: u8 = 14;
pub const D6: u8 = 12;
pub const D7: u8 = 13;

#[cfg(target_os = "none")]
mod platform {
    const OUTPUT_OPEN_DRAIN: u8 = 0x03;

    unsafe extern "C" {
        fn pinMode(pin: u8, mode: u8);
        fn digitalWrite(pin: u8, value: u8);
        fn digitalRead(pin: u8) -> i32;
        fn delayMicroseconds(us: u32);
    }

    pub fn set_open_drain(pin: u8) {
        unsafe { pinMode(pin, OUTPUT_OPEN_DRAIN) }
    }

    pub fn write(pin: u8, high: bool) {
        unsafe { digitalWrite(pin, high as u8) }
    }

    pub fn read(pin: u8) -> bool {
        unsafe { digitalRead(pin) != 0 }
    }

    pub fn delay_us(us: u32) {
        unsafe { delayMicroseconds(us) }
    }
}

#[cfg(not(target_os = "none"))]
mod platform {
    pub use crate::sim::pins::{read, set_open_drain, write};

    unsafe extern "C" {
        fn sim_advance_us(us: u64);
    }

    pub fn delay_us(us: u32) {
        unsafe { sim_advance_us(u64::from(us)) }
    }
}

/// An open-drain pin: driving it high releases the line to its pull-up, so
/// both the MCU and the device can pull it low, and reading returns the
/// actual line level.
pub struct Pin(u8);

impl Pin {
    /// Configures the pin as open-drain and releases the line.
    pub fn open_drain(pin: u8) -> Self {
        platform::set_open_drain(pin);
        platform::write(pin, true);

        Self(pin)
    }
}

impl ErrorType for Pin {
    type Error = Infallible;
}

impl OutputPin for Pin {
    fn set_low(&mut self) -> Result<(), Infallible> {
        platform::write(self.0, false);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        platform::write(self.0, true);
        Ok(())
    }
}

impl InputPin for Pin {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(platform::read(self.0))
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(!platform::read(self.0))
    }
}

/// Busy-waiting delay (the CPU stays awake), for protocol timing.
pub struct Delay;

impl DelayNs for Delay {
    fn delay_ns(&mut self, ns: u32) {
        platform::delay_us(ns.div_ceil(1000));
    }

    fn delay_us(&mut self, us: u32) {
        platform::delay_us(us);
    }
}
