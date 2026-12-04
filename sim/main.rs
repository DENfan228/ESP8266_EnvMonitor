//! Runs one wake cycle of the firmware in the simulator, from the Arduino
//! `setup()` entry point to deep sleep, and prints a SIM_RESULT line (see
//! sim/bench.sh). Output and environment match the original C++ simulator's
//! runner, so the benchmark can compare the two.
//!
//! Environment:
//!   SIM_RTC_FILE   file that keeps RTC memory between runs (one run = one wake)
//!   SIM_VERBOSE=1  echo the firmware's serial output
//!   SIM_AP=0       no access point in range
//!   SIM_SCAN_MS, SIM_ASSOCIATE_MS, SIM_DHCP_MS, SIM_HTTP_MS     timing overrides
//!   SIM_CPU_MA, SIM_RADIO_MA, SIM_OLED_MA, SIM_SLEEP_MA         current overrides
//!
//! SIM_HTTP_MS is the whole request, as in the C++ simulator; here it covers
//! the DNS lookup, the TCP handshake and the response together.

use std::env;
use std::fs;
use std::process;

use envmonitor::sim;

fn env_f64(name: &str) -> Option<f64> {
    env::var(name).ok()?.parse().ok()
}

fn override_ms(name: &str, field: &mut u64) {
    if let Some(ms) = env_f64(name) {
        *field = (ms * 1000.0) as u64;
    }
}

fn override_ma(name: &str, field: &mut f64) {
    if let Some(ma) = env_f64(name) {
        *field = ma;
    }
}

fn main() {
    let mut model = sim::Model::default();

    override_ms("SIM_SCAN_MS", &mut model.scan_us);
    override_ms("SIM_ASSOCIATE_MS", &mut model.associate_us);
    override_ms("SIM_DHCP_MS", &mut model.dhcp_us);
    override_ma("SIM_CPU_MA", &mut model.cpu_ma);
    override_ma("SIM_RADIO_MA", &mut model.radio_ma);
    override_ma("SIM_OLED_MA", &mut model.oled_ma);
    override_ma("SIM_SLEEP_MA", &mut model.sleep_ma);

    if let Some(ms) = env_f64("SIM_HTTP_MS") {
        let total = (ms * 1000.0) as u64;
        model.http_us = total.saturating_sub(model.dns_us + model.tcp_connect_us);
    }

    sim::set_base_model(model);
    sim::reset();

    if env::var("SIM_AP").as_deref() == Ok("0") {
        sim::set_access_point(false, 0, [0; 6]);
    }

    sim::set_serial_echo(env::var_os("SIM_VERBOSE").is_some());

    let rtc_file = env::var_os("SIM_RTC_FILE");
    if let Some(path) = &rtc_file
        && let Ok(bytes) = fs::read(path)
    {
        sim::set_rtc_user_memory(&bytes);
    }

    sim::on_deep_sleep(move |sleep_us| {
        let model = sim::model();
        let sleep_s = sleep_us as f64 / 1e6;
        // Lit OLEDs keep drawing current while the ESP sleeps.
        let sleep_mas = (model.sleep_ma + sim::displays_on() as f64 * model.oled_ma) * sleep_s;

        println!(
            "SIM_RESULT awake_ms={:.1} awake_mas={:.3} sleep_s={:.1} sleep_mas={:.3} http={}",
            sim::now_us() as f64 / 1000.0,
            sim::energy_mas(),
            sleep_s,
            sleep_mas,
            sim::http_request_count()
        );

        if let Some(path) = &rtc_file {
            let _ = fs::write(path, sim::rtc_user_memory());
        }

        process::exit(0);
    });

    envmonitor::setup();

    eprintln!("firmware did not enter deep sleep");
    process::exit(1);
}
