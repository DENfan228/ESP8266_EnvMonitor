# Preparing and flashing the board

This page takes a NodeMCU from "on the desk" to "running this firmware":
connecting it, backing up what's on it, checking the wiring, flashing, and
going back to the original firmware if you need to. It assumes the tools
from [Getting started](getting-started.md) are installed.

If the board already runs the original firmware, read
[Coming from the original firmware](migrating.md) too: the wiring stays the
same, but a few things behave differently.

All commands run from the repository root.

## 1. Connect the board

1. **Use a data cable.** Many micro-USB cables only carry power. If the
   computer doesn't notice the board, try another cable first.
2. **Find the USB-serial chip.** It's the small chip next to the USB
   socket. NodeMCU v2 boards (often labeled "Amica") use a Silicon Labs
   **CP2102**; v3 boards ("LoLin") use a WCH **CH340**. Both work with this
   project's `nodemcuv2` board setting.
3. **Install a driver if needed.** Linux and current macOS have drivers for
   both. On Windows, or if no port shows up, install the vendor's driver:
   Silicon Labs "CP210x VCP" or WCH "CH340/CH341".
4. **Find the port:**

   ```sh
   pio device list
   ```

   | System | Typical port |
   |---|---|
   | macOS | `/dev/cu.usbserial-XXXX`, `/dev/cu.SLAB_USBtoUART`, `/dev/cu.wchusbserialXXXX` |
   | Linux | `/dev/ttyUSB0` |
   | Windows | `COM3` (any `COMn`; see Device Manager → Ports) |

   On Linux, if you get "permission denied", add yourself to the `dialout`
   group (`sudo usermod -aG dialout $USER`), then log out and back in.

PlatformIO picks the port on its own when there's only one. With several,
set it in `platformio.ini` under `[env:nodemcuv2]`:

```ini
upload_port = /dev/cu.usbserial-0001
monitor_port = /dev/cu.usbserial-0001
```

## 2. Back up the current firmware (optional)

To be able to put the board back exactly as it is now, including its Wi-Fi
settings, read the whole flash into a file first. PlatformIO ships esptool,
so there's nothing to install. **Remove the D0 → RST wire** while you do this.

```sh
# Check the connection and the flash size (NodeMCU boards have 4 MB)
pio pkg exec -p tool-esptoolpy -- esptool.py --port PORT flash_id

# Read all 4 MB into a file (about a minute at 460800 baud)
pio pkg exec -p tool-esptoolpy -- esptool.py --port PORT --baud 460800 \
    read_flash 0 0x400000 backup-4mb.bin
```

Replace `PORT` with the port from step 1. If `flash_id` reports a different
size, change `0x400000` to match (`0x100000` for 1 MB, `0x200000` for 2 MB).

To restore the backup later:

```sh
pio pkg exec -p tool-esptoolpy -- esptool.py --port PORT --baud 460800 \
    write_flash 0 backup-4mb.bin
```

Keep the file outside the repository. It can hold your Wi-Fi password.

## 3. Check the wiring

Wire the parts as in [Hardware](hardware.md#wiring). If the board ran the
original firmware, it's already wired correctly. Then check three things:

1. **D0 → RST.** Needed to wake from deep sleep, but take it off while
   flashing (step 5).
2. **Power.** All three modules on 3V3 and GND, not on 5 V (VIN).
3. **Pull-ups (optional).** The firmware turns on the ESP8266's internal
   pull-ups, as the original did, so the board works without external
   resistors. External ones (4.7–10 kΩ) make the lines more robust,
   especially with long wires. To see whether a module has them, measure
   with the board **unpowered** and a multimeter on resistance:

   | Between | Reading | Meaning |
   |---|---|---|
   | DHT22 data and VCC | 4.7–10 kΩ | Has a pull-up |
   | OLED SDA and VCC, SCL and VCC | 4.7–10 kΩ | Has pull-ups |
   | any of the above | open or MΩ | No pull-up: the internal one will be used |

   Three-pin DHT22 boards and most SSD1306 modules have them. A bare
   four-pin DHT22 doesn't.

## 4. Configure and choose build options

Set the Wi-Fi network and server in `src/config.rs`. Then decide on the
build options (see [Getting started](getting-started.md#build-options)):

| Want | macOS / Linux | Windows |
|---|---|---|
| The defaults: screens off during sleep, built-in fonts | `make upload` | `.\build.ps1 upload` |
| The reading visible during sleep, like the original | `make upload DISPLAYS_ON_DURING_SLEEP=1` | `.\build.ps1 upload -DisplaysOnDuringSleep` |
| The original fonts | `make upload U8G2_FONTS=1` | `.\build.ps1 upload -U8g2Fonts` |
| Both, closest to the original | `make upload DISPLAYS_ON_DURING_SLEEP=1 U8G2_FONTS=1` | `.\build.ps1 upload -DisplaysOnDuringSleep -U8g2Fonts` |

## 5. Flash

1. Take the D0 → RST wire off.
2. Run the upload command you chose in step 4. It builds the firmware if
   needed, then writes it. The output ends with `[SUCCESS]`.
3. Put the D0 → RST wire back.

Flashing replaces the old firmware. There's no need to erase the flash
first; see [Erasing the flash](#erasing-the-flash) for when you'd want to.

If the upload fails with `Failed to connect to ESP8266`:

- Check that the D0 → RST wire is off and that nothing else holds the port
  (close `make monitor` and the Arduino IDE).
- Put the chip in bootloader mode by hand: hold **FLASH**, press and release
  **RST**, release **FLASH**, then upload again.
- Lower the speed: set `upload_speed = 57600` in `platformio.ini`.

## 6. Check that it runs

```sh
make monitor            # Windows: .\build.ps1 monitor
```

The upload resets the board, so the first wake may be over before the
monitor opens; press **RST** to start a new one. The first wake after
flashing scans for the network:

```
Connecting to WiFi (full scan)
WiFi connected in 3013 ms
Sending request to: http://DENfan.pythonanywhere.com/update?t=21.5&h=48.2
HTTP Response code: 200
Awake for 3414 ms. Going to deep sleep for 30 s...
```

with your own values and times. Every later wake, whether after 30 s of
sleep or a press of **RST** (both keep RTC memory), should say
`Connecting to WiFi (cached channel N)` and connect faster. Only a power cut
clears the cache.

The firmware hasn't been on a real board before, so on the first flash go
through the [first-run checklist](hardware.md#first-run-on-a-real-board): it
says what each step proves and what to look at if it fails. Exit the
monitor with **Ctrl+C**.

## Going back to the original firmware

The original C++ firmware is kept in `legacy/`, unchanged except for its
comments, as a PlatformIO project of its own. To flash it:

```sh
make legacy-upload      # Windows: .\build.ps1 legacy-upload
```

As with the Rust firmware, take the D0 → RST wire off while flashing. The
first build downloads its Arduino libraries (Adafruit DHT, U8g2). To go
back to the Rust firmware, run `make upload` again.

If you made a backup in step 2, restoring it is the other way back.

## Erasing the flash

Not needed to switch firmware. Erasing wipes the whole flash, including the
Wi-Fi settings the original firmware saved there, and the SDK's RF
calibration data, which it rebuilds on the next boot. Do it when you want a
clean start, or when a board behaves strangely after running other firmware:

```sh
pio run -t erase        # then flash again (step 5)
```
