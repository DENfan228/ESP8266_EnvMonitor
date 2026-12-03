#include "world.h"

#include <cmath>
#include <cstring>
#include <string>

#include "model.h"

namespace sim {

Model& model() {
  static Model m;
  return m;
}

std::function<void(uint64_t)> on_deep_sleep;

namespace {

constexpr uint64_t NEVER = UINT64_MAX;

struct World {
  uint64_t now_us = 0;
  double energy_mas = 0;

  bool ap_available = true;
  int32_t ap_channel = 6;
  uint8_t ap_bssid[6] = {0x02, 0x00, 0x00, 0x00, 0x00, 0x01};

  float temperature = 21.5f;
  float humidity = 48.2f;
  uint64_t sensor_ready_at_us = 0;

  int http_status = 200;
  int http_requests = 0;
  std::string last_url;

  bool radio_on = false;
  bool connected = false;
  uint64_t connect_at_us = NEVER;
  int begin_count = 0;
  int32_t last_begin_channel = -1;
  std::function<void()> got_ip;

  std::string display_text[2];
  // OLEDs keep their power and state through the ESP's deep sleep, so they
  // start the cycle lit unless the firmware put them in power-save mode.
  bool display_on[2] = {true, true};

  std::string serial;

  bool deep_sleep_requested = false;
  uint64_t deep_sleep_us = 0;

  uint8_t rtc[512] = {};
};

World& world() {
  static World w;
  return w;
}

double current_ma(const World& w, double extra_ma) {
  const Model& m = model();
  double ma = m.cpu_ma + extra_ma;
  for (bool on : w.display_on) {
    if (on) ma += m.oled_ma;
  }
  if (w.radio_on) ma += m.radio_ma;
  return ma;
}

// Moves the clock forward, integrating current and firing the Wi-Fi
// connection event when it falls due.
void advance(uint64_t us, double extra_ma = 0) {
  World& w = world();
  uint64_t target = w.now_us + us;
  while (w.connect_at_us != NEVER && w.connect_at_us <= target) {
    w.energy_mas += current_ma(w, extra_ma) * (w.connect_at_us - w.now_us) / 1e6;
    w.now_us = w.connect_at_us;
    w.connect_at_us = NEVER;
    w.connected = true;
    if (w.got_ip) w.got_ip();
  }
  w.energy_mas += current_ma(w, extra_ma) * (target - w.now_us) / 1e6;
  w.now_us = target;
}

}  // namespace

void radio_begin(int32_t channel, const uint8_t* bssid) {
  World& w = world();
  const Model& m = model();
  w.radio_on = true;
  w.connected = false;
  w.begin_count++;
  w.last_begin_channel = channel;

  bool targeted = channel != 0 && bssid != nullptr;
  if (!w.ap_available) {
    w.connect_at_us = NEVER;
  } else if (targeted) {
    bool matches = channel == w.ap_channel && memcmp(bssid, w.ap_bssid, 6) == 0;
    w.connect_at_us = matches ? w.now_us + m.associate_us + m.dhcp_us : NEVER;
  } else {
    w.connect_at_us = w.now_us + m.scan_us + m.associate_us + m.dhcp_us;
  }
}

void radio_disconnect(bool radio_off) {
  World& w = world();
  w.connected = false;
  w.connect_at_us = NEVER;
  if (radio_off) w.radio_on = false;
}

void set_got_ip_callback(std::function<void()> callback) {
  world().got_ip = std::move(callback);
}

int http_get(const char* url) {
  World& w = world();
  if (!w.connected) return -1;  // HTTPC_ERROR_CONNECTION_FAILED
  advance(model().http_us, model().http_extra_ma);
  w.http_requests++;
  w.last_url = url;
  return w.http_status;
}

void display_power(int display, bool on) {
  if (display >= 0 && display < 2) world().display_on[display] = on;
}

void display_sent(int display, const char* text) {
  advance(model().display_send_us);
  if (display >= 0 && display < 2) world().display_text[display] = text;
}

void serial_write(const char* data, size_t len) { world().serial.append(data, len); }

void sensor_read(float* temperature, float* humidity) {
  World& w = world();
  // The DHT library caches a reading for 2 s, so only the first of the
  // readHumidity()/readTemperature() pair talks to the sensor.
  if (w.now_us >= w.sensor_ready_at_us) {
    advance(model().dht_read_us);
    w.sensor_ready_at_us = w.now_us + 2000000;
  }
  *temperature = w.temperature;
  *humidity = w.humidity;
}

void deep_sleep(uint64_t us) {
  World& w = world();
  w.deep_sleep_requested = true;
  w.deep_sleep_us = us;
  if (on_deep_sleep) on_deep_sleep(us);
}

const uint8_t* access_point_bssid() { return world().ap_bssid; }
int32_t access_point_channel() { return world().ap_channel; }

}  // namespace sim

using sim::world;

extern "C" {

void sim_reset(void) {
  sim::World& w = world();
  auto got_ip = std::move(w.got_ip);
  w = sim::World();
  w.got_ip = std::move(got_ip);

  static const sim::Model defaults = sim::model();
  sim::model() = defaults;
}

void sim_set_access_point(bool available, int32_t channel, const uint8_t bssid[6]) {
  sim::World& w = world();
  w.ap_available = available;
  w.ap_channel = channel;
  if (bssid) memcpy(w.ap_bssid, bssid, 6);
}

void sim_set_sensor(float temperature, float humidity) {
  world().temperature = temperature;
  world().humidity = humidity;
}

void sim_sensor_values(float* temperature, float* humidity) {
  *temperature = world().temperature;
  *humidity = world().humidity;
}

void sim_set_http_status(int status) { world().http_status = status; }

void sim_set_timing_ms(uint32_t scan, uint32_t associate, uint32_t dhcp, uint32_t http) {
  sim::Model& m = sim::model();
  m.scan_us = scan * 1000ULL;
  m.associate_us = associate * 1000ULL;
  m.dhcp_us = dhcp * 1000ULL;
  m.http_us = http * 1000ULL;
}

uint64_t sim_now_us(void) { return world().now_us; }
void sim_advance_us(uint64_t us) { sim::advance(us); }

int sim_wifi_begin_count(void) { return world().begin_count; }
int32_t sim_last_begin_channel(void) { return world().last_begin_channel; }
bool sim_wifi_connected(void) { return world().connected; }
bool sim_radio_on(void) { return world().radio_on; }
int sim_http_request_count(void) { return world().http_requests; }
const char* sim_last_http_url(void) { return world().last_url.c_str(); }

void sim_display_power(int display, bool on) { sim::display_power(display, on); }

bool sim_display_on(int display) {
  return display >= 0 && display < 2 && world().display_on[display];
}

int sim_displays_on(void) {
  return world().display_on[0] + world().display_on[1];
}

const char* sim_display_text(int display) {
  return display >= 0 && display < 2 ? world().display_text[display].c_str() : "";
}

double sim_energy_mas(void) { return world().energy_mas; }
const char* sim_serial_output(void) { return world().serial.c_str(); }
uint8_t* sim_rtc_memory(void) { return world().rtc; }

bool sim_deep_sleep_requested(uint64_t* sleep_us) {
  if (sleep_us) *sleep_us = world().deep_sleep_us;
  return world().deep_sleep_requested;
}

}  // extern "C"
