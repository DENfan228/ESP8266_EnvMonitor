// Runs one wake cycle of a firmware (its Arduino setup()) in the simulator and
// prints a SIM_RESULT line when it goes to deep sleep.
//
// Environment:
//   SIM_RTC_FILE   file that keeps RTC memory between runs (one run = one wake)
//   SIM_VERBOSE=1  echo the firmware's serial output
//   SIM_AP=0       no access point in range
//   SIM_SCAN_MS, SIM_ASSOCIATE_MS, SIM_DHCP_MS, SIM_HTTP_MS     timing overrides
//   SIM_CPU_MA, SIM_RADIO_MA, SIM_OLED_MA, SIM_SLEEP_MA         current overrides

#include <cstdio>
#include <cstdlib>

#include "model.h"
#include "world.h"

void setup();
void loop();

namespace sim {
extern bool serial_echo;
}

static const char* rtc_file = nullptr;

static void override_ms(const char* name, uint64_t& field) {
  if (const char* v = getenv(name)) field = static_cast<uint64_t>(atof(v) * 1000);
}

static void override_ma(const char* name, double& field) {
  if (const char* v = getenv(name)) field = atof(v);
}

static void load_rtc() {
  if (!rtc_file) return;
  if (FILE* f = fopen(rtc_file, "rb")) {
    size_t n = fread(sim_rtc_memory(), 1, 512, f);
    (void)n;
    fclose(f);
  }
}

static void save_rtc() {
  if (!rtc_file) return;
  if (FILE* f = fopen(rtc_file, "wb")) {
    fwrite(sim_rtc_memory(), 1, 512, f);
    fclose(f);
  }
}

int main() {
  sim::Model& m = sim::model();
  override_ms("SIM_SCAN_MS", m.scan_us);
  override_ms("SIM_ASSOCIATE_MS", m.associate_us);
  override_ms("SIM_DHCP_MS", m.dhcp_us);
  override_ms("SIM_HTTP_MS", m.http_us);
  override_ma("SIM_CPU_MA", m.cpu_ma);
  override_ma("SIM_RADIO_MA", m.radio_ma);
  override_ma("SIM_OLED_MA", m.oled_ma);
  override_ma("SIM_SLEEP_MA", m.sleep_ma);

  sim_reset();
  if (const char* ap = getenv("SIM_AP"); ap && atoi(ap) == 0) {
    sim_set_access_point(false, 0, nullptr);
  }
  sim::serial_echo = getenv("SIM_VERBOSE") != nullptr;
  rtc_file = getenv("SIM_RTC_FILE");
  load_rtc();

  sim::on_deep_sleep = [](uint64_t sleep_us) {
    const sim::Model& m = sim::model();
    double sleep_s = sleep_us / 1e6;
    // Lit OLEDs keep drawing current while the ESP sleeps.
    double sleep_mas = (m.sleep_ma + sim_displays_on() * m.oled_ma) * sleep_s;
    fflush(stdout);
    printf("SIM_RESULT awake_ms=%.1f awake_mas=%.3f sleep_s=%.1f sleep_mas=%.3f http=%d\n",
           sim_now_us() / 1000.0, sim_energy_mas(), sleep_s, sleep_mas,
           sim_http_request_count());
    save_rtc();
    exit(0);
  };

  setup();
  // The firmware should never get here: setup() ends in deep sleep.
  for (int i = 0; i < 1000; i++) loop();
  fprintf(stderr, "firmware did not enter deep sleep\n");
  return 1;
}
