//! The two SSD1306 128x32 OLEDs, each on its own bit-banged I²C bus, through
//! the ssd1306 and embedded-graphics crates.
//!
//! By default the text uses embedded-graphics' built-in fonts (6x10 and
//! 10x20). With the `u8g2-fonts` feature it uses the original firmware's U8g2
//! fonts (6x10 and logisoso16), so the displays look as they used to.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use ssd1306::mode::BufferedGraphicsMode;
use ssd1306::prelude::*;
use ssd1306::{I2CDisplayInterface, Ssd1306};

use super::gpio::{D1, D2, D5, D7};
use super::i2c::BitbangI2c;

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
    /// For the reading: 10x20 px, or logisoso16 (16 px digits) with the
    /// `u8g2-fonts` feature.
    Large,
}

type Oled =
    Ssd1306<I2CInterface<BitbangI2c>, DisplaySize128x32, BufferedGraphicsMode<DisplaySize128x32>>;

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

    Ssd1306::new(interface, DisplaySize128x32, DisplayRotation::Rotate0)
        .into_buffered_graphics_mode()
}

/// Draws `text` at x = 0 with its baseline at `y`, like U8g2's `drawStr`.
#[cfg(not(feature = "u8g2-fonts"))]
pub(crate) fn draw_text<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    font: Font,
    y: i32,
    text: &str,
) {
    use embedded_graphics::mono_font::MonoTextStyle;
    use embedded_graphics::mono_font::ascii::{FONT_6X10, FONT_10X20};
    use embedded_graphics::text::{Baseline, Text};

    let font = match font {
        Font::Small => &FONT_6X10,
        Font::Large => &FONT_10X20,
    };

    let style = MonoTextStyle::new(font, BinaryColor::On);

    let _ = Text::with_baseline(text, Point::new(0, y), style, Baseline::Alphabetic).draw(target);
}

/// Draws `text` at x = 0 with its baseline at `y`, like U8g2's `drawStr`.
#[cfg(feature = "u8g2-fonts")]
pub(crate) fn draw_text<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    font: Font,
    y: i32,
    text: &str,
) {
    use u8g2_fonts::FontRenderer;
    use u8g2_fonts::fonts::{u8g2_font_6x10_tf, u8g2_font_logisoso16_tf};
    use u8g2_fonts::types::{FontColor, VerticalPosition};

    let renderer = match font {
        Font::Small => FontRenderer::new::<u8g2_font_6x10_tf>(),
        Font::Large => FontRenderer::new::<u8g2_font_logisoso16_tf>(),
    };

    let _ = renderer.render(
        text,
        Point::new(0, y),
        VerticalPosition::Baseline,
        FontColor::Transparent(BinaryColor::On),
        target,
    );
}
