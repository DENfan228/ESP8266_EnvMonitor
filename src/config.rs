//! Settings: Wi-Fi network, server, timeouts and power behavior.

use embassy_time::Duration;

// Wi-Fi and server settings
pub const SSID: &str = "test_qubik";
pub const PASSWORD: &str = "12345678";
pub const SERVER_HOST: &str = "DENfan.pythonanywhere.com";
pub const SERVER_PATH: &str = "/update";

/// Deep sleep duration between measurements (µs).
pub const SLEEP_US: u64 = 30_000_000;
/// Maximum time to wait for the Wi-Fi connection.
pub const WIFI_TIMEOUT: Duration = Duration::from_secs(10);
/// Turn the OLEDs off (power-save mode) while the ESP sleeps. Lit, they keep
/// drawing current through deep sleep; off, the reading is only visible while
/// the device is awake. On unless built with the `displays-on-during-sleep`
/// feature (`make DISPLAYS_ON_DURING_SLEEP=1`).
pub const DISPLAYS_OFF_DURING_SLEEP: bool = !cfg!(feature = "displays-on-during-sleep");
