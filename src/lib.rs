//! ESP8266 environment monitor: reads a DHT22, shows the values on two OLEDs,
//! sends them to the server over Wi-Fi and goes back to deep sleep.
//!
//! - `app`: what the device does each wake cycle
//! - `config`: network, server, timeouts and power settings
//! - `drivers`: the DHT22, the OLEDs, GPIO and bit-banged I²C
//! - `net`: Wi-Fi on the NONOS SDK and HTTP on lwIP
//! - `platform`: the C API declarations, Embassy's executor and time driver,
//!   synchronization and system services
//! - `sim` (host only): the simulator the tests and the benchmark run on
//!
//! Everything is Rust and calls the Arduino core's, the SDK's and lwIP's C
//! APIs directly. On the ESP8266 the crate is `no_std` and the Arduino core
//! calls `setup()`. On the host it uses `std`, and `sim` provides the same C
//! functions.

#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", feature(asm_experimental_arch))]

// First, so `log!` is available in the modules below.
#[macro_use]
mod log;

pub mod app;
pub mod config;
pub mod drivers;
mod net;
mod platform;

#[cfg(not(target_os = "none"))]
pub mod sim;

#[cfg(not(target_os = "none"))]
pub use platform::executor::block_on;

use platform::{executor, system};

/// Arduino entry point, called once after boot. Never returns: the wake
/// cycle ends in deep sleep, which resets the chip.
#[unsafe(no_mangle)]
pub extern "C" fn setup() {
    system::serial_init();
    system::serial_write("\n");

    executor::run(|spawner| spawner.spawn(app::task().unwrap()))
}

/// Arduino's main loop, never reached.
#[unsafe(export_name = "loop")]
pub extern "C" fn arduino_loop() {}
