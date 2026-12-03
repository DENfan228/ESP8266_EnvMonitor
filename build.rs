//! On the host (tests, rust-analyzer, the benchmark), links the crate against
//! the simulator in sim/ and the real rust_shim.cpp compiled for it. On the
//! ESP8266 target it does nothing: PlatformIO compiles the shim and links the
//! crate into the Arduino firmware.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/rust_shim.cpp");
    println!("cargo:rerun-if-changed=sim");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("none") {
        return;
    }

    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include("sim/include")
        .include("sim")
        .files(["sim/world.cpp", "sim/arduino.cpp", "src/rust_shim.cpp"])
        .warnings(true)
        .compile("envmonitor_sim");
}
