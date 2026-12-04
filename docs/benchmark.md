# Benchmark

`make bench` compares the Rust firmware with the original C++ firmware in
simulation, and estimates battery life for each.

```sh
make bench                       # needs git, a C++ compiler and stable Rust
CYCLES=50 BATTERY_MAH=3000 make bench
SIM_DHCP_MS=1500 make bench      # a slower DHCP server
```

## What it compares

- **original**: the original C++ firmware from
  [DENfan228/ESP8266_EnvMonitor](https://github.com/DENfan228/ESP8266_EnvMonitor),
  unchanged except for its comments (translated to English), compiled for
  the host against a C++ simulator with a fake Arduino core. The firmware is
  also in `legacy/` (for flashing), but the simulator isn't in the working
  tree: `make sim-original` extracts both from the git tag
  `legacy-baseline` into `target/legacy-baseline` and builds them there.
- **rust**: this firmware on `src/sim`, built as the `sim` binary from
  `sim/main.rs` (`make sim-rust`).

Both simulators use the same timing and current model and print the same
`SIM_RESULT` line, so the numbers are directly comparable. To compare a
different old version, set `LEGACY_REF` to another commit or tag that has
`legacy/` and `sim/`.

## How it runs

`sim/bench.sh` runs `CYCLES` wake cycles (default 20) of each build. Each
run is one wake: the binary starts, runs `setup()` until the firmware asks
for deep sleep, prints

```
SIM_RESULT awake_ms=2524.4 awake_mas=206.925 sleep_s=30.0 sleep_mas=300.000 http=1
```

and exits. RTC memory is saved to a file between runs (`SIM_RTC_FILE`), as
real deep sleep keeps it, so the first cycle scans and the rest use the
cached access point.

It runs two hardware profiles:

- **NodeMCU as built**: the board draws ~10 mA asleep, plus any OLED left lit.
- **Bare ESP-12F without OLEDs**: only the ESP8266's ~20 µA asleep
  (`SIM_SLEEP_MA=0.02 SIM_OLED_MA=0`).

## Results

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

Per column, averaged over the cycles:

- **awake**: time and charge from boot to the deep-sleep request
- **cycle**: charge for one wake plus one 30 s sleep
- **avg**: average current over the whole cycle
- **battery**: `capacity × usable / avg / 24` days, with `BATTERY_MAH`
  (default 2000) and `USABLE` (default 0.85, for regulator losses and the
  discharge curve)

### Where the difference comes from

Not from Rust being faster: the CPU spends almost all of the wake waiting.
It comes from what the firmware does:

- **Wi-Fi during the warm-up.** The original reads the sensor (with its
  2 s warm-up), then connects. The Rust firmware does both at once.
- **The cached access point.** After the first wake, connecting skips the
  2 s scan (1 s instead of 3 s).
- **OLEDs off during sleep.** On a NodeMCU this is the biggest single
  saving: the original leaves both OLEDs lit (2 × 5 mA) through the 30 s of
  sleep, where the board itself already draws ~10 mA.

A wake of the Rust firmware takes about 2.5 s, set by the sensor's 2 s
warm-up; the original takes about 5.5 s. With no network in range, both give
up after the 10 s Wi-Fi timeout.

## Tuning the model

The defaults are estimates (see [Simulator and tests](testing.md#the-energy-model)).
Override them with environment variables to match your network or a
measured board:

| Variable | Meaning |
|---|---|
| `SIM_SCAN_MS`, `SIM_ASSOCIATE_MS`, `SIM_DHCP_MS` | Wi-Fi timings |
| `SIM_HTTP_MS` | The whole HTTP request (DNS, TCP handshake and response) |
| `SIM_CPU_MA`, `SIM_RADIO_MA`, `SIM_OLED_MA`, `SIM_SLEEP_MA` | Currents |
| `SIM_AP=0` | No access point in range |
| `SIM_VERBOSE=1` | Print the firmware's serial log |
| `CYCLES`, `BATTERY_MAH`, `USABLE` | Benchmark settings |

To watch a single wake:

```sh
make sim-rust
SIM_VERBOSE=1 target/sim/rust
```

These are model estimates, not measurements. Use them to compare builds and
settings with each other; to predict a real battery, measure the board's
currents and put them into the model.
