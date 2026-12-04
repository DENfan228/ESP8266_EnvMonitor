//! Open-drain GPIO pins and microsecond delays as `embedded-hal` types, for
//! the DHT22 and the bit-banged I²C buses.
//!
//! They call the Arduino core's C pin functions, which the host simulator
//! (`sim`) also provides.

use core::convert::Infallible;

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{ErrorType, InputPin, OutputPin};

/// NodeMCU pin names (GPIO numbers).
pub const D1: u8 = 5;
pub const D2: u8 = 4;
pub const D5: u8 = 14;
pub const D6: u8 = 12;
pub const D7: u8 = 13;

mod platform {
    use crate::platform::ffi;

    /// Lets go of the line, with the pin's internal pull-up on.
    pub fn release(pin: u8) {
        unsafe { ffi::pinMode(pin, ffi::INPUT_PULLUP) }
    }

    /// Pulls the line low. The latch is set low before the output turns on,
    /// so the pin never drives the line high.
    pub fn pull_low(pin: u8) {
        unsafe {
            ffi::digitalWrite(pin, ffi::LOW);
            ffi::pinMode(pin, ffi::OUTPUT);
        }
    }

    pub fn read(pin: u8) -> bool {
        unsafe { ffi::digitalRead(pin) != 0 }
    }

    pub fn delay_us(us: u32) {
        unsafe { ffi::delayMicroseconds(us) }
    }
}

/// An open-drain pin: driving it high releases the line to its pull-up, so
/// both the MCU and the device can pull it low, and reading returns the
/// actual line level.
///
/// Like the original firmware's libraries (Adafruit DHT, U8g2's software
/// I²C), it switches between an input with the internal pull-up (high) and
/// an output driving low, rather than using the `OUTPUT_OPEN_DRAIN` mode,
/// which turns the internal pull-up off. So modules without pull-up
/// resistors keep working as they did with the original firmware.
pub struct Pin(u8);

impl Pin {
    /// Configures the pin and releases the line.
    pub fn open_drain(pin: u8) -> Self {
        platform::release(pin);

        Self(pin)
    }
}

impl ErrorType for Pin {
    type Error = Infallible;
}

impl OutputPin for Pin {
    fn set_low(&mut self) -> Result<(), Infallible> {
        platform::pull_low(self.0);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        platform::release(self.0);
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
