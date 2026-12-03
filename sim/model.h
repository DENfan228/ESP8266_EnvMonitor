// Timing and current-draw model of a NodeMCU v2 with a DHT22 and two SSD1306
// OLEDs. These are estimates from datasheets and typical published
// measurements, not measurements of this board; the benchmark can override
// them through environment variables (see sim/main.cpp).

#pragma once

#include <cstdint>

namespace sim {

struct Model {
  // --- Timing (µs) ---

  // Scanning all 2.4 GHz channels for the access point.
  uint64_t scan_us = 2000000;
  // Authentication and association once the channel and BSSID are known.
  uint64_t associate_us = 300000;
  // Getting an IP address over DHCP.
  uint64_t dhcp_us = 700000;
  // One HTTP GET to the server, including the TCP handshake.
  uint64_t http_us = 400000;
  // One DHT22 read (the sensor clocks out 40 bits).
  uint64_t dht_read_us = 5000;
  // Sending a 128x32 frame over bit-banged I²C.
  uint64_t display_send_us = 30000;
  // Shortest time delay(0)/yield() takes, so idle loops still move the clock.
  uint64_t yield_us = 100;

  // --- Current (mA) ---

  // ESP8266 CPU running at 80 MHz with the radio off ("modem sleep").
  double cpu_ma = 15;
  // Added while the radio is on (receiving, plus transmit bursts).
  double radio_ma = 55;
  // Added on top of the radio during an HTTP request (more transmitting).
  double http_extra_ma = 15;
  // One SSD1306 showing a line of text; it stays lit during deep sleep unless
  // the firmware puts it in power-save mode (then it draws a few µA).
  double oled_ma = 5;
  // Whole board in deep sleep, excluding the OLEDs: on a NodeMCU the USB-UART
  // chip, regulator and LED dominate (the ESP8266 itself needs ~20 µA).
  double sleep_ma = 10;
};

Model& model();

}  // namespace sim
