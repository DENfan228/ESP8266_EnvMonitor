# Troubleshooting

## Build

### `toolchain 'esp' is not installed`

Install it with `espup install --targets esp32` (see
[Getting started](getting-started.md#2-install-rust-and-the-esp-toolchain)).

### `.json target specs require -Zjson-target-spec`

Build through `make` or `build.ps1`, which pass it, not `cargo build`
directly.

### Errors about the target JSON (unknown fields, data layout mismatch)

The target spec format changes between Rust releases. Compare
`xtensa-esp8266-none-elf.json` with
`rustc +esp -Z unstable-options --print target-spec-json --target xtensa-esp32-none-elf`
and copy over renamed fields or the new `data-layout`, keeping
`"cpu": "esp8266"` and `"atomic-cas": false`.

### `duplicate lang item` or `can't find crate for std`

`-Z build-std` ended up in a `.cargo/config.toml`. It belongs only in the
ESP8266 build command; on the host it clashes with the prebuilt `std`.

### `undefined reference to __atomic_load_4` (or another `__atomic_*`)

A new atomic width or operation is in use. Add it to the `atomics` module
in `src/platform/sync.rs`. Compare-and-swap operations can't be added this
way; use a critical section instead.

### `section .text1 will not fit in region iram1_0_seg`

Rust code ended up in IRAM. Check that `target/flash/objects` holds
`*.c.o` files and that `platformio.ini` links `-lenvmonitor_flash` (see
[Architecture](architecture.md#code-in-flash)).

### `cannot find -lenvmonitor_flash` or `Nothing to build`

The Rust library or the PlatformIO placeholder wasn't built. Run `make` or
`.\build.ps1` instead of `pio run`.

### `xtensa-lx106-elf-ar: No such file or directory`

The PlatformIO toolchain isn't installed yet. `make` runs `pio pkg install`
for it; if `pio` isn't on your `PATH`, pass it: `make PIO=/path/to/pio`.

### PowerShell won't run `build.ps1`

`Set-ExecutionPolicy -Scope CurrentUser RemoteSigned`, once.

### rust-analyzer shows nothing, or errors for the `esp` toolchain

Open the repository root (where `Cargo.toml` is) in VS Code.
`.vscode/settings.json` runs rust-analyzer with stable Rust; reload the
window after changing it.

## Tests and benchmark

### Tests fail randomly when run together

A test forgot `let _sim = sim();`, or dropped the guard early (`let _ =
sim();` drops it immediately). The simulator is global; see
[Simulator and tests](testing.md#writing-a-test).

### `future did not complete within 600 simulated seconds`

The firmware is waiting for something the simulator never delivers, such
as an event that isn't scheduled, or a loop that never yields.

### `make bench` can't find `legacy-baseline`

Fetch the tags: `git fetch --tags`. The original firmware is built from
that tag.

## On the board

### `make legacy-upload` fails to download libraries

The original firmware's first build downloads Adafruit DHT and U8g2 from
the PlatformIO registry, so it needs internet access once.

### The screens go dark between readings

That's the default: they're put in power-save mode during deep sleep to
save battery. Build with `DISPLAYS_ON_DURING_SLEEP=1` to keep them lit
([build options](getting-started.md#build-options)).

### Upload fails to connect

Remove the D0 → RST wire while flashing, and close anything else using the
port (the serial monitor). Some boards also need the FLASH button held while
the upload starts. More in
[Preparing and flashing the board](flashing.md#5-flash).

### Garbage on the serial monitor at boot

The ROM's boot messages at 74880 baud. The firmware's lines follow at
115200.

### `panic: ...` on the serial port

The firmware panicked and went to deep sleep; the message says where.

### The board doesn't wake from deep sleep

Check the D0 → RST wire.

### Wi-Fi never connects

Check `SSID` and `PASSWORD` in `src/config.rs`. The ESP8266 supports
2.4 GHz networks only. If the credentials are right, see step 4 of the
[first-run checklist](hardware.md#first-run-on-a-real-board).

### Every wake does a full scan

The cache is only written after a successful connection, and RTC memory
is lost on power loss or a reset with the RST button. If it still happens,
the cached access point isn't answering within 5 s, e.g. because the
network uses several access points with the same SSID.

### Displays show `T: -- C` / `H: -- %`

The DHT22 read failed: check the wiring on D6 and the sensor's power. The
firmware uses the ESP8266's internal pull-up; if the wires are long, or the
read fails only sometimes, add a 4.7–10 kΩ resistor between data and 3.3 V.
Nothing is uploaded on a failed read.

### A display stays dark

Check its wiring (SCL and SDA aren't swapped) and 3.3 V supply, and that
it's an I²C module at address 0x3C. If it works only sometimes, add
external pull-ups on SCL and SDA.

### `HTTP request failed: ...`

`Dns`: the host name didn't resolve. `Tcp(n)`: lwIP error `n` (-4 no route,
-13 aborted, -14 reset, -15 closed). `NoStatus`: the server closed the
connection without answering. `Timeout`: no status line within 5 s.
`TooLong`: the host or the path don't fit the request buffers.
