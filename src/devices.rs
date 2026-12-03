//! The DHT22 sensor and the two SSD1306 OLEDs, driven from Rust over GPIO.
//!
//! The u8g2 fonts of the original firmware aren't available here, so the
//! text uses embedded-graphics' built-in fonts (6x10 and 10x20).

use dht_sensor::dht22;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::mono_font::ascii::{FONT_6X10, FONT_10X20};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};
use ssd1306::mode::BufferedGraphicsMode;
use ssd1306::prelude::*;
use ssd1306::{I2CDisplayInterface, Ssd1306};

use crate::gpio::{D1, D2, D5, D6, D7, Delay, Pin};
use crate::i2c::BitbangI2c;

/// DHT22 on D6.
pub struct Dht22 {
    pin: Pin,
}

impl Dht22 {
    pub fn new() -> Self {
        Self { pin: Pin::open_drain(D6) }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    /// 128x32 OLED on SCL = D7, SDA = D5.
    Temperature = 0,
    /// 128x32 OLED on SCL = D2, SDA = D1.
    Humidity = 1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    /// 6x10 px, for status messages.
    Small,
    /// 10x20 px, for the reading.
    Large,
}

type Oled = Ssd1306<I2CInterface<BitbangI2c>, DisplaySize128x32, BufferedGraphicsMode<DisplaySize128x32>>;

/// Both OLEDs. Display errors (e.g. a disconnected panel) are ignored so they
/// can't stop the measurement or the upload.
pub struct Displays {
    oleds: [Oled; 2],
}

impl Displays {
    /// Initializes both displays, which also turns them on.
    pub fn new() -> Self {
        let mut oleds = [oled(D7, D5), oled(D2, D1)];
        for oled in &mut oleds {
            let _ = oled.init();
        }

        Self { oleds }
    }

    /// Replaces what a display shows with one line of text, `y` being the
    /// text's baseline.
    pub fn show(&mut self, display: Display, font: Font, y: i32, text: &str) {
        let oled = &mut self.oleds[display as usize];

        oled.clear_buffer();
        draw_text(oled, font, y, text);
        let _ = oled.flush();
    }

    /// Power-save mode switches the panels off but keeps their memory.
    pub fn power_save(&mut self, enabled: bool) {
        for oled in &mut self.oleds {
            let _ = oled.set_display_on(!enabled);
        }
    }
}

impl Default for Displays {
    fn default() -> Self {
        Self::new()
    }
}

fn oled(scl: u8, sda: u8) -> Oled {
    let interface = I2CDisplayInterface::new(BitbangI2c::new(scl, sda));

    Ssd1306::new(interface, DisplaySize128x32, DisplayRotation::Rotate0).into_buffered_graphics_mode()
}

pub(crate) fn draw_text<D: DrawTarget<Color = BinaryColor>>(target: &mut D, font: Font, y: i32, text: &str) {
    let font = match font {
        Font::Small => &FONT_6X10,
        Font::Large => &FONT_10X20,
    };
    let style = MonoTextStyle::new(font, BinaryColor::On);

    let _ = Text::with_baseline(text, Point::new(0, y), style, Baseline::Alphabetic).draw(target);
}
