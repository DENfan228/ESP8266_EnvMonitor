# Builds the firmware: the Rust crate as a static library, repacked for the
# Arduino linker script; then PlatformIO compiles the Arduino core and links
# everything (see platformio.ini). build.ps1 does the same on Windows.

TARGET    := xtensa-esp8266-none-elf
RUST_LIB  := $(CURDIR)/target/$(TARGET)/release/libenvmonitor.a
FLASH_DIR := $(CURDIR)/target/flash
PIO_SRC   := $(CURDIR)/target/pio
PIO       ?= pio
XTENSA_AR ?= $(HOME)/.platformio/packages/toolchain-xtensa/bin/xtensa-lx106-elf-ar

# Build options, passed to cargo as features (see Cargo.toml):
#   DISPLAYS_ON_DURING_SLEEP=1  keep the OLEDs lit through deep sleep
#   U8G2_FONTS=1                use the original firmware's U8g2 fonts
DISPLAYS_ON_DURING_SLEEP ?= 0
U8G2_FONTS               ?= 0
FEATURE_LIST := $(if $(filter 1,$(DISPLAYS_ON_DURING_SLEEP)),displays-on-during-sleep) \
                $(if $(filter 1,$(U8G2_FONTS)),u8g2-fonts)
FEATURES     := $(if $(strip $(FEATURE_LIST)),--features "$(strip $(FEATURE_LIST))")

# Tests and the benchmark run on this computer against the simulator in
# src/sim. The original C++ firmware and its C++ simulator aren't in the
# working tree; the benchmark builds them from the commit tagged LEGACY_REF.
HOST_TOOLCHAIN ?= stable
HOST_CXX       ?= c++
SIM_DIR        := $(CURDIR)/target/sim
LEGACY_REF     ?= legacy-baseline
LEGACY_DIR     := $(CURDIR)/target/legacy-baseline

.PHONY: all build rust upload monitor test bench sim-original sim-rust legacy legacy-upload clean

all: build

build: rust
	$(PIO) run

upload: rust
	$(PIO) run -t upload

monitor:
	$(PIO) device monitor

# The ESP8266 has no prebuilt Rust target, so core is built from source for the
# custom target spec (build-std). Only here: on the host it would clash with std.
#
# The Arduino linker script places code in flash (irom0) only for *.c.o,
# *.cpp.o and a few named libraries; everything else goes to the 32 KB IRAM.
# Renaming the Rust objects to *.c.o puts their code in flash.
#
# PlatformIO won't run without a source file of its own, so it gets a
# placeholder assembly file with nothing in it (src_dir in platformio.ini).
rust: $(XTENSA_AR)
	cargo build --release --lib $(FEATURES) -Z build-std=core -Z json-target-spec --target $(TARGET).json
	rm -rf $(FLASH_DIR)
	mkdir -p $(FLASH_DIR)/objects
	cd $(FLASH_DIR)/objects && \
		$(XTENSA_AR) x $(RUST_LIB) && \
		for obj in *.o; do mv "$$obj" "$${obj%.o}.c.o"; done && \
		$(XTENSA_AR) rcs ../libenvmonitor_flash.a *.c.o
	mkdir -p $(PIO_SRC)
	echo '/* Empty: the firmware is the Rust library linked by platformio.ini. */' > $(PIO_SRC)/placeholder.S

# The ESP8266 GCC toolchain (for ar) comes with the PlatformIO platform.
$(XTENSA_AR):
	$(PIO) pkg install

test:
	cargo +$(HOST_TOOLCHAIN) test $(FEATURES)

# Original C++ firmware vs the Rust one, in the simulator.
bench: sim-original sim-rust
	sh sim/bench.sh original=$(SIM_DIR)/original rust=$(SIM_DIR)/rust

sim-original:
	rm -rf $(LEGACY_DIR)
	mkdir -p $(LEGACY_DIR) $(SIM_DIR)
	git archive $(LEGACY_REF) legacy sim | tar -x -C $(LEGACY_DIR)
	cd $(LEGACY_DIR) && $(HOST_CXX) -std=gnu++17 -O2 -Isim/include -Isim \
		legacy/main.cpp sim/world.cpp sim/arduino.cpp sim/main.cpp -o $(SIM_DIR)/original

sim-rust:
	cargo +$(HOST_TOOLCHAIN) build --release --bin sim $(FEATURES)
	mkdir -p $(SIM_DIR)
	cp target/release/sim $(SIM_DIR)/rust

# The original C++ firmware in legacy/, a PlatformIO project of its own:
# flashing it puts the board back as it was before the Rust rewrite.
legacy:
	cd legacy && $(PIO) run

legacy-upload:
	cd legacy && $(PIO) run -t upload

clean:
	cargo clean
	$(PIO) run -t clean
