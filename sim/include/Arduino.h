// Fake Arduino core for running the firmware on the host (see sim/world.h).
// Only the parts this project uses are implemented.

#pragma once

#include <cmath>
#include <cstdarg>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <type_traits>

using std::isnan;

// NodeMCU pin names (values are irrelevant in the simulator)
enum : uint8_t { D0 = 16, D1 = 5, D2 = 4, D3 = 0, D4 = 2, D5 = 14, D6 = 12, D7 = 13, D8 = 15 };

template <typename A, typename B>
std::common_type_t<A, B> min(A a, B b) { return a < b ? a : b; }
template <typename A, typename B>
std::common_type_t<A, B> max(A a, B b) { return a > b ? a : b; }

// Interrupt masking is a no-op: the simulator is single-threaded.
#define xt_rsil(level) (static_cast<uint32_t>(0))
#define xt_wsr_ps(state) ((void)(state))

void delay(unsigned long ms);
void yield();
unsigned long millis();
unsigned long micros();
uint64_t micros64();

class String {
 public:
  String() = default;
  String(const char* s) : s_(s ? s : "") {}
  String(const std::string& s) : s_(s) {}
  explicit String(int value) : s_(std::to_string(value)) {}
  String(float value, unsigned char decimals) : String(static_cast<double>(value), decimals) {}
  String(double value, unsigned char decimals) {
    char buf[32];
    snprintf(buf, sizeof(buf), "%.*f", decimals, value);
    s_ = buf;
  }

  const char* c_str() const { return s_.c_str(); }
  size_t length() const { return s_.size(); }

  String& operator+=(const String& other) { s_ += other.s_; return *this; }
  friend String operator+(String a, const String& b) { return a += b; }
  friend String operator+(String a, const char* b) { return a += String(b); }

 private:
  std::string s_;
};

class HardwareSerial {
 public:
  void begin(unsigned long) {}
  size_t write(const uint8_t* data, size_t len);
  size_t print(const char* s);
  size_t print(const String& s) { return print(s.c_str()); }
  size_t print(int value);
  size_t print(double value, int decimals = 2);
  size_t println() { return print("\n"); }
  template <typename T>
  size_t println(const T& value) { size_t n = print(value); return n + println(); }
  size_t printf(const char* format, ...) __attribute__((format(printf, 2, 3)));
};
extern HardwareSerial Serial;

class EspClass {
 public:
  void deepSleep(uint64_t us);
  bool rtcUserMemoryRead(uint32_t offset, uint32_t* data, size_t size);
  bool rtcUserMemoryWrite(uint32_t offset, uint32_t* data, size_t size);
};
extern EspClass ESP;
