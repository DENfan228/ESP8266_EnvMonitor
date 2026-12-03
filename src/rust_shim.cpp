// Thin layer between the Rust logic (src/*.rs) and the Arduino core.
// All device behavior lives in Rust, the DHT22 and the OLEDs included; this
// file only exposes Wi-Fi, HTTP and system calls through extern "C".

#include <Arduino.h>
#include <ESP8266WiFi.h>
#include <ESP8266HTTPClient.h>
#include <WiFiClient.h>

extern "C" {
// Defined in Rust
void envmonitor_main();
void envmonitor_on_wifi_got_ip();
}

WiFiEventHandler gotIpHandler;

extern "C" {

// --- System ---

uint64_t shim_micros64() {
  return micros64();
}

// delay() yields to the SDK, so Wi-Fi and the watchdog keep running while Rust waits
void shim_delay(uint32_t ms) {
  delay(ms);
}

uint32_t shim_irq_disable() {
  return xt_rsil(15);
}

void shim_irq_restore(uint32_t state) {
  xt_wsr_ps(state);
}

void shim_serial_write(const uint8_t* data, size_t len) {
  Serial.write(data, len);
}

bool shim_rtc_read(uint32_t offset, uint32_t* data, size_t size) {
  return ESP.rtcUserMemoryRead(offset, data, size);
}

bool shim_rtc_write(uint32_t offset, uint32_t* data, size_t size) {
  return ESP.rtcUserMemoryWrite(offset, data, size);
}

void shim_deep_sleep(uint64_t us) {
  ESP.deepSleep(us);
}

// --- Wi-Fi and HTTP ---

void shim_wifi_init() {
  // persistent(false): don't rewrite the Wi-Fi config to flash on every boot
  WiFi.persistent(false);
  WiFi.mode(WIFI_STA);
  gotIpHandler = WiFi.onStationModeGotIP([](const WiFiEventStationModeGotIP&) {
    envmonitor_on_wifi_got_ip();
  });
}

// channel = 0 and bssid = nullptr mean a full scan
void shim_wifi_begin(const char* ssid, const char* password, int32_t channel, const uint8_t* bssid) {
  WiFi.begin(ssid, password, channel, bssid, true);
}

void shim_wifi_disconnect(bool wifi_off) {
  WiFi.disconnect(wifi_off);
}

void shim_wifi_ap_info(uint8_t* channel, uint8_t* bssid) {
  *channel = WiFi.channel();
  memcpy(bssid, WiFi.BSSID(), 6);
}

int32_t shim_http_get(const char* url) {
  WiFiClient client;
  HTTPClient http;

  http.setTimeout(5000);
  http.begin(client, url);
  int code = http.GET();
  http.end();
  return code;
}

}  // extern "C"

void setup() {
  Serial.begin(115200);
  Serial.println();

  envmonitor_main(); // Never returns: ends in deep sleep
}

void loop() {
  // With deep sleep, all the logic runs in setup()
}
