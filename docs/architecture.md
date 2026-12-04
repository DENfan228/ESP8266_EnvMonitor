# Architecture

The firmware is a single Rust crate. On the ESP8266 it is a `no_std` static
library that the Arduino core links in and calls. On the host it's an
ordinary `std` crate that the tests and the simulator use.

```
┌────────────────────────────── Rust (this repo) ──────────────────────────────┐
│ app       wake cycle: connect ║ measure → upload → disconnect → sleep         │
│ drivers   DHT22, OLEDs (ssd1306 + embedded-graphics), GPIO, bit-banged I²C   │
│ net       Wi-Fi station (NONOS SDK), HTTP GET (lwIP raw TCP)                  │
│ platform  FFI declarations, Embassy executor + time driver, critical          │
│           sections and atomics, serial / RTC memory / deep sleep, panic       │
└──────────────────────────────────┬───────────────────────────────────────────┘
                                   │ extern "C"
┌──────────────────────────────────┴───────────────────────────────────────────┐
│ Prebuilt C, through PlatformIO: Arduino core (startup, heap, pins, UART),    │
│ lwIP 2, Espressif NONOS SDK (Wi-Fi, RTC, sleep: closed binary libraries)     │
└──────────────────────────────────────────────────────────────────────────────┘
```

On the host, `src/sim` takes the bottom layer's place: it defines the same C
functions in Rust (see [Simulator and tests](testing.md)).

## Modules

| Module | Contents |
|---|---|
| `lib.rs` | The module tree; `setup()` and `loop()`, the Arduino entry points |
| `config.rs` | Credentials, server, timeouts, sleep interval, OLED power behavior |
| `log.rs` | `log!`: one formatted line to the serial port, through a 160-byte buffer |
| `app/mod.rs` | `task` (the only Embassy task) and `wake_cycle` |
| `app/connect.rs` | Connecting with the cached access point, falling back to a full scan |
| `app/measure.rs` | Sensor warm-up and read, status and reading on the OLEDs |
| `app/upload.rs` | Building the request path and logging the HTTP outcome |
| `app/wifi_cache.rs` | `WifiCache`: channel and BSSID with a CRC-32, in RTC memory |
| `drivers/gpio.rs` | Open-drain `Pin` (internal pull-up when released) and busy-wait `Delay` as embedded-hal types |
| `drivers/i2c.rs` | Write-only bit-banged I²C master (~100 kHz) |
| `drivers/dht22.rs` | `Dht22::read`, through the `dht-sensor` crate |
| `drivers/display.rs` | `Displays`: both SSD1306s, one line of text each, in embedded-graphics or U8g2 fonts |
| `net/wifi.rs` | `begin`, `wait_for_ip`, `connected_to`, `disconnect` |
| `net/http.rs` | `get(host, path) -> Result<u16, Error>` |
| `platform/ffi.rs` | Every C function, constant and struct the firmware uses |
| `platform/executor.rs` | Embassy's run loop; `block_on` for the host |
| `platform/time.rs` | Embassy's time driver on `micros64()` |
| `platform/sync.rs` | Critical sections and atomic helpers (ESP8266 only) |
| `platform/system.rs` | Serial, RTC memory, deep sleep |
| `platform/panic.rs` | Panic handler (ESP8266 only) |
| `sim/` | The host simulator (host only) |

`app`, `config` and `drivers` are public so the tests can reach them. `net`
and `platform` are private: the tests drive them through the app and observe
the result through the simulator.

## A wake cycle

Every wake is a fresh boot: deep sleep on the ESP8266 ends in a reset. The
Arduino core starts up (including the SDK and lwIP) and calls `setup()`,
which opens the serial port and starts the Embassy executor with a single
task. The task runs `wake_cycle()` and then deep-sleeps; `loop()` is never
reached.

```
t = 0         wifi::init, load WifiCache from RTC memory, init the OLEDs
              ├─ connect_wifi ───────────────────────┐   join(): both run
              │  begin (cached AP or full scan)      │   concurrently
              │  wait_for_ip                         │
              └─ measure ────────────────────────────┤
                 start the 2 s warm-up timer         │
                 draw "Connecting WiFi..." etc.      │
                 wait for the timer, read the DHT22  │
                 draw the reading                    │
t ≈ 1–3 s     ◄──────── both done ───────────────────┘
              store WifiCache (if connected)
              http::get (if connected and the read worked)
              wifi::disconnect(radio off)
              OLEDs to power-save (DISPLAYS_OFF_DURING_SLEEP)
              deep_sleep(SLEEP_US)  →  reset after 30 s
```

### Connecting

`net::wifi::begin` makes the same SDK calls as the Arduino core's
`WiFi.mode(WIFI_STA)` and `WiFi.begin()`: it wakes the radio out of the
forced sleep the core boots in, switches to station mode, sets the config
with `wifi_station_set_config_current` (RAM only, never written to flash) and
calls `wifi_station_connect`.

