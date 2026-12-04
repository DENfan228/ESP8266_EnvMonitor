# Simulator and tests

There's no emulator that runs ESP8266 firmware with working Wi-Fi: Wokwi,
Renode and mainline QEMU don't support the chip. So the tests run the
firmware on the host, against a simulator that stands in for everything
below it.

```sh
make test                 # or: cargo +stable test; Windows: .\build.ps1 test
```

The suite runs in about a second and only needs stable Rust.

## How the simulator works

On the ESP8266 the firmware calls C functions of the Arduino core, the NONOS
SDK and lwIP (all declared in `src/platform/ffi.rs`). On the host,
`src/sim` defines those same functions as `#[unsafe(no_mangle)] extern "C"`
Rust functions, so the linker resolves the firmware's calls to the
simulator. Nothing in the firmware is mocked or compiled differently: the
same Rust code makes the same FFI calls and gets the same callbacks.

| File | Simulates |
|---|---|
| `sim/world.rs` | The world: virtual clock, event queue, access point, server, RTC memory, energy model |
| `sim/sdk.rs` | Arduino core (`micros64`, `delay`, UART) and SDK (Wi-Fi, RTC memory, deep sleep) |
| `sim/lwip.rs` | lwIP: DNS, TCP connections, an HTTP server, `pbuf`s |
| `sim/pins.rs` | `pinMode` / `digitalWrite` / `digitalRead`: pin modes, output latches and pull-ups, routed to the device models |
| `sim/dht22.rs` | The DHT22's single-wire protocol, bit by bit, with its timing |
| `sim/ssd1306.rs` | An I²C bus decoder and the SSD1306's command set and display memory |
| `sim/frame.rs` | `Frame`: a 128x32 monochrome image, printable as ASCII art |
| `sim/mod.rs` | Event dispatch and the public API the tests use |

### Virtual time

Time only moves when the firmware waits: `delay(ms)` and
`delayMicroseconds(us)` advance the virtual clock, and fire the events that
fall due on the way, by calling the firmware's callbacks. The executor's run
loop calls `delay()` when idle, exactly as on the board, so a 30 s Wi-Fi
timeout takes a few milliseconds of real time.

Events are things like "associated with the access point" (after scan and
association time), "got an IP" (after the DHCP time), "DNS resolved",
"TCP connected", "response arrived" and "server closed the connection". The
SDK functions schedule them. For example, `wifi_station_connect` schedules
`WifiConnected` after `scan_us + associate_us`, and `wifi_set_channel` with
the right channel replaces it with one after `associate_us` only.

### Device models

The DHT22 and the OLEDs are modeled at the pin level, so the real drivers
run against them:

- **DHT22:** watches its data pin for the MCU's start pulse, then answers
  with the 40-bit frame for the configured temperature and humidity, with
  each bit's timing derived from the virtual clock. A NaN reading means the
  sensor never answers.
- **SSD1306:** an I²C decoder watches SCL and SDA for start, stop, address
  and data bytes, ACKs its address, and feeds the bytes to a model of the
  controller (addressing modes, column and page ranges, display on/off). Its
  display memory is what `sim::display_frame` returns.

### Pins and pull-ups

`sim/pins.rs` models each GPIO's mode and output latch. A line is low when
a pin drives it low, and high when it's released and pulled up, either by
the modules' resistors (on by default) or by the pin's internal pull-up
(`INPUT_PULLUP`). `sim::set_external_pullups(false)` removes the resistors,
so only the internal pull-ups can bring a line high, as on a board with a
bare DHT22. The model also counts every time the firmware drives an
open-drain line high (`OUTPUT` with the latch high), which on the board
would short the line whenever a device pulls it low; `sim::drive_conflicts()`
returns the count.

### The energy model

`world.rs` integrates current over virtual time: CPU always, plus the radio
while it's on, plus extra while a TCP connection is open, plus each lit OLED.
`sim::Model` holds the timings and currents; the defaults are estimates from
datasheets and typical published measurements:

| Field | Default | | Field | Default |
|---|---|---|---|---|
| `scan_us` | 2 s | | `cpu_ma` | 15 mA |
| `associate_us` | 0.3 s | | `radio_ma` | 55 mA |
| `dhcp_us` | 0.7 s | | `http_extra_ma` | 15 mA |
| `dns_us` | 20 ms | | `oled_ma` | 5 mA per display |
| `tcp_connect_us` | 80 ms | | `sleep_ma` | 10 mA (NodeMCU) |
| `http_us` | 300 ms | | | |
| `yield_us` | 0.1 ms (`delay(0)`) | | | |

The default scenario: one access point on channel 6 with BSSID
`02:00:00:00:00:01`, a server answering 200, and a sensor reading 21.5 °C
and 48.2 %.

## The tests

