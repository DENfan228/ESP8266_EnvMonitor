//! `log!`: writes a formatted line to the serial port, like `println!`.

macro_rules! log {
    ($($arg:tt)*) => {{
        use core::fmt::Write as _;

        let mut line = heapless::String::<160>::new();
        let _ = writeln!(line, $($arg)*);
        $crate::platform::system::serial_write(&line);
    }};
}
