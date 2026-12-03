// Fake Arduino core and libraries on top of the simulated world.

#include <Arduino.h>
#include <DHT.h>
#include <ESP8266HTTPClient.h>
#include <ESP8266WiFi.h>
#include <U8g2lib.h>

#include "model.h"
#include "world.h"

namespace sim {
// Echo the firmware's serial output to stdout (off by default so tests stay quiet).
bool serial_echo = false;
}  // namespace sim

// --- Time ---

void delay(unsigned long ms) {
  sim_advance_us(ms ? ms * 1000ULL : sim::model().yield_us);
}

void yield() { delay(0); }
unsigned long millis() { return static_cast<unsigned long>(sim_now_us() / 1000); }
unsigned long micros() { return static_cast<unsigned long>(sim_now_us()); }
uint64_t micros64() { return sim_now_us(); }

// --- Serial ---

HardwareSerial Serial;

size_t HardwareSerial::write(const uint8_t* data, size_t len) {
  sim::serial_write(reinterpret_cast<const char*>(data), len);
  if (sim::serial_echo) fwrite(data, 1, len, stdout);
  return len;
}

size_t HardwareSerial::print(const char* s) {
  return write(reinterpret_cast<const uint8_t*>(s), strlen(s));
}

size_t HardwareSerial::print(int value) { return print(std::to_string(value).c_str()); }

size_t HardwareSerial::print(double value, int decimals) {
  return print(String(value, static_cast<unsigned char>(decimals)));
}

size_t HardwareSerial::printf(const char* format, ...) {
  char buf[256];
  va_list args;
  va_start(args, format);
  int n = vsnprintf(buf, sizeof(buf), format, args);
  va_end(args);
  print(buf);
  return n < 0 ? 0 : static_cast<size_t>(n);
}

// --- ESP ---

EspClass ESP;

void EspClass::deepSleep(uint64_t us) { sim::deep_sleep(us); }

bool EspClass::rtcUserMemoryRead(uint32_t offset, uint32_t* data, size_t size) {
  if (offset * 4 + size > 512) return false;
  memcpy(data, sim_rtc_memory() + offset * 4, size);
  return true;
}

bool EspClass::rtcUserMemoryWrite(uint32_t offset, uint32_t* data, size_t size) {
  if (offset * 4 + size > 512) return false;
  memcpy(sim_rtc_memory() + offset * 4, data, size);
  return true;
}

// --- Wi-Fi ---

ESP8266WiFiClass WiFi;

wl_status_t ESP8266WiFiClass::begin(const char*, const char*, int32_t channel,
                                    const uint8_t* bssid, bool) {
  sim::radio_begin(channel, bssid);
  return WL_DISCONNECTED;
}

bool ESP8266WiFiClass::disconnect(bool wifioff) {
  sim::radio_disconnect(wifioff);
  return true;
}

wl_status_t ESP8266WiFiClass::status() {
  return sim_wifi_connected() ? WL_CONNECTED : WL_DISCONNECTED;
}

uint8_t ESP8266WiFiClass::channel() {
  return sim_wifi_connected() ? static_cast<uint8_t>(sim::access_point_channel()) : 0;
}

uint8_t* ESP8266WiFiClass::BSSID() {
  static uint8_t bssid[6];
  memcpy(bssid, sim::access_point_bssid(), 6);
  return bssid;
}

WiFiEventHandler ESP8266WiFiClass::onStationModeGotIP(
    std::function<void(const WiFiEventStationModeGotIP&)> handler) {
  sim::set_got_ip_callback([handler] { handler(WiFiEventStationModeGotIP{}); });
  return std::make_shared<int>(0);
}

// --- HTTP ---

int HTTPClient::GET() { return sim::http_get(url_.c_str()); }

// --- DHT22 ---

float DHT::readTemperature() {
  float t, h;
  sim::sensor_read(&t, &h);
  return t;
}

float DHT::readHumidity() {
  float t, h;
  sim::sensor_read(&t, &h);
  return h;
}

// --- U8g2 ---

const uint8_t u8g2_font_6x10_tf[1] = {};
const uint8_t u8g2_font_logisoso16_tf[1] = {};

static int next_display_id = 0;

U8G2::U8G2() : id_(next_display_id++) {}

void U8G2::begin() { sim::display_power(id_, true); }
void U8G2::setPowerSave(uint8_t enabled) { sim::display_power(id_, !enabled); }
void U8G2::sendBuffer() { sim::display_sent(id_, text_.c_str()); }
