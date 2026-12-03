# ESP8266 Environment Monitor

Battery-powered temperature and humidity monitor built on a NodeMCU (ESP8266),
with firmware written in Rust using [Embassy](https://embassy.dev).
Every wake-up it reads a DHT22, shows the values on two 128x32 OLEDs, sends
them to a web server over Wi-Fi, and goes back to deep sleep.

> **Status:** the firmware logic is tested in a simulator (see
> [Tests](#tests)), but it has not yet been built for the ESP8266 or run on
> hardware. Expect to fix build issues on the first attempt; see
> [Troubleshooting](#troubleshooting).

## Project layout

| Path | Purpose |
|---|---|
| `src/lib.rs` | Firmware logic: Wi-Fi with access-point caching, sensor reading, displays, HTTP upload, deep sleep |
| `src/runtime.rs` | Embassy executor run loop and panic handler |
| `src/arduino.rs` | Critical sections and the Embassy time driver, implemented on the Arduino core |
| `src/devices.rs` | DHT22 and SSD1306 OLED drivers in Rust (`dht-sensor`, `ssd1306` and `embedded-graphics` crates) |
| `src/gpio.rs`, `src/i2c.rs` | Open-drain GPIO pins, delays and a bit-banged I²C master as `embedded-hal` types |
| `src/sim/` | Host only: pin-level models of the DHT22 and the OLEDs (with their I²C bus) for the tests |
| `src/ffi.rs` | Rust declarations of the C functions in `rust_shim.cpp` |
| `src/rust_shim.cpp` | Thin C++ bridge to the Arduino core for Wi-Fi, HTTP and system calls, and the Arduino `setup()` entry point |
| `Cargo.toml`, `rust-toolchain.toml` | Rust crate and toolchain settings |
| `build.rs` | On the host only: compiles the simulator and `rust_shim.cpp` and links them into the crate |
| `xtensa-esp8266-none-elf.json` | Custom Rust target for the ESP8266 |
| `tests/` | Tests that run whole wake cycles in the simulator |
| `sim/` | Simulator: a fake Arduino core and libraries over a modeled world (Wi-Fi, sensor, displays, timing, current draw), plus the benchmark |
| `legacy/main.cpp` | The original C++ firmware, kept for comparison in the benchmark |
| `Makefile`, `build.ps1` | Build entry points (macOS/Linux and Windows): build the crate, prepare it for linking, run PlatformIO |
| `platformio.ini` | PlatformIO board, framework and library settings; links the prepared Rust library |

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

## Configuration

The Wi-Fi credentials, server URL and sleep interval are constants at the top
of `src/lib.rs`: `SSID`, `PASSWORD`, `SERVER` and `SLEEP_US`.

The server receives `GET <SERVER>?t=<temperature>&h=<humidity>`, with both
values rounded to one decimal place.

## Installation

### 1. PlatformIO

Install PlatformIO Core, either with `pipx install platformio` or by
installing the PlatformIO extension for VS Code. PlatformIO downloads the
ESP8266 GCC toolchain and the Arduino core on the first build. No Arduino
libraries are needed: the sensor and display drivers are Rust crates.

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
option. What this project needs is the `esp` Rust toolchain and its
`rust-src` component, which espup installs either way. `rust-toolchain.toml`
selects that toolchain automatically, so you don't need `+esp` or to source
`export-esp.sh`.

Check that the toolchain is installed:

```sh
rustup toolchain list    # should include "esp"
```

## Building and flashing

Build through `make` (macOS/Linux) or `build.ps1` (Windows), not `pio run`
on its own: PlatformIO only links the Rust library, so the library has to be
built first.

| Task | macOS / Linux | Windows (PowerShell) |
|---|---|---|
| Build | `make` | `.\build.ps1` |
| Build and flash over USB | `make upload` | `.\build.ps1 upload` |
| Serial log (115200 baud) | `make monitor` | `.\build.ps1 monitor` |
| Clean | `make clean` | `.\build.ps1 clean` |
| Set up clangd (editor) | `make compiledb` | `.\build.ps1 compiledb` |
| Run the tests | `make test` | `.\build.ps1 test` |
| Benchmark against the original firmware | `make bench` | — (use WSL or Git Bash) |
| Build only the Rust library | `make rust` | — |

The first build runs `pio pkg install` to fetch the ESP8266 GCC toolchain,
because its `ar` is needed to prepare the Rust library. If PowerShell refuses
to run the script, allow local scripts once with
`Set-ExecutionPolicy -Scope CurrentUser RemoteSigned`.

## Editor setup (VS Code)

The C++ shim only compiles with the ESP8266 toolchain, so an editor using
clangd (for example the VS Code clangd extension) shows errors such as
`'Arduino.h' file not found` until it knows the build flags. Run:

```sh
make compiledb            # Windows: .\build.ps1 compiledb
```

This writes `compile_commands.json` and `.clangd` (both ignored by git, since
they contain paths on your machine). Then restart clangd: in VS Code, run
**clangd: Restart language server** from the command palette. Re-run it after
changing `platformio.ini` or the library list.

clang can't target Xtensa, so `.clangd` makes it parse the code as 32-bit ARM
with the ESP8266 GCC headers. That is accurate enough for navigation and
errors, but the PlatformIO build is the source of truth.

For the Rust code, use the rust-analyzer extension. `.vscode/settings.json`
makes it analyze with stable Rust on the host, the same way the tests build
the crate, so it works without the `esp` toolchain.

## Tests

```sh
make test                 # Windows: .\build.ps1 test
```

The tests need only stable Rust and a C++ compiler; no board and no `esp`
toolchain. On the host, `build.rs` compiles the simulator in `sim/` together
with the real `src/rust_shim.cpp`, so the tests exercise the same Rust code and
the same shim as the firmware, against a fake Arduino core with a virtual
clock. A whole wake cycle runs in about a millisecond.

| File | Covers |
|---|---|
| `tests/wake_cycle.rs` | Whole wake cycles: scan vs cached access point, Wi-Fi overlapping the sensor warm-up, stale cache fallback, timeouts, no network, failed sensor reads, server errors, upload URL, radio and OLEDs off before sleep |
| `tests/wifi_cache.rs` | CRC-32 and the access-point cache in RTC memory: round trip, clearing, corruption |
| `tests/display.rs` | What the OLEDs show (compared pixel by pixel with the controller's memory), including rounding, negative values, failed reads and power-save mode |
| `tests/dht22.rs` | The DHT22 driver against the sensor's single-wire protocol: values, negative temperatures, range limits, no answer, read duration |

The simulator's default scenario: the access point is on channel 6; a full
scan, association and DHCP take 3 s together; a cached channel and BSSID skip
the 2 s scan; HTTP takes 0.4 s; the sensor reads 21.5 °C and 48.2 %. Tests
change it through the `sim_*` functions in `sim/world.h`.

## Simulator benchmark

No emulator runs ESP8266 firmware or models its power use, so `make bench`
compares builds in the simulator instead. It runs 20 wake cycles each of the
original C++ firmware (`legacy/main.cpp`, compiled unchanged against the fake
Arduino core) and the Rust firmware (through `rust_shim.cpp`), keeping RTC
memory between cycles like real deep sleep, and estimates battery life from
the timing and current model in `sim/model.h`:

```
NodeMCU as built (board draws ~10 mA asleep, plus any OLEDs left lit)
build        awake (ms)    awake (mA·s)  cycle (mA·s)       avg (mA)  battery (d)
original           5525            331.1          931.1          26.21          2.7
rust               2569            211.5          511.5          15.71          4.5

Bare ESP-12F, no OLEDs (only the ESP8266 draws current asleep)
build        awake (ms)    awake (mA·s)  cycle (mA·s)       avg (mA)  battery (d)
original           5525            275.9          276.5           7.78          9.1
rust               2569            185.8          186.4           5.72         12.4
```

The Rust firmware is awake for half as long and uses about a third less
energy per wake. That comes from what it does, not from the language: Wi-Fi
connects during the sensor warm-up, and the cached access point skips the
scan. On a NodeMCU the bigger win is switching the OLEDs off during sleep
(`DISPLAYS_OFF_DURING_SLEEP`): the 30 s of sleep dominate, and lit OLEDs add
to the board's own ~10 mA for all of it. On bare hardware without OLEDs, the
shorter wake alone gives about a third more battery life.

The battery estimate uses
`days = capacity × usable / average current / 24`, where `usable` (0.85 by
default) accounts for regulator losses and the battery's discharge curve.

These are model estimates, not measurements: compare the builds with each
other, not with a real battery. Tune the model with `CYCLES`, `BATTERY_MAH`, `USABLE` and
the `SIM_*` variables documented in `sim/bench.sh` and `sim/main.cpp`, e.g.
`SIM_DHCP_MS=1500 make bench`.

## How it works

- **Custom target.** Rust has no built-in ESP8266 target, so
  `xtensa-esp8266-none-elf.json` defines one (LLVM CPU `esp8266`), and the
  build compiles `core` from source for it (`-Z build-std=core`).
- **No compare-and-swap.** The ESP8266 CPU has no atomic compare-and-swap
  instructions, so the target spec disables them and Embassy falls back to
  critical sections. `src/arduino.rs` implements those by masking interrupts.
- **Embassy on the Arduino core.** `src/arduino.rs` provides the time driver
  (backed by `micros64()`) and `src/runtime.rs` a run loop for Embassy's raw
  executor. When no task is ready, the loop calls `delay()`, which hands
  control back to the SDK so Wi-Fi and the watchdog keep running.
- **Sensor and displays in Rust.** `src/gpio.rs` drives open-drain pins by
  calling the Arduino core's C functions (`pinMode`, `digitalWrite`,
  `digitalRead`, `delayMicroseconds`) directly, so no shim is involved.
  `src/i2c.rs` bit-bangs I²C on top of them for the OLEDs. The DHT22 read
  masks interrupts for its ~5 ms because the sensor's pulses are only
  26–70 µs long. The OLED text uses embedded-graphics' built-in fonts (6x10
  and 10x20) instead of the original u8g2 fonts.
- **FFI.** The crate is compiled as a static library (`no_std` on the
  ESP8266; on the host it uses `std` so the tests can link it). `src/rust_shim.cpp`
  exposes Wi-Fi, HTTP and system functions as `extern "C"`.
  Arduino's `setup()` calls `envmonitor_main()` in Rust, which never returns:
  it ends in deep sleep. When the board gets an IP address, the Wi-Fi "got IP"
  callback signals Rust.
- **Code in flash.** The Arduino linker script places code in flash only for
  files named `*.c.o` / `*.cpp.o`; everything else goes into the 32 KB IRAM.
  The build therefore unpacks the Rust library, renames its objects to `*.c.o`
  and repacks it as `target/flash/libenvmonitor_flash.a`, which
  `platformio.ini` links with `-lenvmonitor_flash`.

## Power usage

Each wake cycle is kept short:

- Wi-Fi starts connecting before the 2 s DHT22 warm-up, and Embassy runs the
  two concurrently.
- After a successful connection, the access point's channel and BSSID are
  cached in RTC memory, which survives deep sleep. The next wake connects
  straight to that access point without scanning. If it doesn't answer within
  5 s, the firmware does a full scan instead.
- `WiFi.persistent(false)` stops the firmware rewriting the Wi-Fi config to
  flash on every boot.
- The Wi-Fi connection gives up after 10 s and HTTP requests after 5 s.
- The serial log reports how long the connection and the whole wake took.
- `DISPLAYS_OFF_DURING_SLEEP` (on by default, in `src/lib.rs`) puts both
  OLEDs in power-save mode before deep sleep; lit, they keep drawing current
  the whole time. The trade-off: the reading is only visible while the device
  is awake (2–3 s of every ~32 s cycle). Set it to `false` to keep the screens
  on.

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

## Removing the remaining C++

What's left in C++ is `src/rust_shim.cpp`: Wi-Fi, HTTP, RTC memory, deep
sleep and the startup entry point, all on top of the Arduino core. The
ESP8266's Wi-Fi radio and MAC exist only as Espressif's closed binary
libraries (libpp, libnet80211, libwpa, libphy, libmain), so some compiled C
always stays. The realistic goal is no C/C++ *source* in this repo. The
options, researched in December 2026:

1. **Keep the shim** (current). Low effort and low risk.
2. **Rust on the NONOS SDK blobs, keeping lwIP as a prebuilt library.** Rust
   provides what the Arduino core provides today: the startup sequence
   (`user_init`, RF calibration sector, PHY init data), the heap functions
   the blobs call (`pvPortMalloc` and friends), and the glue to the SDK's
   timer/task callback model. Rough estimate: 2–4 weeks, medium-to-high
   risk. No open-source project does this today.
3. **As option 2, with smoltcp instead of lwIP**, by porting the ~800-line
   link layer the Arduino core uses
   ([esp82xx-nonos-linklayer](https://github.com/d-a-v/esp82xx-nonos-linklayer))
   to Rust. Only Espressif's blobs remain C. Another 2–4 weeks; high risk,
   no prior art.

The existing Rust ESP8266 crates are all stale: `esp8266-hal` is archived
(2024), `xtensa-lx-rt` dropped ESP8266 support in 0.17, and espflash dropped
it in 3.0. ESP8266_RTOS_SDK has no Rust support and keeps FreeRTOS in C.

## Troubleshooting

- **`toolchain 'esp' is not installed`**: run `espup install --targets esp32`
  (installation step 2).
- **Errors about the target JSON** (unknown or invalid fields): the target
  spec format changes between Rust releases. Compare
  `xtensa-esp8266-none-elf.json` with the output of
  `rustc +esp -Z unstable-options --print target-spec-json --target xtensa-esp32-none-elf`
  and copy over any renamed fields, keeping `"cpu": "esp8266"` and
  `"atomic-cas": false`.
- **`section .text1 will not fit in region iram1_0_seg`**: Rust code ended up
  in IRAM. Check that `target/flash/objects` contains `*.c.o` files.
- **`cannot find -lenvmonitor_flash`**: the Rust library wasn't built. Run
  `make` / `.\build.ps1` instead of `pio run`.
- **Board doesn't wake from deep sleep**: check the D0 → RST wire.
- **Wi-Fi never connects**: check the credentials. The ESP8266 supports
  2.4 GHz networks only.
