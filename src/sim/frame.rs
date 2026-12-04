use core::convert::Infallible;
use core::fmt;

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;

const WIDTH: usize = 128;
const HEIGHT: usize = 32;

/// 128x32 monochrome frame in SSD1306 memory layout: 4 pages of 8 pixel rows,
/// one byte per column per page, least significant bit at the top.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame(pub [u8; WIDTH * HEIGHT / 8]);

impl Frame {
    pub fn pixel(&self, x: usize, y: usize) -> bool {
        self.0[y / 8 * WIDTH + x] & (1 << (y % 8)) != 0
    }

    pub(super) fn set_byte(&mut self, page: usize, column: usize, value: u8) {
        if page < HEIGHT / 8 && column < WIDTH {
            self.0[page * WIDTH + column] = value;
        }
    }
}

impl Default for Frame {
    fn default() -> Self {
        Self([0; WIDTH * HEIGHT / 8])
    }
}

/// Draws the frame as ASCII art, so failing assertions show what's on screen.
impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f)?;

        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                f.write_str(if self.pixel(x, y) { "#" } else { "." })?;
            }

            writeln!(f)?;
        }

        Ok(())
    }
}

impl OriginDimensions for Frame {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for Frame {
    type Color = BinaryColor;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(
        &mut self,
        pixels: I,
    ) -> Result<(), Infallible> {
        for Pixel(point, color) in pixels {
            let (Ok(x), Ok(y)) = (usize::try_from(point.x), usize::try_from(point.y)) else {
                continue;
            };

            if x >= WIDTH || y >= HEIGHT {
                continue;
            }

            let byte = &mut self.0[y / 8 * WIDTH + x];
            if color.is_on() {
                *byte |= 1 << (y % 8);
            } else {
                *byte &= !(1 << (y % 8));
            }
        }
        Ok(())
    }
}
