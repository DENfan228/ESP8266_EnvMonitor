# ESP8266 Environment Monitor

Battery-powered temperature and humidity monitor built on a NodeMCU (ESP8266),
with firmware written entirely in Rust using [Embassy](https://embassy.dev).
Every wake-up it reads a DHT22, shows the values on two 128x32 OLEDs, sends
them to a web server over Wi-Fi, and goes back to deep sleep.

There is no C or C++ source in this repository. The firmware calls the C APIs
of the Arduino core, Espressif's NONOS SDK and lwIP directly from Rust; those
come in as prebuilt dependencies through PlatformIO. (The ESP8266's Wi-Fi only
exists as Espressif's closed binary libraries, so some compiled C always
remains under the firmware.)

> **Status:** the firmware builds and links for the ESP8266, and its logic is
> tested in a simulator, but it has not been run on hardware yet. The SDK and
> lwIP struct layouts and call sequences follow the headers and the Arduino
> core's own usage, which only a real board can fully confirm.

## Project layout

| Path | Purpose |
|---|---|
| `src/lib.rs` | Module tree and the Arduino `setup()`/`loop()` entry points |
| `src/config.rs` | Wi-Fi credentials, server, timeouts, sleep interval, OLED power behavior |
| `src/log.rs` | `log!`: formatted lines on the serial port |
| `src/app/` | What the device does each wake: `mod.rs` (the wake cycle), `connect.rs` (Wi-Fi with cache and fallback), `measure.rs` (sensor and displays), `upload.rs` (HTTP upload), `wifi_cache.rs` (access-point cache in RTC memory) |
| `src/drivers/` | Hardware drivers: `dht22.rs`, `display.rs` (OLEDs), `gpio.rs` (open-drain pins), `i2c.rs` (bit-banged I²C) |
| `src/net/` | `wifi.rs` (station mode on the NONOS SDK), `http.rs` (HTTP GET on lwIP) |
| `src/platform/` | `ffi.rs` (C API declarations), `executor.rs` (Embassy run loop), `time.rs` (time driver), `sync.rs` (critical sections, atomics), `system.rs` (serial, RTC memory, deep sleep), `panic.rs` |
| `src/sim/` | Host only: the simulator (defines those C functions over a simulated world) |
| `tests/` | Tests that run the firmware in the simulator |
| `sim/main.rs`, `sim/bench.sh` | Benchmark runner and script |
| `xtensa-esp8266-none-elf.json` | Custom Rust target for the ESP8266 |
| `Makefile`, `build.ps1` | Build entry points (macOS/Linux and Windows) |
| `platformio.ini` | Board and Arduino core; links the Rust library |

## Hardware

| Part | Pin(s) |
|---|---|
| DHT22 data | D6 |
| OLED 1, temperature (SSD1306 128x32, I²C) | SCL = D7, SDA = D5 |
| OLED 2, humidity (SSD1306 128x32, I²C) | SCL = D2, SDA = D1 |
| Deep-sleep wake-up | **D0 wired to RST** |

The D0 → RST wire is required: deep sleep wakes the chip by pulsing D0, and
without the wire the board never wakes up. Disconnect it while flashing if
uploads fail.

The pins are driven open-drain, so the DHT22 and OLED modules need their
usual pull-up resistors (most modules have them).

## Configuration

The Wi-Fi credentials, server and sleep interval are constants in
`src/config.rs`: `SSID`, `PASSWORD`, `SERVER_HOST`, `SERVER_PATH` and `SLEEP_US`.

The server receives `GET <SERVER_PATH>?t=<temperature>&h=<humidity>` on port
80, with both values rounded to one decimal place.

## Installation

### 1. PlatformIO

Install PlatformIO Core, either with `pipx install platformio` or by
installing the PlatformIO extension for VS Code. PlatformIO downloads the
ESP8266 GCC toolchain and the Arduino core on the first build. No Arduino
libraries are used.

### 2. Rust and the Espressif toolchain

The stock Rust compiler cannot target the ESP8266's Xtensa CPU. Espressif's
fork can, and `espup` installs it as a rustup toolchain called `esp`:

```sh
# Rust itself, if you don't have it yet
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# espup, then the Xtensa-enabled toolchain
cargo install espup --locked
espup install --targets esp32
```

The `--targets esp32` argument is only there because espup has no ESP8266
option; what this project needs is the `esp` toolchain and its `rust-src`
component, which espup installs either way. `rust-toolchain.toml` selects it
automatically, so you don't need `+esp` or `export-esp.sh`.

```sh
rustup toolchain list    # should include "esp"
```

The tests and the benchmark only need stable Rust (and, for the benchmark, a
C++ compiler and git to build the original firmware).

## Building and flashing

| Task | macOS / Linux | Windows (PowerShell) |
|---|---|---|
| Build | `make` | `.\build.ps1` |
| Build and flash over USB | `make upload` | `.\build.ps1 upload` |
| Serial log (115200 baud) | `make monitor` | `.\build.ps1 monitor` |
| Run the tests | `make test` | `.\build.ps1 test` |
| Benchmark against the original firmware | `make bench` | — (use WSL or Git Bash) |
| Clean | `make clean` | `.\build.ps1 clean` |

Build through `make` or `build.ps1`, not `pio run` alone: they build the Rust
library first, which PlatformIO then links. The first build runs
`pio pkg install` to fetch the ESP8266 GCC toolchain. If PowerShell refuses to
run the script, allow local scripts once with
`Set-ExecutionPolicy -Scope CurrentUser RemoteSigned`.

## Editor setup (VS Code)

Use the rust-analyzer extension. `.vscode/settings.json` makes it analyze the
crate with stable Rust on the host, the way the tests build it, so it works
with or without the `esp` toolchain.

## Tests

```sh
make test                 # Windows: .\build.ps1 test
```

On the host, `src/sim` defines the same C functions the firmware calls on the
ESP8266 (Arduino core, NONOS SDK, lwIP) over a simulated world with a virtual
clock: an access point, a DNS and HTTP server, RTC memory, and pin-level models
of the DHT22 and of the OLEDs with their I²C bus. The firmware runs unchanged:
the same Rust code, the same FFI calls and callbacks, the same drivers. A whole
wake cycle runs in about a millisecond.

| File | Covers |
|---|---|
| `tests/wake_cycle.rs` | Whole wake cycles: scan vs cached access point, Wi-Fi overlapping the sensor warm-up, stale cache fallback, Wi-Fi timeouts, no network, failed sensor reads, server errors, radio and OLEDs off before sleep |
| `tests/http.rs` | The lwIP HTTP client: request path and Host, status codes, closing the connection, the 5 s timeout |
| `tests/wifi_cache.rs` | CRC-32 and the access-point cache in RTC memory: round trip, clearing, corruption |
| `tests/display.rs` | What the OLEDs show (compared pixel by pixel with the controller's memory), including rounding, negative values, failed reads and power-save mode |
| `tests/dht22.rs` | The DHT22 driver against the sensor's single-wire protocol: values, negative temperatures, range limits, no answer, read duration |

The default scenario: the access point is on channel 6; scanning, association
and DHCP take 3 s together, and a cached channel and BSSID skip the 2 s scan;
the HTTP request takes 0.4 s; the sensor reads 21.5 °C and 48.2 %. Tests change
it through the functions in `envmonitor::sim`.

## Simulator benchmark

No emulator runs ESP8266 firmware or models its power use, so `make bench`
compares builds in simulators instead: 20 wake cycles each, keeping RTC memory
between cycles like real deep sleep, with battery life estimated from a timing
and current model.

- **original**: the original C++ firmware, compiled unchanged against a fake
  Arduino core in C++. Neither is in the working tree: `make bench` extracts
  them from the commit tagged `legacy-baseline` into `target/` and builds
  them there.
- **rust**: this firmware on `src/sim`, which uses the same model.

```
NodeMCU as built (board draws ~10 mA asleep, plus any OLEDs left lit)
build        awake (ms)    awake (mA·s)  cycle (mA·s)       avg (mA)  battery (d)
original           5525            331.1          931.1          26.21          2.7
rust               2569            210.5          510.5          15.67          4.5

Bare ESP-12F, no OLEDs (only the ESP8266 draws current asleep)
build        awake (ms)    awake (mA·s)  cycle (mA·s)       avg (mA)  battery (d)
original           5525            275.9          276.5           7.78          9.1
rust               2569            184.9          185.5           5.69         12.4
```

The Rust firmware is awake for half as long and uses about a third less
energy per wake. That comes from what it does, not from the language: Wi-Fi
connects during the sensor warm-up, and the cached access point skips the
scan. On a NodeMCU the bigger win is switching the OLEDs off during sleep
(`DISPLAYS_OFF_DURING_SLEEP`): the 30 s of sleep dominate, and lit OLEDs add
to the board's own ~10 mA for all of it. On bare hardware without OLEDs, the
shorter wake alone gives about a third more battery life.

The battery estimate is `days = capacity × usable / average current / 24`,
where `usable` (0.85 by default) accounts for regulator losses and the
battery's discharge curve. These are model estimates, not measurements:
compare the builds with each other, not with a real battery. Tune them with
`CYCLES`, `BATTERY_MAH`, `USABLE` and the `SIM_*` variables in `sim/main.rs`,
e.g. `SIM_DHCP_MS=1500 make bench`.

## How it works

- **No C/C++ of our own.** Rust exports the Arduino entry points `setup()`
  and `loop()` and calls C functions directly: the SDK for Wi-Fi
  (`wifi_station_set_config_current`, `wifi_station_connect`, the event
  callback), RTC memory and deep sleep; lwIP for DNS and TCP; the core for
  pins, delays and the UART. PlatformIO compiles the Arduino core and links;
  since it won't run without a source file of its own, `make` gives it an
  empty placeholder in `target/pio`.
- **Custom target.** Rust has no built-in ESP8266 target, so
  `xtensa-esp8266-none-elf.json` defines one (LLVM CPU `esp8266`), and the
  build compiles `core` from source for it (`-Z build-std=core`).
- **No compare-and-swap.** The ESP8266 CPU has no atomic compare-and-swap,
  so the target spec disables it and Embassy falls back to critical sections,
  which `src/platform/sync.rs` implements by masking interrupts (`rsil 15`).
  LLVM still emits calls for plain atomic loads and stores; `sync.rs`
  provides them, since aligned accesses are atomic on this single-core chip.
- **Embassy on the Arduino core.** The time driver uses `micros64()`, and the
  executor's run loop calls `delay()` when no task is ready, which hands
  control back to the SDK so Wi-Fi and the watchdog keep running. lwIP and
  Wi-Fi callbacks only record what happened and wake the waiting task.
- **Sensor and displays.** `src/drivers/gpio.rs` drives open-drain pins through the
  core's `pinMode`/`digitalWrite`/`digitalRead`, and `src/drivers/i2c.rs` bit-bangs
  I²C for the OLEDs. The DHT22 read masks interrupts for its ~5 ms because the
  sensor's pulses are only 26–70 µs long. The OLED text uses
  embedded-graphics' built-in fonts (6x10 and 10x20).
- **Code in flash.** The Arduino linker script places code in flash only for
  files named `*.c.o` / `*.cpp.o`; everything else goes into the 32 KB IRAM.
  The build unpacks the Rust library, renames its objects to `*.c.o` and
  repacks it as `target/flash/libenvmonitor_flash.a`, which `platformio.ini`
  links.

## Power usage

Each wake cycle is kept short:

- Wi-Fi starts connecting before the 2 s DHT22 warm-up, and Embassy runs the
  two concurrently.
- After a successful connection, the access point's channel and BSSID are
  cached in RTC memory, which survives deep sleep. The next wake connects
  straight to that access point without scanning. If it doesn't answer within
  5 s, the firmware does a full scan instead.
- The Wi-Fi config is set with `wifi_station_set_config_current`, so it's
  never written to flash.
- The Wi-Fi connection gives up after 10 s and the HTTP request after 5 s.
- `DISPLAYS_OFF_DURING_SLEEP` (on by default, in `src/config.rs`) puts both
  OLEDs in power-save mode before deep sleep; lit, they keep drawing current
  the whole time. The trade-off: the reading is only visible while the device
  is awake (2–3 s of every ~32 s cycle). Set it to `false` to keep the screens
  on.
- The serial log reports how long the connection and the whole wake took.

Bigger savings need decisions or hardware changes:

- **Sleep interval.** `SLEEP_US` is 30 s. Room conditions change slowly, so
  5 minutes saves roughly 10× on everything that happens per wake.
- **OLEDs.** An e-paper display keeps its image without any power, so the
  reading stays visible during sleep at no cost.
- **Board.** The NodeMCU's USB-UART chip, voltage regulator and LED draw
  milliamps even in deep sleep. A bare ESP-12F with a low-quiescent regulator
  (MCP1700, HT7333) sleeps at about 20 µA.
- **Sensor.** An I²C sensor (SHT31, AHT20, BME280) reads almost instantly
  instead of needing the DHT22's 2 s warm-up.

## Removing the Arduino core too

The firmware still builds on the Arduino core (as a dependency) for startup,
the heap, lwIP and the SDK glue. Replacing it with Rust means providing the
startup sequence (`user_init`, RF calibration sector, PHY init data), the heap
functions the SDK libraries call (`pvPortMalloc` and friends) and the SDK's
timer/task callback model, while linking lwIP as a prebuilt library: roughly
2–4 weeks, medium-to-high risk, no prior art. Replacing lwIP with smoltcp
(by porting the [esp82xx-nonos-linklayer](https://github.com/d-a-v/esp82xx-nonos-linklayer)
glue) would add another 2–4 weeks. The existing Rust ESP8266 crates are all
stale: `esp8266-hal` is archived (2024), `xtensa-lx-rt` dropped ESP8266
support in 0.17, and espflash dropped it in 3.0.

## Troubleshooting

- **`toolchain 'esp' is not installed`**: run `espup install --targets esp32`
  (installation step 2).
- **`.json target specs require -Zjson-target-spec`**: build through `make` /
  `build.ps1`, which pass it.
- **Errors about the target JSON** (unknown fields, data layout mismatch):
  the target spec format changes between Rust releases. Compare
  `xtensa-esp8266-none-elf.json` with
  `rustc +esp -Z unstable-options --print target-spec-json --target xtensa-esp32-none-elf`
  and copy over renamed fields or the new `data-layout`, keeping
  `"cpu": "esp8266"` and `"atomic-cas": false`.
- **`undefined reference to __atomic_load_4`** (or similar): a new atomic
  width is in use; add it to the `atomics` module in `src/platform/sync.rs`.
- **`section .text1 will not fit in region iram1_0_seg`**: Rust code ended up
  in IRAM. Check that `target/flash/objects` contains `*.c.o` files.
- **`cannot find -lenvmonitor_flash`** or **`Nothing to build`**: the Rust
  library or the placeholder wasn't built. Run `make` / `.\build.ps1` instead
  of `pio run`.
- **`make bench` can't find `legacy-baseline`**: fetch the tag
  (`git fetch --tags`); the original firmware is built from it.
- **Board doesn't wake from deep sleep**: check the D0 → RST wire.
- **Wi-Fi never connects**: check the credentials. The ESP8266 supports
  2.4 GHz networks only.
