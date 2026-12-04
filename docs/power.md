# Power

The device spends about 30 s of every ~32 s cycle in deep sleep and 2–3 s
awake. Battery life depends on both parts: what the board draws asleep, and
how long and how hard it works while awake.

## Where the energy goes

Per cycle of the Rust firmware in the simulator, averaged over 20 cycles
(see [Benchmark](benchmark.md)):

| Part | NodeMCU as built | Bare ESP-12F, no OLEDs |
|---|---|---|
| Awake, ~2.5 s (CPU, radio, OLEDs while awake) | ~210 mA·s (41%) | ~185 mA·s (99.7%) |
| Asleep, 30 s | ~300 mA·s (59%) | ~0.6 mA·s (0.3%) |

On a NodeMCU, the board's own sleep current (USB-UART chip, regulator, LED)
is the biggest single cost, and nothing in the firmware can change it. On
bare hardware, sleep is nearly free and the wake is everything.

## What the firmware does

- **Wi-Fi connects during the sensor warm-up.** The DHT22 needs 2 s after
  power-up before its first reading. The firmware starts connecting at boot,
  and Embassy runs the connection and the warm-up concurrently (`join`), so
  the wake takes about as long as the slower of the two, not their sum.
- **The access point is cached across deep sleep.** After a successful
  connection, the channel and BSSID go into RTC memory. The next wake
  connects straight to them and skips the ~2 s scan of all channels. If the
  cached access point doesn't answer within 5 s, the cache is dropped and
  the station scans.
- **Nothing is written to flash.** The Wi-Fi config is set with
  `wifi_station_set_config_current`; the Arduino default
  (`WiFi.persistent(true)`) writes it to flash on every connection, which
  costs time and wears the flash.
- **Every wait has a limit.** Wi-Fi gives up after 10 s, HTTP after 5 s. A
  missing network costs one 10 s wake, not a flat battery.
- **The radio is switched off** before sleep, and the RF calibration uses the
  default setting (`RF_DEFAULT`) on wake.
- **The OLEDs sleep too.** By default, both OLEDs go into power-save mode
  before deep sleep. They keep their power and their memory through the
  ESP's sleep, so lit they'd draw ~5 mA each for the whole 30 s. The
  trade-off: the reading is only visible while the device is awake. If the
  display matters more than the battery, build with
  `DISPLAYS_ON_DURING_SLEEP=1` to keep them lit, as the original firmware
  did ([build options](getting-started.md#build-options)).
- **The log reports the timing.** `WiFi connected in N ms` and
  `Awake for N ms` make the effect of a change visible on the serial port.

## What else would help

In rough order of impact:

1. **Sleep longer.** `SLEEP_US` is 30 s. Room temperature and humidity
   change slowly; at 5 minutes everything that happens per wake costs about
   10× less per hour. On bare hardware, battery life grows almost in
   proportion. The ESP8266's deep sleep is limited to about 3.5 hours.
2. **Use a board built for battery power.** A bare ESP-12F with a
   low-quiescent regulator (MCP1700, HT7333) and no USB-UART chip sleeps at
   ~20 µA instead of ~10 mA. With 30 s sleeps that's about 3× the battery
   life (see the benchmark's second profile); with longer sleeps the
   difference grows.
3. **Use a faster sensor.** An I²C sensor (SHT31, AHT20, BME280) reads in
   milliseconds, so the 2 s warm-up disappears and the wake becomes as short
   as the Wi-Fi connection.
4. **Use a static IP.** DHCP takes ~0.7 s in the model, sometimes much
   longer on real networks. A static address skips it (not implemented: it
   needs `wifi_station_dhcpc_stop` and `wifi_set_ip_info`).
5. **Use e-paper instead of OLEDs.** An e-paper display keeps its image
   without power, so the reading stays visible through sleep at no cost.
6. **Upload less often.** Batching several readings in RTC memory and
   sending them together saves the most expensive part of the wake, the
   radio, on most cycles.
