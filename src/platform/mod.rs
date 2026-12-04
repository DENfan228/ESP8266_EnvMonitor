//! The ESP8266/Arduino platform under the firmware: the C API declarations,
//! Embassy's executor and time driver, synchronization, and system services.

pub(crate) mod executor;
pub(crate) mod ffi;
#[cfg(target_os = "none")]
mod panic;
pub(crate) mod sync;
pub(crate) mod system;
pub(crate) mod time;
