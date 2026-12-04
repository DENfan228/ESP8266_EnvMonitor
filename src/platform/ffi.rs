//! C functions the firmware calls: the Arduino core's C API, Espressif's
//! NONOS SDK (Wi-Fi, RTC memory, deep sleep, ROM) and lwIP (DNS, TCP).
//!
//! On the ESP8266 they come from the Arduino core and the SDK libraries that
//! PlatformIO links in. On the host, `sim` defines the same symbols.
//! Struct layouts follow the headers of Arduino core 3.1 / NONOS SDK 2.2.x
//! (`tools/sdk/include/user_interface.h`) and lwIP 2.1 with IPv6 off.

use core::ffi::{c_char, c_int, c_void};

// --- Arduino core ---

unsafe extern "C" {
    pub fn micros64() -> u64;
    /// Waits while letting the SDK run (Wi-Fi, timers, watchdog).
    pub fn delay(ms: u32);
    /// Busy-waits without yielding.
    pub fn delayMicroseconds(us: u32);
    pub fn pinMode(pin: u8, mode: u8);
    pub fn digitalWrite(pin: u8, value: u8);
    pub fn digitalRead(pin: u8) -> c_int;
    pub fn uart_init(
        uart: c_int,
        baud: c_int,
        config: c_int,
        mode: c_int,
        tx_pin: c_int,
        rx_size: usize,
        invert: bool,
    ) -> *mut c_void;
    pub fn uart_write(uart: *mut c_void, data: *const c_char, len: usize) -> usize;
    /// Hands control back to the SDK; deep sleep starts from there.
    pub fn esp_suspend();
}

pub const OUTPUT: u8 = 0x01;
pub const INPUT_PULLUP: u8 = 0x02;
pub const LOW: u8 = 0;
pub const UART0: c_int = 0;
pub const UART_8N1: c_int = 0x1c;
pub const UART_TX_ONLY: c_int = 2;

// --- NONOS SDK and ROM ---

pub const NULL_MODE: u8 = 0x00;
pub const STATION_MODE: u8 = 0x01;
pub const NONE_SLEEP_T: u32 = 0;
pub const AUTH_OPEN: u32 = 0;
pub const AUTH_WPA_PSK: u32 = 2;
/// Deep sleep option: RF calibration as configured in the init data.
pub const RF_DEFAULT: u8 = 0;
/// The UART's interrupt, masked while changing the Wi-Fi config like the
/// Arduino core does.
pub const ETS_UART_INUM: u32 = 5;

pub const EVENT_STAMODE_CONNECTED: u32 = 0;
pub const EVENT_STAMODE_DISCONNECTED: u32 = 1;
pub const EVENT_STAMODE_GOT_IP: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FastScanThreshold {
    pub rssi: i8,
    pub authmode: u32,
}

/// `struct station_config` for NONOS SDK < 3.0 (no channel field).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StationConfig {
    pub ssid: [u8; 32],
    pub password: [u8; 64],
    pub bssid_set: u8,
    pub bssid: [u8; 6],
    pub threshold: FastScanThreshold,
}

const _: () = assert!(size_of::<StationConfig>() == 112);

/// `Event_StaMode_Connected_t`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StaModeConnected {
    pub ssid: [u8; 32],
    pub ssid_len: u8,
    pub bssid: [u8; 6],
    pub channel: u8,
}

/// `Event_Info_u`, with only the member we read; `_size` gives it the C
/// union's size and alignment (largest member 40 bytes, 32-bit fields).
#[repr(C)]
#[derive(Clone, Copy)]
pub union EventInfo {
    pub connected: StaModeConnected,
    pub _size: [u32; 10],
}

/// `System_Event_t`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SystemEvent {
    pub event: u32,
    pub info: EventInfo,
}

const _: () = assert!(size_of::<SystemEvent>() == 44);

pub type WifiEventHandler = unsafe extern "C" fn(event: *mut SystemEvent);

