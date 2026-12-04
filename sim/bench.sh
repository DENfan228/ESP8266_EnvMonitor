#!/bin/sh
# Compares firmware builds in the simulator: runs CYCLES wake cycles of each
# (the first from cold RTC memory, the rest keeping it, like real deep sleep)
# and estimates battery life from the timing and current model. The Rust
# firmware runs on src/sim (model in src/sim/world.rs); the original runs on
# its own C++ simulator from the legacy-baseline tag, with the same model.
#
# The numbers come from that model, not from measurements: use them to compare
# builds with each other, not as a prediction for a real board.
#
# Usage: sim/bench.sh NAME=BINARY... (e.g. original=target/sim/original)
# Environment: CYCLES (default 20), BATTERY_MAH (default 2000), USABLE
# (fraction of the capacity actually usable after regulator losses and the
# discharge curve, default 0.85), plus the SIM_* overrides in sim/main.rs.

set -eu

CYCLES=${CYCLES:-20}
BATTERY_MAH=${BATTERY_MAH:-2000}
USABLE=${USABLE:-0.85}
WORK_DIR=$(mktemp -d)
trap 'rm -rf "$WORK_DIR"' EXIT

# Runs every build under one hardware profile and prints a table.
# $1 = profile title; the remaining SIM_* settings come from the environment.
run_profile() {
    title=$1
    shift

    printf '\n%s\n' "$title"
    printf '%-10s %12s %16s %14s %14s %12s\n' \
        build "awake (ms)" "awake (mA·s)" "cycle (mA·s)" "avg (mA)" "battery (d)"

    for build in "$@"; do
        name=${build%%=*}
        binary=${build#*=}
        rtc="$WORK_DIR/$name.rtc"
        results="$WORK_DIR/$name.results"
        rm -f "$rtc" "$results"

        i=0
        while [ "$i" -lt "$CYCLES" ]; do
            SIM_RTC_FILE="$rtc" "$binary" | grep '^SIM_RESULT' >> "$results"
            i=$((i + 1))
        done

        # SIM_RESULT awake_ms=... awake_mas=... sleep_s=... sleep_mas=... http=...
        awk -v name="$name" -v battery="$BATTERY_MAH" -v usable="$USABLE" '
            {
                for (i = 2; i <= NF; i++) { split($i, kv, "="); v[kv[1]] = kv[2] }
                awake_ms += v["awake_ms"]; awake_mas += v["awake_mas"]
                sleep_s += v["sleep_s"]; sleep_mas += v["sleep_mas"]; n++
            }
            END {
                cycle_mas = (awake_mas + sleep_mas) / n
                avg_ma = (awake_mas + sleep_mas) / (awake_ms / 1000 + sleep_s)
                printf "%-10s %12.0f %16.1f %14.1f %14.2f %12.1f\n", name,
                    awake_ms / n, awake_mas / n, cycle_mas, avg_ma, battery * usable / avg_ma / 24
            }' "$results"
    done
}

printf 'Simulated %s wake cycles per build, %s mAh battery, %s usable\n' \
    "$CYCLES" "$BATTERY_MAH" "$USABLE"

run_profile "NodeMCU as built (board draws ~10 mA asleep, plus any OLEDs left lit)" "$@"

SIM_SLEEP_MA=${SIM_BARE_SLEEP_MA:-0.02} SIM_OLED_MA=0 \
    run_profile "Bare ESP-12F, no OLEDs (only the ESP8266 draws current asleep)" "$@"
