//! The access point cached in RTC memory, which survives deep sleep. Knowing
//! the channel and BSSID lets the ESP connect without scanning.

use crate::net::wifi::AccessPoint;
use crate::platform::system;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WifiCache {
    crc: u32,
    pub channel: u8,
    pub bssid: [u8; 6],
    padding: u8, // size must be a multiple of 4 bytes
}

impl WifiCache {
    const WORDS: usize = size_of::<Self>() / 4;

    pub fn new(channel: u8, bssid: [u8; 6]) -> Self {
        Self { channel, bssid, ..Self::default() }
    }

    /// Reads the cache from RTC memory; `None` if it is missing or corrupted.
    pub fn load() -> Option<Self> {
        let mut words = [0u32; Self::WORDS];

        if !system::rtc_read(0, &mut words) {
            return None;
        }

        let cache: Self = unsafe { core::mem::transmute(words) };
        (cache.crc == cache.checksum()).then_some(cache)
    }

    pub fn store(mut self) {
        self.crc = self.checksum();

        let words: [u32; Self::WORDS] = unsafe { core::mem::transmute(self) };
        system::rtc_write(0, &words);
    }

    pub fn clear() {
        // crc = 0 does not match the CRC-32 of the zeroed fields
        system::rtc_write(0, &[0u32; Self::WORDS]);
    }

    pub(crate) fn access_point(&self) -> AccessPoint {
        AccessPoint { channel: self.channel, bssid: self.bssid }
    }

    fn checksum(&self) -> u32 {
        let mut data = [self.channel, 0, 0, 0, 0, 0, 0];

        data[1..].copy_from_slice(&self.bssid);
        crc32(&data)
    }
}

/// Standard CRC-32 (IEEE 802.3).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;

    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }

    !crc
}
