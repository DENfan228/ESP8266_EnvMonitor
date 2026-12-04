//! Reading the DHT22 and showing the result on the OLEDs.

use core::fmt::Write;

use embassy_time::Timer;
use heapless::String;

use crate::drivers::{Dht22, Display, Displays, Font};

/// Shows a status, waits out the sensor's warm-up, reads it and shows the
/// reading. Returns (temperature, humidity); both NaN if the read failed.
pub(super) async fn measure(displays: &mut Displays) -> (f32, f32) {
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
