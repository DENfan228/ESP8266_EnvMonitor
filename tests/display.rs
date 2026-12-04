//! What the two OLEDs show, through the Rust SSD1306 driver and the bit-banged
//! I²C bus, checked against the controller's memory in the simulator.

mod common;

use common::*;
use envmonitor::drivers::{Display, Displays, Font};
use envmonitor::app::show_reading;

#[test]
fn reading_is_shown_with_one_decimal() {
    let _sim = sim();

    show_reading(&mut Displays::new(), 21.5, 48.0);

    assert_shows(Display::Temperature, "T: 21.5 C");
    assert_shows(Display::Humidity, "H: 48.0 %");
}

#[test]
fn reading_is_rounded_to_one_decimal() {
    let _sim = sim();

    show_reading(&mut Displays::new(), 21.46, 48.04);

    assert_shows(Display::Temperature, "T: 21.5 C");
    assert_shows(Display::Humidity, "H: 48.0 %");
}

#[test]
fn negative_temperature_keeps_its_sign() {
    let _sim = sim();

    show_reading(&mut Displays::new(), -3.0, 95.5);

    assert_shows(Display::Temperature, "T: -3.0 C");
    assert_shows(Display::Humidity, "H: 95.5 %");
}

#[test]
fn extreme_values_fit_the_display() {
    let _sim = sim();

    // DHT22 range is -40..80 °C and 0..100 %
    show_reading(&mut Displays::new(), -40.0, 100.0);

    assert_shows(Display::Temperature, "T: -40.0 C");
    assert_shows(Display::Humidity, "H: 100.0 %");
}

#[test]
fn failed_reading_is_shown_as_dashes() {
    let _sim = sim();

    show_reading(&mut Displays::new(), f32::NAN, f32::NAN);

    assert_shows(Display::Temperature, "T: -- C");
    assert_shows(Display::Humidity, "H: -- %");
}

#[test]
fn each_display_shows_dashes_independently() {
    let _sim = sim();

    show_reading(&mut Displays::new(), 22.0, f32::NAN);

    assert_shows(Display::Temperature, "T: 22.0 C");
    assert_shows(Display::Humidity, "H: -- %");
}

#[test]
fn new_text_replaces_the_old_one() {
    let _sim = sim();
    let mut displays = Displays::new();

    displays.show(Display::Temperature, Font::Small, 18, "Connecting WiFi...");
    assert_shows_in(Display::Temperature, Font::Small, 18, "Connecting WiFi...");

    show_reading(&mut displays, 21.5, 48.2);
    assert_shows(Display::Temperature, "T: 21.5 C");
}

#[test]
fn displays_only_change_the_one_written_to() {
    let _sim = sim();
    let mut displays = Displays::new();

    displays.show(Display::Humidity, Font::Large, 26, "H: 50.0 %");

    assert_shows(Display::Humidity, "H: 50.0 %");
    assert_eq!(envmonitor::sim::display_frame(Display::Temperature), Default::default(), "temperature display stays blank");
}

#[test]
fn displays_turn_on_when_initialized_and_off_in_power_save() {
    let _sim = sim();
    let mut displays = Displays::new();
    assert!(display_on(Display::Temperature) && display_on(Display::Humidity));

    displays.power_save(true);
    assert!(!display_on(Display::Temperature) && !display_on(Display::Humidity));

    displays.power_save(false);
    assert!(display_on(Display::Temperature) && display_on(Display::Humidity));
}

#[test]
fn power_save_keeps_the_display_memory() {
    let _sim = sim();
    let mut displays = Displays::new();
    show_reading(&mut displays, 21.5, 48.2);

    displays.power_save(true);

    assert_shows(Display::Temperature, "T: 21.5 C");
}

#[test]
fn shown_text_actually_lights_pixels() {
    let _sim = sim();

    show_reading(&mut Displays::new(), 21.5, 48.2);

    // Guards the frame comparisons above against both sides being blank.
    let frame = envmonitor::sim::display_frame(Display::Temperature);
    let lit = (0..32).flat_map(|y| (0..128).map(move |x| (x, y))).filter(|&(x, y)| frame.pixel(x, y)).count();
    assert!(lit > 100, "only {lit} pixels lit:{frame:?}");
}

#[test]
fn displays_work_with_only_the_internal_pull_ups() {
    // The original firmware's U8g2 software I²C used the internal pull-ups,
    // so modules without pull-up resistors worked; they have to keep working.
    let _sim = sim();
    no_external_pullups();

    show_reading(&mut Displays::new(), 21.5, 48.2);

    assert_shows(Display::Temperature, "T: 21.5 C");
    assert_shows(Display::Humidity, "H: 48.2 %");
}

#[test]
fn i2c_lines_are_never_driven_high() {
    let _sim = sim();

    show_reading(&mut Displays::new(), 21.5, 48.2);

    assert_eq!(drive_conflicts(), 0);
}
