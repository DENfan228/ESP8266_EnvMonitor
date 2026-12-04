//! The Arduino core's pin functions, routed to the device models. The pin
//! numbers are GPIO numbers, as on the ESP8266.

use std::ffi::c_int;
use std::sync::{Mutex, MutexGuard};

use super::dht22::Dht22Model;
use super::frame::Frame;
use super::ssd1306::I2cBus;
use crate::drivers::gpio::{D1, D2, D5, D6, D7};
use crate::platform::ffi::{INPUT_PULLUP, OUTPUT};

// The pin modes the firmware doesn't use (Arduino.h).
const INPUT: u8 = 0x00;
const OUTPUT_OPEN_DRAIN: u8 = 0x03;

/// One GPIO pin: its mode (`pinMode`) and output latch (`digitalWrite`).
#[derive(Clone, Copy)]
struct Gpio {
    mode: u8,
    latch_high: bool,
}

impl Gpio {
    /// Whether the pin pulls its line low.
    fn driven_low(self) -> bool {
        is_output(self.mode) && !self.latch_high
    }

    /// Whether the pin drives its line high, which shorts it whenever a device
    /// pulls it low (open-drain lines must only ever be released).
    fn driven_high(self) -> bool {
        self.mode == OUTPUT && self.latch_high
    }
}

fn is_output(mode: u8) -> bool {
    mode == OUTPUT || mode == OUTPUT_OPEN_DRAIN
}

struct Board {
    gpio: [Gpio; 17],
    // Whether the modules have pull-up resistors on their lines. Without them,
    // a released line only goes high if the pin's internal pull-up is on.
    external_pullups: bool,
    // How many times the firmware drove an open-drain line high.
    drive_conflicts: u32,
    dht: Dht22Model,
    // (SCL, SDA, bus) for the temperature and the humidity display.
    buses: [(u8, u8, I2cBus); 2],
}

impl Board {
    fn new() -> Self {
        Self {
            // After reset the pins are inputs without pull-ups.
            gpio: [Gpio {
                mode: INPUT,
                latch_high: false,
            }; 17],
            external_pullups: true,
            drive_conflicts: 0,
            dht: Dht22Model::default(),
            buses: [(D7, D5, I2cBus::new(0)), (D2, D1, I2cBus::new(1))],
        }
    }

    /// The level the MCU puts on a line: low if it drives it low, high if it
    /// releases it and something pulls it up, low (floating) otherwise.
    fn level(&self, pin: u8) -> bool {
        let gpio = self.gpio[pin as usize];

        !gpio.driven_low()
            && (self.external_pullups || gpio.mode == INPUT_PULLUP || gpio.driven_high())
    }

    /// Tells the device on `pin` about a change of the pin's mode or latch.
    fn update(&mut self, pin: u8) {
        if self.gpio[pin as usize].driven_high() {
            self.drive_conflicts += 1;
        }

        if pin == D6 {
            let low = !self.level(pin);
            self.dht.drive(low);
        }

        for index in 0..self.buses.len() {
            let (scl, sda, _) = self.buses[index];
            if pin == scl || pin == sda {
                let (scl_high, sda_high) = (self.level(scl), self.level(sda));
                self.buses[index].2.drive(scl_high, sda_high);
            }
        }
    }
}

static BOARD: Mutex<Option<Board>> = Mutex::new(None);

fn board() -> MutexGuard<'static, Option<Board>> {
    let mut board = BOARD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    board.get_or_insert_with(Board::new);

    board
}

pub(super) fn reset() {
    *board() = Some(Board::new());
}

pub(super) fn display_frame(display: usize) -> Frame {
    board().as_ref().unwrap().buses[display]
        .2
        .controller
        .frame
        .clone()
}

pub(super) fn set_external_pullups(present: bool) {
    let mut guard = board();
    let board = guard.as_mut().unwrap();
    board.external_pullups = present;

    for pin in [D6, D7, D5, D2, D1] {
        board.update(pin);
    }
}

pub(super) fn drive_conflicts() -> u32 {
    board().as_ref().unwrap().drive_conflicts
}

#[unsafe(no_mangle)]
pub extern "C" fn pinMode(pin: u8, mode: u8) {
    let mut guard = board();
    let board = guard.as_mut().unwrap();
    board.gpio[pin as usize].mode = mode;
    board.update(pin);
}

#[unsafe(no_mangle)]
pub extern "C" fn digitalWrite(pin: u8, value: u8) {
    let mut guard = board();
    let board = guard.as_mut().unwrap();
    board.gpio[pin as usize].latch_high = value != 0;
    board.update(pin);
}

#[unsafe(no_mangle)]
pub extern "C" fn digitalRead(pin: u8) -> c_int {
    c_int::from(line_high(pin))
}

fn line_high(pin: u8) -> bool {
    let guard = board();
    let board = guard.as_ref().unwrap();

    if pin == D6 {
        return board.level(pin) && board.dht.line_high();
    }

    for (scl, sda, bus) in &board.buses {
        if pin == *scl {
            return bus.scl_line();
        }

        if pin == *sda {
            return bus.sda_line();
        }
    }

    board.level(pin)
}
