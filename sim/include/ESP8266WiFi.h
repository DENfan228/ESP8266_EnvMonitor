#pragma once

#include <Arduino.h>

#include <functional>
#include <memory>

enum wl_status_t { WL_IDLE_STATUS = 0, WL_CONNECTED = 3, WL_DISCONNECTED = 6 };
enum WiFiMode_t { WIFI_OFF = 0, WIFI_STA = 1 };

struct WiFiEventStationModeGotIP {};
using WiFiEventHandler = std::shared_ptr<void>;

class ESP8266WiFiClass {
 public:
  void persistent(bool) {}
  bool mode(WiFiMode_t) { return true; }
  wl_status_t begin(const char* ssid, const char* password, int32_t channel = 0,
                    const uint8_t* bssid = nullptr, bool connect = true);
  bool disconnect(bool wifioff = false);
  wl_status_t status();
  uint8_t channel();
  uint8_t* BSSID();
  WiFiEventHandler onStationModeGotIP(std::function<void(const WiFiEventStationModeGotIP&)> handler);
};
extern ESP8266WiFiClass WiFi;