With a cached access point it also sets the BSSID and calls
`wifi_set_channel`, so the station goes straight to that channel instead of
scanning all thirteen. That saves the ~2 s scan.

`app::connect` gives the cached access point until half of `WIFI_TIMEOUT`
(5 s). If it doesn't answer (moved, switched channel, replaced), the cache is
cleared and the station starts over with a full scan, within the same 10 s
overall limit. After a successful connection the cache is rewritten from
`wifi::connected_to()`, the channel and BSSID the SDK reported.

### The access-point cache

`WifiCache` is 12 bytes at the start of RTC user memory (block 64), which
survives deep sleep but not a power cut:

| Bytes | Field |
|---|---|
| 0–3 | CRC-32 of bytes 4–11 |
| 4 | channel |
| 5–10 | BSSID |
| 11 | padding |

A CRC mismatch (power-on garbage, a cleared cache, corruption) makes
`WifiCache::load` return `None`, and the wake does a full scan.

### Pins, sensor and displays

The DHT22's data line and the two I²C buses are open-drain lines. The
obvious way to drive one, the core's `OUTPUT_OPEN_DRAIN` pin mode, rewrites
the pin's function register and so turns the internal pull-up off; the line
would then need external resistors. `drivers/gpio.rs` does what the original
firmware's libraries (Adafruit DHT, U8g2's software I²C) did instead:

- release (high): `pinMode(pin, INPUT_PULLUP)`: input, internal pull-up on
- pull low: `digitalWrite(pin, LOW)`, then `pinMode(pin, OUTPUT)`: the latch
  is low before the output turns on, so the pin never drives a line high

The DHT22 read (`dht-sensor` crate) runs inside a critical section for its
~5 ms, since the sensor's bits are 26–70 µs pulses and a Wi-Fi interrupt in
the middle would corrupt them. The OLEDs use the `ssd1306` crate over
`drivers/i2c.rs`, a write-only bit-banged I²C master at ~100 kHz; each
display has its own bus, so both keep the default address 0x3C. Text is
drawn with embedded-graphics' fonts, or with the `u8g2-fonts` build option,
with the original firmware's U8g2 fonts through the `u8g2-fonts` crate.

### Uploading

`net::http::get` runs a minimal HTTP/1.1 GET on lwIP's raw TCP API:
`dns_gethostbyname`, `tcp_new`, `tcp_connect`, `tcp_write` of the request,
then reading until the status line (`HTTP/1.1 200 ...`) is complete, and
returns its status code. The whole exchange has a 5 s timeout. Whatever the
outcome, the connection is closed with `tcp_close`, or `tcp_abort` if lwIP
can't close it.

## Embassy on the Arduino core

There is no Embassy HAL for the ESP8266, so the firmware plugs Embassy into
the Arduino core itself.

### The executor

`platform/executor.rs` drives a raw `embassy_executor::raw::Executor`:

```
loop {
    clear PENDING; poll the ready tasks
    wake expired timers; find the next deadline
    if nothing was woken meanwhile:
        delay(min(time to next deadline, 10 ms))
}
```

`delay()` is the Arduino core's: it hands control to the SDK, which runs
Wi-Fi, lwIP and the watchdog in the meantime. That's essential on the NONOS
SDK, which is cooperative: code that never yields starves Wi-Fi and gets
reset by the watchdog. The 10 ms cap bounds how late the executor notices a
wake from an SDK callback.

`__pender`, which Embassy calls whenever a task is woken, just sets
`PENDING`.

### The time driver

`platform/time.rs` implements `embassy_time_driver::Driver`: `now()` is the
core's `micros64()`, and `schedule_wake` puts the waker into an
`embassy_time_queue_utils::Queue`. There's no hardware timer interrupt: the
run loop checks the queue after every poll and sleeps in `delay()` until the
next deadline.

### From C callbacks to async

The SDK and lwIP report events through C callbacks, which run in the SDK's
context, between polls of the executor. Every callback in the firmware
follows the same rule: record what happened in a static (inside a critical
section) and wake whoever is waiting, nothing more.

- `net/wifi.rs`: `on_event` stores the associated access point and signals
  `GOT_IP` (an `embassy_sync::Signal`), which `wait_for_ip` awaits.
- `net/http.rs`: `on_dns_found`, `on_connected`, `on_recv` and `on_err`
  update a static `State` and signal `CHANGED`; the async side waits in
  `wait_for` until the state has what it needs.

Timeouts come from `embassy_time::with_deadline` / `with_timeout` around those
waits, so no callback ever needs a timer of its own.

### Critical sections and atomics

The ESP8266's lx106 core has a single core and no compare-and-swap
instruction, so the target spec sets `"atomic-cas": false` and Embassy uses
critical sections instead. `platform/sync.rs` implements them like the
Arduino core's `xt_rsil(15)`: `rsil 15` masks all interrupts and returns the
previous state; `wsr.ps` + `rsync` restore it.

