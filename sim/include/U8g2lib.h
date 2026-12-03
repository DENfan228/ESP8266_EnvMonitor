#pragma once

#include <Arduino.h>

#define U8G2_R0 nullptr
#define U8X8_PIN_NONE 255

extern const uint8_t u8g2_font_6x10_tf[];
extern const uint8_t u8g2_font_logisoso16_tf[];

// Displays are numbered in construction order: 0 = temperature, 1 = humidity.
class U8G2 {
 public:
  U8G2();
  // Like the real library, begin() initializes the display and turns it on.
  void begin();
  void setPowerSave(uint8_t enabled);
  void clearBuffer() { text_.clear(); }
  void setFont(const uint8_t*) {}
  void drawStr(int, int, const char* s) { text_ = s; }
  void sendBuffer();

 private:
  int id_;
  std::string text_;
};

class U8G2_SSD1306_128X32_UNIVISION_F_SW_I2C : public U8G2 {
 public:
  U8G2_SSD1306_128X32_UNIVISION_F_SW_I2C(const void*, uint8_t, uint8_t, uint8_t) {}
};
