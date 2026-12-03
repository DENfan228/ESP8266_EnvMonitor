//! On a panic: report it on the serial port, then deep-sleep so the next wake
//! starts over (and the battery isn't drained by a hung device).

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    use core::fmt::Write;

    let mut msg = heapless::String::<160>::new();
    let _ = writeln!(msg, "\npanic: {info}");

    super::system::serial_write(&msg);
    super::system::deep_sleep(crate::config::SLEEP_US)
}