LLVM still lowers plain atomic loads and stores to `__atomic_load_N` /
`__atomic_store_N` library calls on this core, and the ESP8266 toolchain
doesn't provide them, so `sync.rs` does, as volatile accesses. An aligned
access is atomic on a single core.

On the host, the `critical-section` crate's `std` implementation is used.

## The FFI layer

`platform/ffi.rs` declares every C function, constant and struct the
firmware uses, and nothing else calls `extern "C"` directly. The structs that
cross the boundary by value or pointer mirror the C headers:

- `StationConfig`: `struct station_config` of NONOS SDK 2.2 (112 bytes, no
  channel field)
- `SystemEvent`: `System_Event_t` (44 bytes: the event ID and a union)
- `IpAddr`: lwIP's IPv4 `ip_addr_t`
- `Pbuf`: only the leading fields of `struct pbuf`; the firmware only reads
  `tot_len` and copies data out with `pbuf_copy_partial`
- `TcpPcb`: opaque

The struct sizes are checked at compile time (`const _: () = assert!(...)`).
If you upgrade the Arduino core or its SDK, compare these structs with the
new headers first.

## The build

### The custom target

Rust has no built-in ESP8266 target, so `xtensa-esp8266-none-elf.json`
defines one: LLVM CPU `esp8266` (lx106, call0 ABI), 32-bit atomics without
CAS, and a data layout matching the `esp` toolchain's LLVM. The build compiles
`core` from source for it (`-Z build-std=core`), which needs the `esp`
toolchain's `rust-src` and `-Z json-target-spec`.

`-Z build-std` is passed only in the ESP8266 build command, not in a
`.cargo/config.toml`: on the host it would clash with the prebuilt `std` the
tests use.

### Code in flash

The ESP8266 runs code from flash through a cache. Only the 32 KB of IRAM
holds code that has to be there at all times (interrupt handlers, flash
routines). The Arduino linker script decides which section goes where by
file name: code from objects named `*.c.o` or `*.cpp.o` (and a few named
libraries) goes to flash (`irom0`), everything else to IRAM.

Rust's objects are named `*.o`, so they would all land in IRAM and overflow
it. The build unpacks `libenvmonitor.a`, renames every object to `*.c.o` and
repacks it as `target/flash/libenvmonitor_flash.a`, which `platformio.ini`
links with `-L$PROJECT_DIR/target/flash -lenvmonitor_flash`.

### PlatformIO without sources

PlatformIO refuses to build a project without source files, but this one has
no C or C++. `platformio.ini` points `src_dir` at `target/pio`, where the
build writes an empty assembly file. PlatformIO compiles the Arduino core,
assembles the placeholder, and links everything with the Rust library; the
core's `main` calls the Rust `setup()`.

### Build options

Two Cargo features change the firmware's behavior; `make` and `build.ps1`
turn them on from a variable or a switch
([Getting started](getting-started.md#build-options)):

- `displays-on-during-sleep` sets `config::DISPLAYS_OFF_DURING_SLEEP` to
  `false`.
- `u8g2-fonts` pulls in the `u8g2-fonts` crate and switches
  `drivers::display::draw_text` to it. The font data is constant, but
  constants live in RAM on the ESP8266, so it costs ~2.5 KB of RAM.

### Panics

On the ESP8266, a panic prints `panic: <message>` on the serial port and
deep-sleeps for `SLEEP_US`, so the next wake starts over instead of hanging
with the radio on. The release profile builds with `opt-level = "s"` and LTO.

## The original firmware

`legacy/` holds the original C++ firmware (`main.cpp`, unchanged except for
its comments) as a separate PlatformIO project with its own Arduino
libraries, as a fallback: `make legacy-upload` flashes it. It isn't part of
the Rust build, and the benchmark builds its copy from the
`legacy-baseline` tag.

## Removing the Arduino core too

The firmware still builds on the Arduino core (as a prebuilt dependency) for
startup, the heap, lwIP and the SDK glue. Replacing it with Rust means
providing:

- the startup sequence: `user_init`, the RF calibration sector, PHY init data
- the heap functions the SDK libraries call (`pvPortMalloc` and friends)
- the SDK's timer and task callback model

while still linking lwIP as a prebuilt library. That's roughly 2–4 weeks of
work, with medium-to-high risk and no prior art. Replacing lwIP with smoltcp
(by porting the
[esp82xx-nonos-linklayer](https://github.com/d-a-v/esp82xx-nonos-linklayer)
glue) would add another 2–4 weeks.

The existing Rust ESP8266 crates don't help: they are all stale.
`esp8266-hal` was archived in 2024, `xtensa-lx-rt` dropped ESP8266 support
in 0.17, and espflash dropped it in 3.0.

Some C always remains: the ESP8266's Wi-Fi only exists as Espressif's closed
binary libraries.
