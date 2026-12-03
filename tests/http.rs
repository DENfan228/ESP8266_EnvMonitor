//! The HTTP upload over lwIP's raw TCP API (src/http.rs), against the
//! simulator's DNS, TCP and HTTP server.

mod common;

use common::*;
use envmonitor::config::SLEEP_US;

#[test]
fn request_goes_to_the_server_path_with_the_reading() {
    let _sim = sim();

    run_wake_cycle();

    assert_eq!(http_request_count(), 1);
    assert_eq!(last_http_url(), "http://DENfan.pythonanywhere.com/update?t=21.5&h=48.2");
    assert!(serial_output().contains("HTTP Response code: 200"));
}

#[test]
fn connection_is_closed_after_the_response() {
    let _sim = sim();

    run_wake_cycle();

    assert_eq!(envmonitor::sim::open_connections(), 0);
}

#[test]
fn slow_server_times_out_and_the_device_still_sleeps() {
    let _sim = sim();
    timing_ms(2_000, 300, 700, 8_000); // the server takes 8 s to answer

    assert_eq!(run_wake_cycle(), SLEEP_US);

    assert!(serial_output().contains("HTTP request failed: Timeout"), "{}", serial_output());
    assert_eq!(envmonitor::sim::open_connections(), 0, "timed-out connection is closed");

    // Connected at ~3 s, then the 5 s HTTP timeout.
    let ms = elapsed_ms();
    assert!((8_000..8_200).contains(&ms), "awake for {ms} ms");
}

#[test]
fn status_code_is_read_from_the_response() {
    let _sim = sim();
    http_status(503);

    run_wake_cycle();

    assert!(serial_output().contains("HTTP Response code: 503"));
}

#[test]
fn upload_takes_about_as_long_as_the_request() {
    let with_fast_server = {
        let _sim = sim();
        run_wake_cycle();
        elapsed_ms()
    };

    let with_slow_server = {
        let _sim = sim();
        timing_ms(2_000, 300, 700, 1_400); // 1 s slower
        run_wake_cycle();
        elapsed_ms()
    };

    let difference = with_slow_server as i64 - with_fast_server as i64;
    assert!((990..=1_010).contains(&difference), "slower server added {difference} ms");
}
