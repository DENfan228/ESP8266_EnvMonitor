# ESP8266 Environment Monitor

Battery-powered temperature and humidity monitor built on a NodeMCU (ESP8266),
with firmware written entirely in Rust using [Embassy](https://embassy.dev).
Every wake-up it reads a DHT22, shows the values on two 128x32 OLEDs, sends
them to a web server over Wi-Fi, and goes back to deep sleep.

The firmware has no C or C++ source of its own. It calls the C APIs of the
Arduino core, Espressif's NONOS SDK and lwIP directly from Rust; those come
in as prebuilt dependencies through PlatformIO. (The ESP8266's Wi-Fi only
exists as Espressif's closed binary libraries, so some compiled C always
remains under the firmware.) The original C++ firmware is kept in `legacy/`
as a fallback you can flash back at any time; it isn't part of the build.

> **Status:** the firmware builds and links for the ESP8266, and its logic is
> tested in a simulator, but it has not been run on hardware yet. See the
> [first-run checklist](docs/hardware.md#first-run-on-a-real-board).

## Compared with the original firmware

In simulation, with the same timing and current model for both builds
([details](docs/benchmark.md)):

| | Original (C++) | This firmware (Rust) |
|---|---|---|
| Awake per wake | 5.5 s | 2.6 s |
| Battery life, NodeMCU, 2000 mAh | 2.7 days | 4.5 days |
| Battery life, bare ESP-12F without OLEDs | 9.1 days | 12.4 days |

The gain comes from what the firmware does, not from the language: Wi-Fi
connects during the sensor's 2 s warm-up, a cached access point skips the
scan, and the OLEDs are switched off during deep sleep
([Power](docs/power.md)).

## Quick start

Install [PlatformIO](https://platformio.org) and Rust with Espressif's `esp`
toolchain:

```sh
pipx install platformio
cargo install espup --locked
espup install --targets esp32     # installs the "esp" toolchain; ESP8266 included
```

Set your Wi-Fi and server in `src/config.rs`, wire the board (D0 to RST is
required for waking up; take it off while flashing), then:

| Task | macOS / Linux | Windows (PowerShell) |
|---|---|---|
| Build the firmware | `make` | `.\build.ps1` |
| Build and flash over USB | `make upload` | `.\build.ps1 upload` |
| Serial log (115200 baud) | `make monitor` | `.\build.ps1 monitor` |
| Run the tests (stable Rust only) | `make test` | `.\build.ps1 test` |
| Benchmark against the original | `make bench` | — (use WSL or Git Bash) |
| Flash the original C++ firmware back | `make legacy-upload` | `.\build.ps1 legacy-upload` |

Build options, for any command that builds:

| Option | `make` | `build.ps1` |
|---|---|---|
| Keep the screens lit during sleep, like the original | `DISPLAYS_ON_DURING_SLEEP=1` | `-DisplaysOnDuringSleep` |
| Use the original firmware's U8g2 fonts | `U8G2_FONTS=1` | `-U8g2Fonts` |

The full walkthrough is in [Getting started](docs/getting-started.md) and
[Preparing and flashing the board](docs/flashing.md). If the board runs the
original firmware now, see [Coming from the original firmware](docs/migrating.md):
same wiring and same server, but a few differences you'll notice.

## Hardware

| Part | Pin(s) |
|---|---|
| DHT22 data | D6 |
| OLED 1, temperature (SSD1306 128x32, I²C) | SCL = D7, SDA = D5 |
| OLED 2, humidity (SSD1306 128x32, I²C) | SCL = D2, SDA = D1 |
| Deep-sleep wake-up | **D0 wired to RST** |

No external pull-up resistors are required: like the original firmware, it
uses the ESP8266's internal pull-ups. See [Hardware](docs/hardware.md) for
details, power, and the first-run checklist.

## Documentation

| Page | Contents |
|---|---|
| [Getting started](docs/getting-started.md) | Install, configure, build options, build, flash, read the log |
| [Preparing and flashing the board](docs/flashing.md) | USB drivers and ports, backing up, checking the wiring, flashing, going back to the original |
| [Coming from the original firmware](docs/migrating.md) | What stays the same and what's different on the same board |
| [Hardware](docs/hardware.md) | Wiring, pull-ups, power, first run on a real board |
| [Architecture](docs/architecture.md) | The wake cycle, Embassy on the Arduino core, the FFI layer, the build |
| [Simulator and tests](docs/testing.md) | How the simulator works, running and writing tests |
| [Benchmark](docs/benchmark.md) | Rust vs the original firmware, battery estimates, tuning the model |
| [Power](docs/power.md) | Where the energy goes and what else would save battery |
| [Troubleshooting](docs/troubleshooting.md) | Build, test and on-board problems |

## Project layout

| Path | Purpose |
|---|---|
| `src/lib.rs` | Module tree and the Arduino `setup()`/`loop()` entry points |
| `src/config.rs` | Wi-Fi credentials, server, timeouts, sleep interval, OLED power behavior |
| `src/log.rs` | `log!`: formatted lines on the serial port |
| `src/app/` | The wake cycle: Wi-Fi with cache and fallback, sensor and displays, upload, the access-point cache |
| `src/drivers/` | DHT22, OLEDs, open-drain GPIO, bit-banged I²C |
| `src/net/` | Wi-Fi station on the NONOS SDK, HTTP GET on lwIP |
| `src/platform/` | C API declarations, Embassy executor and time driver, critical sections and atomics, serial / RTC memory / deep sleep, panic handler |
| `src/sim/` | Host only: the simulator, which defines those C functions over a simulated world |
| `tests/` | Tests that run the firmware in the simulator |
| `sim/` | Benchmark runner and script |
| `docs/` | Documentation |
| `legacy/` | The original C++ firmware, a PlatformIO project of its own (`make legacy-upload`) |
| `xtensa-esp8266-none-elf.json` | Custom Rust target for the ESP8266 |
| `Makefile`, `build.ps1` | Build entry points (macOS/Linux and Windows) |
| `platformio.ini` | Board and Arduino core; links the Rust library |
