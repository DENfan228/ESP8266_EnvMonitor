//! DHT22 single-wire protocol, as seen on the data line.
//!
//! After the MCU holds the line low (≥ 1 ms) and releases it, the sensor
//! waits ~30 µs, answers 80 µs low + 80 µs high, then sends 40 bits, each a
//! 50 µs low followed by a 26 µs (0) or 70 µs (1) high: humidity × 10,
//! temperature × 10 (top bit = sign), and a checksum byte.

use super::{now_us, sim_sensor_values};

// Shortest low pulse the sensor treats as a start signal.
const MIN_START_US: u64 = 500;

pub(super) struct Dht22Model {
    low_since: Option<u64>,
    response_start: Option<u64>,
    bits: [bool; 40],
}

impl Default for Dht22Model {
    fn default() -> Self {
        Self { low_since: None, response_start: None, bits: [false; 40] }
    }
}

impl Dht22Model {
    /// The MCU drove the line low (`low`) or released it.
    pub(super) fn drive(&mut self, low: bool) {
        let now = now_us();

        if low {
            self.low_since.get_or_insert(now);
            self.response_start = None;
            return;
        }

        if let Some(since) = self.low_since.take()
            && now - since >= MIN_START_US
            && let Some(bits) = reading_bits()
        {
            self.bits = bits;
            self.response_start = Some(now);
        }
    }

    /// Whether the sensor leaves the line high (released) right now.
    pub(super) fn line_high(&self) -> bool {
        let Some(start) = self.response_start else {
            return true;
        };
        let t = now_us() - start;

        let mut phases = [(30, true), (80, false), (80, true)].into_iter().chain(
            self.bits.iter().flat_map(|&bit| [(50, false), (if bit { 70 } else { 26 }, true)]),
        ).chain([(50, false)]);

        let mut end = 0;
        phases.find(|&(duration, _)| {
            end += duration;
            t < end
        })
        .is_none_or(|(_, high)| high)
    }
}

/// The 40 bits the sensor sends for the simulator's current values, or `None`
/// if the sensor is set to fail (NaN), in which case it doesn't answer.
fn reading_bits() -> Option<[bool; 40]> {
    let (mut temperature, mut humidity) = (0.0, 0.0);
    unsafe { sim_sensor_values(&mut temperature, &mut humidity) };

    if temperature.is_nan() || humidity.is_nan() {
        return None;
    }

    let humidity = (humidity * 10.0).round() as u16;
    let magnitude = (temperature.abs() * 10.0).round() as u16;
    let temperature = if temperature < 0.0 { magnitude | 0x8000 } else { magnitude };

    let [h_high, h_low] = humidity.to_be_bytes();
    let [t_high, t_low] = temperature.to_be_bytes();
    let checksum = h_high.wrapping_add(h_low).wrapping_add(t_high).wrapping_add(t_low);

    let bytes = [h_high, h_low, t_high, t_low, checksum];
    Some(core::array::from_fn(|i| bytes[i / 8] & (0x80 >> (i % 8)) != 0))
}
