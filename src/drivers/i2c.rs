//! Bit-banged I²C master (write-only, ~100 kHz) for the two SSD1306 OLEDs,
//! which sit on GPIO pins without a hardware I²C controller.

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::i2c::{self, ErrorKind, NoAcknowledgeSource, Operation, SevenBitAddress};

use super::gpio::{Delay, Pin};

// Half of the SCL period.
const HALF_PERIOD_US: u32 = 5;

#[derive(Debug)]
pub enum Error {
    /// The device didn't acknowledge the address or a data byte.
    NoAcknowledge(NoAcknowledgeSource),
    /// Reads aren't needed for the displays, so they aren't implemented.
    ReadUnsupported,
}

impl i2c::Error for Error {
    fn kind(&self) -> ErrorKind {
        match self {
            Error::NoAcknowledge(source) => ErrorKind::NoAcknowledge(*source),
            Error::ReadUnsupported => ErrorKind::Other,
        }
    }
}

pub struct BitbangI2c {
    scl: Pin,
    sda: Pin,
    delay: Delay,
}

impl BitbangI2c {
    pub fn new(scl: u8, sda: u8) -> Self {
        Self {
            scl: Pin::open_drain(scl),
            sda: Pin::open_drain(sda),
            delay: Delay,
        }
    }

    fn half_period(&mut self) {
        self.delay.delay_us(HALF_PERIOD_US);
    }

    fn start(&mut self) {
        let _ = self.sda.set_high();
        let _ = self.scl.set_high();
        self.half_period();
        let _ = self.sda.set_low();
        self.half_period();
        let _ = self.scl.set_low();
    }

    fn stop(&mut self) {
        let _ = self.sda.set_low();
        self.half_period();
        let _ = self.scl.set_high();
        self.half_period();
        let _ = self.sda.set_high();
        self.half_period();
    }

    /// Sends one byte MSB first; returns whether the device acknowledged it.
    fn write_byte(&mut self, byte: u8) -> bool {
        for bit in (0..8).rev() {
            let _ = if byte & (1 << bit) != 0 {
                self.sda.set_high()
            } else {
                self.sda.set_low()
            };

            self.half_period();
            let _ = self.scl.set_high();

            self.half_period();
            let _ = self.scl.set_low();
        }

        // Release SDA; the device pulls it low during the ninth clock to ACK.
        let _ = self.sda.set_high();
        self.half_period();

        let _ = self.scl.set_high();
        self.half_period();

        let acked = self.sda.is_low().unwrap_or(false);
        let _ = self.scl.set_low();

        acked
    }

    fn write_all(
        &mut self,
        address: SevenBitAddress,
        operations: &mut [Operation<'_>],
    ) -> Result<(), Error> {
        if !self.write_byte(address << 1) {
            return Err(Error::NoAcknowledge(NoAcknowledgeSource::Address));
        }

        for operation in operations {
            let Operation::Write(bytes) = operation else {
                return Err(Error::ReadUnsupported);
            };

            for &byte in bytes.iter() {
                if !self.write_byte(byte) {
                    return Err(Error::NoAcknowledge(NoAcknowledgeSource::Data));
                }
            }
        }

        Ok(())
    }
}

impl i2c::ErrorType for BitbangI2c {
    type Error = Error;
}

impl i2c::I2c for BitbangI2c {
    fn transaction(
        &mut self,
        address: SevenBitAddress,
        operations: &mut [Operation<'_>],
    ) -> Result<(), Error> {
        self.start();
        let result = self.write_all(address, operations);
        self.stop();

        result
    }
}
