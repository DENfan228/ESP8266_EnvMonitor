//! An SSD1306 controller (address 0x3C) on a bit-banged I²C bus: an I²C
//! target that decodes start/stop, address and data bytes from the line
//! levels and acknowledges them, and enough of the controller to track the
//! frame memory and whether the panel is on.

use super::frame::Frame;
use super::world;

const ADDRESS: u8 = 0x3C;

pub(super) struct I2cBus {
    scl: bool,
    sda_master: bool,
    // The target holds SDA low to acknowledge during the ninth clock.
    sda_ack: bool,
    in_transfer: bool,
    addressed: bool,
    got_address: bool,
    byte: u8,
    bits: u8,
    ack_clock: bool,
    bytes: Vec<u8>,
    pub(super) controller: Ssd1306Model,
}

impl I2cBus {
    pub(super) fn new(display: usize) -> Self {
        Self {
            scl: true,
            sda_master: true,
            sda_ack: false,
            in_transfer: false,
            addressed: false,
            got_address: false,
            byte: 0,
            bits: 0,
            ack_clock: false,
            bytes: Vec::new(),
            controller: Ssd1306Model::new(display),
        }
    }

    pub(super) fn scl_line(&self) -> bool {
        self.scl
    }

    pub(super) fn sda_line(&self) -> bool {
        self.sda_master && !self.sda_ack
    }

    /// The master changed what it drives on SCL or SDA.
    pub(super) fn drive(&mut self, scl: bool, sda_master: bool) {
        let (old_scl, old_sda) = (self.scl, self.sda_line());
        self.scl = scl;
        self.sda_master = sda_master;
        let sda = self.sda_line();

        if old_scl && scl && old_sda != sda {
            if sda { self.stop() } else { self.start() }
        } else if !old_scl && scl {
            self.clock_rising(sda);
        } else if old_scl && !scl {
            self.clock_falling();
        }
    }

    fn start(&mut self) {
        self.in_transfer = true;
        self.addressed = false;
        self.got_address = false;
        self.byte = 0;
        self.bits = 0;
        self.ack_clock = false;
        self.bytes.clear();
    }

    fn stop(&mut self) {
        if self.in_transfer && self.addressed {
            self.controller.transfer(&self.bytes);
        }

        self.in_transfer = false;
    }

    fn clock_rising(&mut self, sda: bool) {
        if !self.in_transfer || self.ack_clock {
            return;
        }

        self.byte = (self.byte << 1) | sda as u8;
        self.bits += 1;
    }

    fn clock_falling(&mut self) {
        if !self.in_transfer {
            return;
        }

        if self.ack_clock {
            self.ack_clock = false;
            self.sda_ack = false;
            return;
        }

        if self.bits < 8 {
            return;
        }

        let byte = self.byte;
        self.byte = 0;
        self.bits = 0;

        if !self.got_address {
            self.got_address = true;
            // Only writes to our address are acknowledged.
            self.addressed = byte == ADDRESS << 1;
        } else if self.addressed {
            self.bytes.push(byte);
        }

        if self.addressed {
            self.sda_ack = true;
            self.ack_clock = true;
        }
    }
}

pub(super) struct Ssd1306Model {
    display: usize,
    pub(super) frame: Frame,
    columns: (u8, u8),
    pages: (u8, u8),
    column: u8,
    page: u8,
}

impl Ssd1306Model {
    fn new(display: usize) -> Self {
        Self {
            display,
            frame: Frame::default(),
            columns: (0, 127),
            pages: (0, 3),
            column: 0,
            page: 0,
        }
    }

    /// One I²C write: a control byte (0x00 = commands, 0x40 = frame data)
    /// followed by the payload.
    fn transfer(&mut self, bytes: &[u8]) {
        let Some((&control, payload)) = bytes.split_first() else {
            return;
        };

        if control & 0x40 != 0 {
            self.data(payload);
        } else {
            self.commands(payload);
        }
    }

    fn commands(&mut self, mut bytes: &[u8]) {
        while let Some((&command, rest)) = bytes.split_first() {
            let arguments = match command {
                0xAE | 0xAF => {
                    let display = self.display;
                    world::with(|w| w.display_on[display] = command == 0xAF);
                    0
                }
                0x21 if rest.len() >= 2 => {
                    self.columns = (rest[0], rest[1]);
                    self.column = rest[0];
                    2
                }
                0x22 if rest.len() >= 2 => {
                    self.pages = (rest[0] & 7, rest[1] & 7);
                    self.page = rest[0] & 7;
                    2
                }
                0x20 | 0x81 | 0x8D | 0xA8 | 0xD3 | 0xD5 | 0xD9 | 0xDA | 0xDB => 1,
                0xA3 => 2,
                0x29 | 0x2A => 5,
                0x26 | 0x27 => 6,
                _ => 0,
            };

            bytes = &rest[arguments.min(rest.len())..];
        }
    }

    /// Frame data in horizontal addressing mode: fills the column window, then
    /// moves to the next page, wrapping within the page window.
    fn data(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.frame
                .set_byte(self.page as usize, self.column as usize, byte);

            if self.column >= self.columns.1 {
                self.column = self.columns.0;
                self.page = if self.page >= self.pages.1 {
                    self.pages.0
                } else {
                    self.page + 1
                };
            } else {
                self.column += 1;
            }
        }
    }
}