| File | Tests | Covers |
|---|---|---|
| `tests/wake_cycle.rs` | 17 | Whole wake cycles: full scan vs cached access point, Wi-Fi overlapping the sensor warm-up, stale-cache fallback, Wi-Fi timeouts, no network, failed sensor reads, server errors, radio and OLEDs off before sleep, the serial log |
| `tests/http.rs` | 5 | The HTTP client: request path and `Host`, status codes, closing the connection, the 5 s timeout |
| `tests/wifi_cache.rs` | 7 | CRC-32 and the RTC-memory cache: round trip, overwrite, clearing, corruption |
| `tests/display.rs` | 13 | What the OLEDs show, pixel by pixel: rounding, negative values, failed reads, power-save mode; working with only the internal pull-ups, never driving the I²C lines high |
| `tests/dht22.rs` | 7 | The DHT22 driver against the protocol model: values, negative temperatures, range limits, no answer, read duration; working with only the internal pull-up, never driving the line high |
| `src/net/http.rs` | 3 | Unit tests for status-line parsing |

### Writing a test

Tests share helpers in `tests/common/mod.rs`. A typical test:

```rust
mod common;

use common::*;
use envmonitor::drivers::Display;

#[test]
fn failed_sensor_read_skips_the_upload() {
    let _sim = sim();                  // lock the simulator, fresh world
    sensor(f32::NAN, f32::NAN);        // scenario: sensor doesn't answer

    run_wake_cycle();                  // setup → ... → deep sleep request

    assert_eq!(http_request_count(), 0);
    assert_shows(Display::Temperature, "T: -- C");
    assert!(!radio_on());
}
```

Three rules:

1. **Start every test with `let _sim = sim();`** and keep the guard alive.
   The simulator and Embassy's statics are global, so the guard serializes
   the tests in a file, and it resets the world (clock, RTC memory, recorded
   calls, device models) to the default scenario.
2. **Set up the scenario, then run.** `run_wake_cycle()` runs one whole wake
   cycle with `envmonitor::block_on` and returns the requested sleep time.
   To test a smaller piece, `block_on` any future, e.g.
   `envmonitor::block_on(async { ... })`.
3. **Assert on what the outside world would see**: requests the server got,
   what the displays show, the radio state, RTC memory, the serial log,
   virtual time and energy. Not on the firmware's internals.

### Build options in tests

`make test DISPLAYS_ON_DURING_SLEEP=1 U8G2_FONTS=1` (or
`cargo test --features ...`) runs the suite against the other behaviors.
The tests check the configured behavior rather than assuming the default:
the sleep tests compare the displays' state with
`config::DISPLAYS_OFF_DURING_SLEEP`, and the display tests render the
expected text with whichever fonts are built in. Run all combinations before
changing either option's code.

`block_on` panics if the future doesn't finish within 600 simulated seconds,
so a hang fails the test instead of blocking it.

### The scenario API

`tests/common` wraps these; `envmonitor::sim` has the full set:

| Set up | Observe |
|---|---|
| `reset()` | `now_us()`, `energy_mas()` |
| `set_base_model(Model)`, `configure_model(\|m\| ...)` | `wifi_begin_count()`, `last_begin_channel()` |
| `set_access_point(available, channel, bssid)` | `radio_on()` |
| `set_sensor(temperature, humidity)` | `http_request_count()`, `last_http_url()`, `open_connections()` |
| `set_http_status(code)` | `display_frame(Display)`, `display_on(Display)`, `displays_on()` |
| `set_rtc_user_memory(bytes)`, `corrupt_rtc_user_byte(i)` | `rtc_user_memory()`, `serial_output()` |
| `set_external_pullups(bool)` | `drive_conflicts()` |
| `set_serial_echo(bool)`, `on_deep_sleep(hook)` | `render(font, y, text)`: the expected frame |

Display assertions compare whole frames: `assert_shows(display, text)`
renders the expected text with the same font and position into a `Frame` and
compares it with the controller's memory. On failure both frames are printed
as ASCII art.

### Checking that a test can fail

The tests were checked by breaking the firmware on purpose (DHT22 bit order,
the order of the Wi-Fi start calls, the `DISPLAYS_OFF_DURING_SLEEP` flag,
closing the HTTP connection, `OUTPUT_OPEN_DRAIN` pins without pull-ups,
push-pull pins) and confirming a test failed each time. Do the
same for a new test: break the behavior it covers, run it, and see it fail.

## What the simulator can't tell you

The simulator calls the firmware's callbacks with the structs the firmware
itself declares, so a wrong struct layout or a call the real SDK doesn't
accept passes here and fails on the board. It also doesn't model the ESP8266's
real timing (CPU speed, interrupt latency), the watchdog, or radio behavior
beyond fixed delays. The checklist in [Hardware](hardware.md#first-run-on-a-real-board)
covers what only a board can confirm.
