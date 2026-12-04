//! The Arduino core's pin functions, routed to the device models. The pin
//! numbers are GPIO numbers, as on the ESP8266.

use std::ffi::c_int;
use std::sync::{Mutex, MutexGuard};

use super::dht22::Dht22Model;
use super::frame::Frame;
use super::ssd1306::I2cBus;
use crate::drivers::gpio::{D1, D2, D5, D6, D7};

struct Board {
    // Pins the firmware currently drives low (open drain: high = released).
    driven_low: [bool; 17],
    dht: Dht22Model,
    // (SCL, SDA, bus) for the temperature and the humidity display.
    buses: [(u8, u8, I2cBus); 2],
}

impl Board {
    fn new() -> Self {
        Self {
            driven_low: [false; 17],
            dht: Dht22Model::default(),
            buses: [(D7, D5, I2cBus::new(0)), (D2, D1, I2cBus::new(1))],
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

/// All pins act as open drain, which is how the firmware configures them.
#[unsafe(no_mangle)]
pub extern "C" fn pinMode(_pin: u8, _mode: u8) {}

#[unsafe(no_mangle)]
pub extern "C" fn digitalWrite(pin: u8, value: u8) {
    let high = value != 0;
    let mut guard = board();
    let board = guard.as_mut().unwrap();
    board.driven_low[pin as usize] = !high;

    if pin == D6 {
        board.dht.drive(!high);
    }

    let driven_low = board.driven_low;
    for (scl, sda, bus) in &mut board.buses {
        if pin == *scl || pin == *sda {
            bus.drive(!driven_low[*scl as usize], !driven_low[*sda as usize]);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn digitalRead(pin: u8) -> c_int {
    c_int::from(line_high(pin))
}

fn line_high(pin: u8) -> bool {
    let guard = board();
    let board = guard.as_ref().unwrap();

    if pin == D6 {
        return !board.driven_low[pin as usize] && board.dht.line_high();
    }

    for (scl, sda, bus) in &board.buses {
        if pin == *scl {
            return bus.scl_line();
        }

        if pin == *sda {
            return bus.sda_line();
        }
    }

    !board.driven_low[pin as usize]
}
