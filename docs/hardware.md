# Hardware

## Parts

- NodeMCU v2 (ESP-12E/F module on a board with USB-UART and a 3.3 V regulator)
- DHT22 (AM2302) temperature and humidity sensor
- Two SSD1306 128x32 OLEDs with an I²C interface (address 0x3C)
- A jumper wire from D0 to RST
- A battery, e.g. a Li-ion cell into the board's VIN pin, or a USB power bank

## Wiring

| Part | Signal | NodeMCU pin | GPIO |
|---|---|---|---|
| DHT22 | data | D6 | 12 |
| OLED 1 (temperature) | SCL | D7 | 13 |
| OLED 1 (temperature) | SDA | D5 | 14 |
| OLED 2 (humidity) | SCL | D2 | 4 |
| OLED 2 (humidity) | SDA | D1 | 5 |
| Deep-sleep wake-up | D0 → RST | D0 | 16 |

Power all three modules from the board's 3V3 pin and GND.

Each OLED has its own pair of pins, and both I²C buses are bit-banged in
software, so both displays can keep the default address 0x3C.

### D0 → RST

Deep sleep ends with the RTC pulling GPIO16 (D0) low. That only resets, and
so wakes, the chip if D0 is wired to RST. Without the wire the board sleeps
forever after the first cycle.

The wire can stop the USB upload from resetting the chip into the
bootloader. If `make upload` fails to connect, remove the wire while flashing
and put it back afterwards.

### Pull-ups

The DHT22's data line and both I²C buses are open-drain: the ESP8266 and the
devices only ever pull a line low, and a pull-up brings it back high. The
firmware does what the original firmware's libraries did: it turns on the
ESP8266's internal pull-up whenever it lets go of a line (`INPUT_PULLUP`),
and switches the pin to an output only to pull it low. So **no external
resistors are required**, and a board that worked with the original
firmware works with this one.

The internal pull-ups are weak (roughly 30–100 kΩ), which is enough on a
breadboard with short wires but makes the edges slow. External pull-ups to
3.3 V make the lines more robust, especially with longer wires:

- **DHT22:** 4.7–10 kΩ between data and VCC. Three-pin breakout boards have
  one; a bare four-pin sensor doesn't.
- **OLEDs:** 4.7–10 kΩ on SCL and SDA. Most SSD1306 modules have them on
  board.

To check whether a module has them, see
[Preparing and flashing the board](flashing.md#3-check-the-wiring).

If the lines can't be pulled high, the sensor read fails (`T: -- C` on the
display) and the OLEDs stay dark. The firmware keeps going either way:
display errors are ignored, and a failed read only skips the upload.

## Power

What the board draws in deep sleep matters most, since the device sleeps
for about 30 s of every ~32 s cycle (see [Power](power.md)):

| Setup | Deep-sleep current (typical) |
|---|---|
| NodeMCU as is (USB-UART chip, AMS1117 regulator, power LED) | ~10 mA |
| ESP-12F on its own board with a low-quiescent regulator (MCP1700, HT7333) | ~20 µA |
| Each lit SSD1306 (built with `DISPLAYS_ON_DURING_SLEEP=1`) | ~5 mA more |

These are typical published figures, and what the simulator's model uses,
not measurements of this build. Measure your own board with a multimeter in
series with the battery.

## First run on a real board

The firmware builds, links and passes its tests in the simulator, but hasn't
run on hardware yet. The simulator defines the same C functions as the SDK,
lwIP and the Arduino core, but it can't confirm that the firmware's
declarations match the real ones byte for byte, or that the timing-critical
code is fast enough. Check these in order; each step only needs the previous
ones to work.

1. **Boot and serial.** Flash it ([Preparing and flashing the board](flashing.md)),
   then `make monitor`. The first line,
   `Connecting to WiFi (...)`, shows that `setup()` runs, the UART works and
   the Embassy executor polls its task. If nothing shows up, check the baud
   rate (115200) and look for a `panic:` line.

2. **Displays.** Both OLEDs should show a status line within a fraction of a
   second ("Connecting WiFi..." and "Reading DHT22..."). That proves the
   pin handling and the bit-banged I²C, and that the panels ACK at 0x3C.
   If one stays dark, check that SDA and SCL aren't swapped. If both work
   only sometimes, add external pull-ups (the internal ones are weak).

3. **Sensor.** After 2 s the displays should show the reading. `T: -- C`
   means the DHT22 didn't answer or the checksum failed: check the wiring
   first, then try an external pull-up, then look at the timing (the read
   relies on `delayMicroseconds` being accurate with interrupts masked).

4. **Wi-Fi.** `WiFi connected in N ms`. This exercises the riskiest FFI: the
   `station_config` (112 bytes) and `System_Event_t` (44 bytes) layouts in
   `src/platform/ffi.rs`, and the call order in `src/net/wifi.rs`. If it never
   connects with the right credentials, compare those structs with
   `user_interface.h` from the Arduino core's NONOS SDK
   (`~/.platformio/packages/framework-arduinoespressif8266/tools/sdk/include/`).

5. **Upload.** `HTTP Response code: 200`. This exercises lwIP's raw TCP API
   and its callbacks in `src/net/http.rs`. `HTTP request failed: Dns` points
   at DNS, `Tcp(-4)` at routing, `Timeout` at the server or the TCP callbacks.

6. **Deep sleep and the cache.** The log line `Awake for N ms. Going to deep
   sleep for 30 s...`, then a new boot 30 s later that logs
   `Connecting to WiFi (cached channel N)` and connects in about a third of
   the time. That proves deep sleep, the D0 → RST wire and RTC memory.

7. **Power.** With a meter in series with the battery, check the sleep
   current against the table above, and that the OLEDs go dark during sleep.
   Measured awake times and currents can replace the simulator's estimates:
   see [Benchmark](benchmark.md#tuning-the-model).

When something fails on the board but not in the simulator, add the case to
the simulator and to a test once you've found the cause, so it stays fixed.