unsafe extern "C" {
    pub fn wifi_fpm_get_sleep_type() -> u32;
    pub fn wifi_fpm_do_wakeup();
    pub fn wifi_fpm_close();
    pub fn wifi_get_opmode() -> u8;
    pub fn wifi_set_opmode_current(mode: u8) -> bool;
    pub fn wifi_station_set_config_current(config: *mut StationConfig) -> bool;
    pub fn wifi_station_connect() -> bool;
    pub fn wifi_station_disconnect() -> bool;
    pub fn wifi_set_channel(channel: u8) -> bool;
    pub fn wifi_station_dhcpc_start() -> bool;
    pub fn wifi_set_event_handler_cb(handler: WifiEventHandler);

    pub fn system_rtc_mem_read(block: u8, data: *mut c_void, size: u16) -> bool;
    pub fn system_rtc_mem_write(block: u8, data: *const c_void, size: u16) -> bool;
    pub fn system_deep_sleep_set_option(option: u8) -> bool;
    pub fn system_deep_sleep(us: u64) -> bool;

    pub fn ets_isr_mask(mask: u32);
    pub fn ets_isr_unmask(mask: u32);
}

/// First RTC memory block (4 bytes each) for the application; the SDK uses
/// blocks 0-63, the application has 128 blocks (512 bytes) after them.
pub const RTC_USER_BLOCK: u8 = 64;
pub const RTC_USER_BLOCKS: usize = 128;

// --- lwIP 2.1 ---

pub type Err = i8;
pub const ERR_OK: Err = 0;
pub const ERR_INPROGRESS: Err = -5;

/// `ip_addr_t` with IPv6 disabled.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IpAddr {
    pub addr: u32,
}

/// Opaque `struct tcp_pcb`.
#[repr(C)]
pub struct TcpPcb {
    _private: [u8; 0],
}

/// The leading fields of `struct pbuf`; the rest is never accessed.
#[repr(C)]
pub struct Pbuf {
    pub next: *mut Pbuf,
    pub payload: *mut c_void,
    pub tot_len: u16,
    pub len: u16,
}

pub const TCP_WRITE_FLAG_COPY: u8 = 0x01;

pub type DnsFoundFn = unsafe extern "C" fn(name: *const c_char, addr: *const IpAddr, arg: *mut c_void);
pub type TcpConnectedFn = unsafe extern "C" fn(arg: *mut c_void, pcb: *mut TcpPcb, err: Err) -> Err;
pub type TcpRecvFn = unsafe extern "C" fn(arg: *mut c_void, pcb: *mut TcpPcb, p: *mut Pbuf, err: Err) -> Err;
pub type TcpErrFn = unsafe extern "C" fn(arg: *mut c_void, err: Err);

unsafe extern "C" {
    pub fn dns_gethostbyname(name: *const c_char, addr: *mut IpAddr, found: DnsFoundFn, arg: *mut c_void) -> Err;
    pub fn tcp_new() -> *mut TcpPcb;
    pub fn tcp_arg(pcb: *mut TcpPcb, arg: *mut c_void);
    pub fn tcp_recv(pcb: *mut TcpPcb, recv: Option<TcpRecvFn>);
    pub fn tcp_err(pcb: *mut TcpPcb, err: Option<TcpErrFn>);
    pub fn tcp_connect(pcb: *mut TcpPcb, addr: *const IpAddr, port: u16, connected: TcpConnectedFn) -> Err;
    pub fn tcp_write(pcb: *mut TcpPcb, data: *const c_void, len: u16, flags: u8) -> Err;
    pub fn tcp_output(pcb: *mut TcpPcb) -> Err;
    pub fn tcp_recved(pcb: *mut TcpPcb, len: u16);
    pub fn tcp_close(pcb: *mut TcpPcb) -> Err;
    pub fn tcp_abort(pcb: *mut TcpPcb);
    pub fn pbuf_free(p: *mut Pbuf) -> u8;
    pub fn pbuf_copy_partial(p: *const Pbuf, data: *mut c_void, len: u16, offset: u16) -> u16;
}
