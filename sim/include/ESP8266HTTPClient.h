#pragma once

#include <Arduino.h>
#include <WiFiClient.h>

class HTTPClient {
 public:
  bool begin(WiFiClient&, const String& url) { url_ = url; return true; }
  bool begin(WiFiClient&, const char* url) { url_ = String(url); return true; }
  void setTimeout(uint16_t) {}
  int GET();
  void end() {}

 private:
  String url_;
};
