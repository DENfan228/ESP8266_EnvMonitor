// Simulated world behind the fake Arduino API in sim/include: a virtual clock,
// one Wi-Fi access point, the DHT22, two OLEDs, RTC memory, an HTTP server and
// a current-draw model for estimating energy use.
//
// The timings and currents are estimates, not measurements; see world.cpp.
// Everything here is C-callable so the Rust tests can drive it.

#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// Resets the clock, energy counters, radio, displays, recorded calls and RTC
// memory, and restores the default scenario.
void sim_reset(void);

// --- Scenario ---

// The access point the firmware connects to. `available = false` means no
// network is in range.
void sim_set_access_point(bool available, int32_t channel, const uint8_t bssid[6]);
// Values the DHT22 returns; NaN simulates a sensor that doesn't answer.
void sim_set_sensor(float temperature, float humidity);
void sim_sensor_values(float* temperature, float* humidity);
// Status code the server answers with.
void sim_set_http_status(int status);
// Overrides the Wi-Fi and HTTP timings of sim/model.h (milliseconds). The
// overrides last until the next sim_reset().
void sim_set_timing_ms(uint32_t scan, uint32_t associate, uint32_t dhcp, uint32_t http);

// --- Clock ---

uint64_t sim_now_us(void);
// Advances the clock, firing due events (e.g. Wi-Fi getting an IP).
void sim_advance_us(uint64_t us);

// --- Observations ---

int sim_wifi_begin_count(void);
// Channel passed to the last WiFi.begin() (0 = full scan).
int32_t sim_last_begin_channel(void);
bool sim_wifi_connected(void);
bool sim_radio_on(void);
int sim_http_request_count(void);
// URL of the last HTTP request ("" if none).
const char* sim_last_http_url(void);
// Text last sent to a display (0 = temperature, 1 = humidity).
const char* sim_display_text(int display);
// Whether a display is lit (false in power-save mode).
bool sim_display_on(int display);
// Switches a display on or off (for the Rust host device models).
void sim_display_power(int display, bool on);
// How many displays are lit.
int sim_displays_on(void);
// Energy used since the last reset, in mA·s.
double sim_energy_mas(void);
// Everything the firmware wrote to Serial since the last reset.
const char* sim_serial_output(void);
// RTC user memory (512 bytes, survives deep sleep).
uint8_t* sim_rtc_memory(void);

// Called by ESP.deepSleep(); returns the sleep duration it was given and
// whether it was called since the last reset.
bool sim_deep_sleep_requested(uint64_t* sleep_us);

#ifdef __cplusplus
}

#include <functional>

// Hooks for the fake Arduino API (C++ only).
namespace sim {
void radio_begin(int32_t channel, const uint8_t* bssid);
void radio_disconnect(bool radio_off);
void set_got_ip_callback(std::function<void()> callback);
int http_get(const char* url);
void display_power(int display, bool on);
void display_sent(int display, const char* text);
void serial_write(const char* data, size_t len);
void sensor_read(float* temperature, float* humidity);
void deep_sleep(uint64_t us);
const uint8_t* access_point_bssid();
int32_t access_point_channel();
// What ESP.deepSleep() does after recording the request; the bench runner
// sets this to print a report and exit.
extern std::function<void(uint64_t)> on_deep_sleep;
}  // namespace sim
#endif
