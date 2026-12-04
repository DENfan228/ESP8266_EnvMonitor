# Coming from the original firmware

The Rust firmware is a drop-in replacement for the original C++ firmware
(kept in `legacy/`) on the same board: same wiring, same server, same
readings. This page lists what stays the same, what's different, and how
to get the original behavior back where you want it.

> The Rust firmware hasn't run on a real board yet. Everything below comes
> from the code of both versions and the simulator; the
> [first-run checklist](hardware.md#first-run-on-a-real-board) confirms it
> on hardware.

## What stays the same

- **The board and its settings.** `nodemcuv2` on the same `espressif8266`
  platform and Arduino core, 115200 baud for upload and the serial monitor.
- **The wiring.** DHT22 on D6, the temperature OLED on D7/D5 (SCL/SDA), the
  humidity OLED on D2/D1, D0 wired to RST. Nothing to rewire.
- **Pull-ups.** Both versions use the ESP8266's internal pull-ups on the
  sensor and display lines, so a board that worked without pull-up
  resistors still does.
- **What the server receives.** `GET /update?t=<°C>&h=<%>` on
  `DENfan.pythonanywhere.com`, port 80, both values with one decimal place.
  The server needs no changes.
- **When it uploads.** Only when Wi-Fi is connected and the sensor read
  worked; otherwise it logs `WiFi Connection failed or Sensor Error!` and
  sleeps.
- **The cycle.** Wake, read, show, upload, deep-sleep for 30 s.
- **The limits.** Wi-Fi gives up after 10 s, the HTTP request after 5 s.
- **What the screens show.** "Connecting WiFi..." and "Reading DHT22..."
  in a 6x10 font while starting (the very same one with `U8G2_FONTS=1`),
  then `T: 21.5 C` and `H: 48.2 %` in the same place, or `T: -- C` /
  `H: -- %` when the read fails.

## What's different

| | Original | Rust firmware | To get the original behavior |
|---|---|---|---|
| Screens during deep sleep | Stay lit, showing the last reading | Off (power-save) | Build with `DISPLAYS_ON_DURING_SLEEP=1` |
| Font of the reading | U8g2 logisoso16 | embedded-graphics 10x20 | Build with `U8G2_FONTS=1` |
| Order of work | Read the sensor (2 s warm-up), then connect | Connect during the warm-up | — |
| Finding the network | Full scan every wake | Full scan on the first wake, then straight to the cached access point | — |
| Time awake | ~5.5 s | ~3.4 s first wake, then ~2.5 s | — |
| Wi-Fi credentials | Saved to flash whenever they change (`WiFi.persistent`) | Kept in RAM only | — |
| RTC memory | Unused | First 12 bytes of user RTC memory hold the access-point cache | — |
| Serial log | See below | See below | — |
| HTTP headers | `User-Agent: ESP8266HTTPClient`, plus a few more | `User-Agent: ESP8266`, `Host`, `Connection: close` only | — |
| On a crash | Exception dump, then a restart | `panic: <message>`, then deep sleep | — |

The build options are described in
[Getting started](getting-started.md#build-options). With both on,
the screens look and behave like the original's, and only the faster wake
and the lower awake current remain.

### Screens during deep sleep

This is the one difference you'll notice straight away. The original never
switched the OLEDs off, so the last reading stayed on screen during the 30 s
of sleep. The Rust firmware puts them in power-save mode before sleeping,
so the reading is only visible for the 2–3 s the device is awake.

That saves about 10 mA for the 30 s of sleep, the biggest single saving on
a NodeMCU (see [Power](power.md)). If the screens are there to be read at
any moment, build with `DISPLAYS_ON_DURING_SLEEP=1`.

### Serial log

Original:

```
Connecting to WiFi: test_qubik
......
Sending request to: http://DENfan.pythonanywhere.com/update?t=21.5&h=48.2
HTTP Response code: 200
Going to deep sleep for 30s...
```

Rust firmware:

```
Connecting to WiFi (full scan)
WiFi connected in 3013 ms
Sending request to: http://DENfan.pythonanywhere.com/update?t=21.5&h=48.2
HTTP Response code: 200
Awake for 3414 ms. Going to deep sleep for 30 s...
```

A failed upload logs `Error code: -1` (or another negative code) in the
original and `HTTP request failed: <reason>` in the Rust firmware, with
reasons listed in [Troubleshooting](troubleshooting.md#http-request-failed-).
Anything that parses the log needs adjusting; the server sees no difference.

### Left over from the original firmware

The original saved the Wi-Fi credentials in the SDK's area of the flash.
Flashing the Rust firmware doesn't remove them, and the Rust firmware never
reads them: it sets the credentials from `src/config.rs` on every wake. To
remove them, [erase the flash](flashing.md#erasing-the-flash) before flashing.

## Switching

- **To the Rust firmware:** follow [Preparing and flashing the board](flashing.md).
  No erase, no rewiring.
- **Back to the original:** `make legacy-upload` (Windows:
  `.\build.ps1 legacy-upload`). See
  [Going back to the original firmware](flashing.md#going-back-to-the-original-firmware).

Both directions are safe to repeat. Neither firmware depends on anything
the other leaves behind: the original doesn't use RTC memory, and the Rust
firmware ignores the Wi-Fi settings saved in flash and checks its RTC cache
with a CRC.
