//! The Rust DHT22 driver (dht-sensor crate over an open-drain pin) against a
//! pin-level model of the sensor's single-wire protocol.

mod common;

use common::*;
use envmonitor::drivers::Dht22;

fn read() -> (f32, f32) {
    Dht22::new().read()
}

#[test]
fn reads_temperature_and_humidity() {
    let _sim = sim();
    sensor(21.5, 48.2);

    let (t, h) = read();

    assert_eq!(t, 21.5);
    assert!((h - 48.2).abs() < 0.01, "humidity {h}");
}

#[test]
fn reads_negative_temperatures() {
    let _sim = sim();
    sensor(-7.5, 81.0);

    assert_eq!(read(), (-7.5, 81.0));
}

#[test]
fn reads_the_sensor_range_limits() {
    let _sim = sim();

    sensor(-40.0, 0.0);
    assert_eq!(read(), (-40.0, 0.0));

    sensor(80.0, 100.0);
    assert_eq!(read(), (80.0, 100.0));
}

#[test]
fn sensor_that_does_not_answer_reads_as_nan() {
    let _sim = sim();
    sensor(f32::NAN, f32::NAN);

    let (t, h) = read();

    assert!(t.is_nan() && h.is_nan());
}

#[test]
fn read_takes_about_as_long_as_the_real_protocol() {
    let _sim = sim();
    let start = elapsed_ms();

    read();

    // 1 ms start signal + ~4-5 ms of response bits.
    let ms = elapsed_ms() - start;
    assert!((4..=7).contains(&ms), "read took {ms} ms");
}

#[test]
fn reads_with_only_the_internal_pull_up() {
    // The original firmware's DHT library used the internal pull-up, so a
    // sensor without a pull-up resistor worked; it has to keep working.
    let _sim = sim();
    no_external_pullups();
    sensor(21.5, 48.2);

    let (t, h) = read();

    assert_eq!(t, 21.5);
    assert!((h - 48.2).abs() < 0.01, "humidity {h}");
}

#[test]
fn data_line_is_never_driven_high() {
    let _sim = sim();

    read();

    assert_eq!(drive_conflicts(), 0);
}
