//! Host-only models of the GPIO-driven devices: the DHT22 and the two SSD1306
//! OLEDs on bit-banged I²C. They work at the pin level, so the tests exercise
//! the real drivers (`devices`, `i2c`, the dht-sensor and ssd1306 crates).
//! Time, energy and the sensor's values come from the C++ simulator in sim/.

mod dht22;
mod frame;
pub(crate) mod pins;
mod ssd1306;

pub use frame::Frame;

use crate::devices::{Display, Font, draw_text};

unsafe extern "C" {
    fn sim_now_us() -> u64;
    fn sim_display_on(display: i32) -> bool;
    fn sim_display_power(display: i32, on: bool);
    fn sim_sensor_values(temperature: *mut f32, humidity: *mut f32);
}

/// Resets the device models (display contents, bus and sensor state).
pub fn reset() {
    pins::reset();
}

/// What a display's controller currently holds in its memory.
pub fn display_frame(display: Display) -> Frame {
    pins::display_frame(display as usize)
}

/// Whether a display is lit (false in power-save mode).
pub fn display_on(display: Display) -> bool {
    unsafe { sim_display_on(display as i32) }
}

/// The frame a display should hold after `Displays::show(_, font, y, text)`.
pub fn render(font: Font, y: i32, text: &str) -> Frame {
    let mut frame = Frame::default();
    draw_text(&mut frame, font, y, text);

    frame
}

fn now_us() -> u64 {
    unsafe { sim_now_us() }
}
