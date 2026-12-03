#include <Arduino.h>
#include <U8g2lib.h>
#include <DHT.h>
#include <ESP8266WiFi.h>
#include <ESP8266HTTPClient.h>
#include <WiFiClient.h>
#include <coredecls.h> // crc32()

// Налаштування Wi-Fi та сервера
const char* ssid = "test_qubik";
const char* password = "12345678";
String serverName = "http://DENfan.pythonanywhere.com/update";

// Тривалість глибокого сну між вимірами (мкс)
const uint64_t SLEEP_US = 30e6;
// Максимальний час очікування підключення до Wi-Fi (мс)
const uint32_t WIFI_TIMEOUT_MS = 10000;

// Датчик DHT22 на D6
#define DHTPIN D6
#define DHTTYPE DHT22
DHT dht(DHTPIN, DHTTYPE);

// Дисплей 1 (Температура, 128x32): SCL = D7, SDA = D5
U8G2_SSD1306_128X32_UNIVISION_F_SW_I2C displayTemp(U8G2_R0, /* clock=*/ D7, /* data=*/ D5, U8X8_PIN_NONE);

// Дисплей 2 (Вологість, 128x32): SCL = D2, SDA = D1
U8G2_SSD1306_128X32_UNIVISION_F_SW_I2C displayHum(U8G2_R0, /* clock=*/ D2, /* data=*/ D1, U8X8_PIN_NONE);

// Кеш точки доступу в RTC-пам'яті (переживає deep sleep).
// Знаючи канал і BSSID, ESP підключається без сканування — значно швидше.
struct WifiCache {
  uint32_t crc;
  uint8_t channel;
  uint8_t bssid[6];
  uint8_t padding; // розмір має бути кратним 4 байтам
};
WifiCache wifiCache;

bool loadWifiCache() {
  if (!ESP.rtcUserMemoryRead(0, (uint32_t*)&wifiCache, sizeof(wifiCache))) {
    return false;
  }
  return wifiCache.crc == crc32(((uint8_t*)&wifiCache) + 4, sizeof(wifiCache) - 4);
}

void saveWifiCache() {
  wifiCache.channel = WiFi.channel();
  memcpy(wifiCache.bssid, WiFi.BSSID(), 6);
  wifiCache.padding = 0;
  wifiCache.crc = crc32(((uint8_t*)&wifiCache) + 4, sizeof(wifiCache) - 4);
  ESP.rtcUserMemoryWrite(0, (uint32_t*)&wifiCache, sizeof(wifiCache));
}

void clearWifiCache() {
  wifiCache.crc = 0;
  ESP.rtcUserMemoryWrite(0, (uint32_t*)&wifiCache, sizeof(wifiCache));
}

// Чекає на підключення не довше ніж до моменту deadline (millis)
bool waitForWifi(uint32_t deadline) {
  while (WiFi.status() != WL_CONNECTED && (int32_t)(deadline - millis()) > 0) {
    delay(50);
  }
  return WiFi.status() == WL_CONNECTED;
}

// Функція виводу даних на обидва екрани
void updateDisplays(float t, float h) {
  char tempStr[16];
  char humStr[16];

  if (isnan(t)) {
    snprintf(tempStr, sizeof(tempStr), "T: -- C");
  } else {
    snprintf(tempStr, sizeof(tempStr), "T: %.1f C", t);
  }

  if (isnan(h)) {
    snprintf(humStr, sizeof(humStr), "H: -- %%");
  } else {
    snprintf(humStr, sizeof(humStr), "H: %.1f %%", h);
  }

  // Екран 1: Температура (D5/D7)
  displayTemp.clearBuffer();
  displayTemp.setFont(u8g2_font_logisoso16_tf);
  displayTemp.drawStr(0, 26, tempStr);
  displayTemp.sendBuffer();

  // Екран 2: Вологість (D1/D2)
  displayHum.clearBuffer();
  displayHum.setFont(u8g2_font_logisoso16_tf);
  displayHum.drawStr(0, 26, humStr);
  displayHum.sendBuffer();
}

void setup() {
  uint32_t start = millis();
  Serial.begin(115200);

  // Починаємо підключення до Wi-Fi одразу, щоб воно йшло паралельно
  // з розігрівом датчика. persistent(false) — не перезаписувати flash щоразу.
  WiFi.persistent(false);
  WiFi.mode(WIFI_STA);

  bool cached = loadWifiCache();
  Serial.println();
  Serial.print("Connecting to WiFi: ");
  Serial.print(ssid);
  if (cached) {
    Serial.printf(" (cached channel %u)\n", wifiCache.channel);
    WiFi.begin(ssid, password, wifiCache.channel, wifiCache.bssid, true);
  } else {
    Serial.println(" (full scan)");
    WiFi.begin(ssid, password);
  }

  dht.begin();

  // Ініціалізація екранів
  displayTemp.begin();
  displayHum.begin();

  // Стартова індикація на екранах
  displayTemp.clearBuffer();
  displayTemp.setFont(u8g2_font_6x10_tf);
  displayTemp.drawStr(0, 18, "Connecting WiFi...");
  displayTemp.sendBuffer();

  displayHum.clearBuffer();
  displayHum.setFont(u8g2_font_6x10_tf);
  displayHum.drawStr(0, 18, "Reading DHT22...");
  displayHum.sendBuffer();

  delay(2000); // Даємо датчику час на зчитування (Wi-Fi тим часом підключається)

  float h = dht.readHumidity();
  float t = dht.readTemperature();

  // Оновлюємо покази на екранах
  updateDisplays(t, h);

  // Дочікуємося Wi-Fi. Якщо кешована точка доступу не відповідає —
  // скидаємо кеш і пробуємо повне сканування в межах того ж тайм-ауту.
  uint32_t deadline = start + WIFI_TIMEOUT_MS;
  bool connected = waitForWifi(cached ? start + WIFI_TIMEOUT_MS / 2 : deadline);
  if (!connected && cached) {
    Serial.println("Cached AP failed, rescanning");
    clearWifiCache();
    WiFi.disconnect();
    WiFi.begin(ssid, password);
    connected = waitForWifi(deadline);
  }

  if (connected) {
    saveWifiCache();
    Serial.printf("WiFi connected in %lu ms\n", millis() - start);
  }

  // Відправка HTTP GET запиту на PythonAnywhere
  if (connected && !isnan(t) && !isnan(h)) {
    WiFiClient client;
    HTTPClient http;

    String serverPath = serverName + "?t=" + String(t, 1) + "&h=" + String(h, 1);
    Serial.print("Sending request to: ");
    Serial.println(serverPath);

    http.setTimeout(5000);
    http.begin(client, serverPath);
    int httpResponseCode = http.GET();

    if (httpResponseCode > 0) {
      Serial.print("HTTP Response code: ");
      Serial.println(httpResponseCode);
    } else {
      Serial.print("Error code: ");
      Serial.println(httpResponseCode);
    }
    http.end();
  } else {
    Serial.println("WiFi Connection failed or Sensor Error!");
  }

  WiFi.disconnect(true);

  Serial.printf("Awake for %lu ms. Going to deep sleep for %u s...\n",
                millis() - start, (unsigned)(SLEEP_US / 1000000));
  ESP.deepSleep(SLEEP_US);
}

void loop() {
  // При Deep Sleep вся логіка виконується в setup()
}
