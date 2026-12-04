# Getting started

You need:

- **PlatformIO Core**, which brings the ESP8266 GCC toolchain, the Arduino
  core and the upload tool.
- **Rust with Espressif's `esp` toolchain**, which can compile for the
  ESP8266's Xtensa CPU.
- **Stable Rust**, for the tests and the simulator (rustup installs it with
  Rust).
- For the benchmark only: **git** and a **C++ compiler** (to build the
  original firmware from its tag).

## 1. Install PlatformIO

Either:

```sh
pipx install platformio
```

or install the PlatformIO extension for VS Code, which bundles PlatformIO
Core. Check that `pio` is on your `PATH`:

```sh
pio --version
```

The first firmware build runs `pio pkg install`, which downloads the
`espressif8266` platform, the Xtensa GCC toolchain and the Arduino core into
`~/.platformio`. No Arduino libraries are used.

## 2. Install Rust and the `esp` toolchain

The stock Rust compiler can't target the ESP8266. Espressif's fork of Rust
can, and `espup` installs it as a rustup toolchain called `esp`:

```sh
# Rust itself, if you don't have it yet
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# espup, then the Xtensa-enabled toolchain
cargo install espup --locked
espup install --targets esp32
```

espup has no ESP8266 option, so `--targets esp32` stands in for it. This
project only needs the `esp` toolchain and its `rust-src` component, which
espup installs either way. `rust-toolchain.toml` selects the toolchain, so you
don't need `cargo +esp` or `source export-esp.sh`.

```sh
rustup toolchain list    # should list "esp"
```

On Windows, install Rust with `rustup-init.exe` from <https://rustup.rs>, then
run the same `cargo install espup --locked` and `espup install --targets esp32`.

## 3. Configure

Everything you'd normally change is a constant in `src/config.rs`:

| Constant | Default | Meaning |
|---|---|---|
| `SSID`, `PASSWORD` | `test_qubik` / `12345678` | The Wi-Fi network (2.4 GHz only) |
| `SERVER_HOST` | `DENfan.pythonanywhere.com` | Server to send readings to (port 80, plain HTTP) |
| `SERVER_PATH` | `/update` | Request path |
| `SLEEP_US` | `30_000_000` (30 s) | Deep sleep between readings |
| `WIFI_TIMEOUT` | 10 s | Longest wait for an IP address |

### Build options

Two behaviors are chosen when building rather than in `src/config.rs`, so
you can switch them without editing code. Both are off by default:

| Option | `make` | `build.ps1` | Effect |
|---|---|---|---|
| Screens on during sleep | `DISPLAYS_ON_DURING_SLEEP=1` | `-DisplaysOnDuringSleep` | Keep the OLEDs lit through deep sleep, so the last reading stays visible, as with the original firmware. Costs ~5 mA per display for the whole sleep ([Power](power.md)). |
| Original fonts | `U8G2_FONTS=1` | `-U8g2Fonts` | Draw the text with the original firmware's U8g2 fonts (6x10 and logisoso16) instead of embedded-graphics' (6x10 and 10x20). Uses ~2.5 KB more RAM. |

Pass them to every command that builds, for example:

```sh
make upload DISPLAYS_ON_DURING_SLEEP=1 U8G2_FONTS=1
make test DISPLAYS_ON_DURING_SLEEP=1
```

```powershell
.\build.ps1 upload -DisplaysOnDuringSleep -U8g2Fonts
```

They're Cargo features (`displays-on-during-sleep`, `u8g2-fonts` in
`Cargo.toml`), so `cargo build --features ...` and `cargo test --features ...`
work too. `src/config.rs` exposes the first one as
`DISPLAYS_OFF_DURING_SLEEP`.

### What the server receives

Every wake cycle with a successful sensor read and Wi-Fi connection sends:

```http
GET /update?t=21.5&h=48.2 HTTP/1.1
Host: DENfan.pythonanywhere.com
User-Agent: ESP8266
Connection: close
```

`t` is the temperature in °C and `h` the relative humidity in %, both with
one decimal place. The firmware only reads the response's status line (it
logs the code) and gives up after 5 s. There is no HTTPS and no retry: a
failed upload is logged and the next reading comes on the next wake.

## 4. Build

| Task | macOS / Linux | Windows (PowerShell) |
|---|---|---|
| Build the firmware | `make` | `.\build.ps1` |
| Build and flash over USB | `make upload` | `.\build.ps1 upload` |
| Serial log (115200 baud) | `make monitor` | `.\build.ps1 monitor` |
| Run the tests | `make test` | `.\build.ps1 test` |
| Benchmark against the original firmware | `make bench` | — (use WSL or Git Bash) |
| Clean | `make clean` | `.\build.ps1 clean` |

Always build through `make` or `build.ps1`, not `pio run` alone. They:

1. build the Rust crate for the ESP8266 as a static library
   (`cargo build --release --lib -Z build-std=core -Z json-target-spec --target xtensa-esp8266-none-elf.json`),
2. repack it as `target/flash/libenvmonitor_flash.a` so its code goes into
   flash (see [Architecture](architecture.md#code-in-flash)),
3. write the placeholder `target/pio/placeholder.S` PlatformIO needs,
4. run PlatformIO, which compiles the Arduino core and links the firmware.

A successful build ends with PlatformIO's memory summary; at the time of
writing about 55% of RAM and 32% of flash.

If PowerShell refuses to run `build.ps1`, allow local scripts once:

```powershell
Set-ExecutionPolicy -Scope CurrentUser RemoteSigned
```

## 5. Flash

Connect the NodeMCU over USB, take the D0 → RST wire off, run `make upload`
(or `.\build.ps1 upload`), and put the wire back.

[Preparing and flashing the board](flashing.md) covers this step in
detail: USB drivers and ports, backing up the current firmware, checking the
wiring, upload problems, and going back to the original firmware. If the
board runs the original firmware now, see also
[Coming from the original firmware](migrating.md).

## 6. Watch it run

`make monitor` opens the serial port at 115200 baud. A first wake (no cached
access point) logs:

```
Connecting to WiFi (full scan)
WiFi connected in 3013 ms
Sending request to: http://DENfan.pythonanywhere.com/update?t=21.5&h=48.2
HTTP Response code: 200
Awake for 3414 ms. Going to deep sleep for 30 s...
```

After that, the wakes connect straight to the cached access point:

```
Connecting to WiFi (cached channel 6)
WiFi connected in 1018 ms
...
```

These lines come from the simulator; on a real board the times depend on your
network. Without a network in range, or if the sensor read fails:

```
Connecting to WiFi (full scan)
WiFi Connection failed or Sensor Error!
Awake for 10000 ms. Going to deep sleep for 30 s...
```

The ESP8266's ROM also prints a line of boot messages at 74880 baud on every
wake; at 115200 they show up as a short burst of garbage before the first
line.

## Editor setup (VS Code)

Install the extensions `.vscode/extensions.json` recommends: rust-analyzer
and PlatformIO. `.vscode/settings.json` makes rust-analyzer analyze the crate
with stable Rust on the host (the way the tests build it), so code
navigation and diagnostics work with or without the `esp` toolchain. Code
under `#[cfg(target_os = "none")]` (the ESP8266-only parts of
`src/platform`) is greyed out there; `make` checks it.
