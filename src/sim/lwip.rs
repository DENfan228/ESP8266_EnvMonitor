//! lwIP's DNS, TCP and pbuf functions the firmware calls (see `ffi`), with
//! an HTTP server at the other end that answers every request with the
//! configured status code.

use std::ffi::{CStr, CString, c_char, c_void};

use super::world::{self, Event, Pcb, SERVER_IP};
use crate::platform::ffi::{
    DnsFoundFn, ERR_INPROGRESS, ERR_OK, Err, IpAddr, Pbuf, TcpConnectedFn, TcpErrFn, TcpPcb,
    TcpRecvFn,
};

const ERR_RTE: Err = -4;
const ERR_ABRT: Err = -13;

/// A pbuf as the firmware sees it (`Pbuf` first), owning its data.
#[repr(C)]
pub(super) struct SimPbuf {
    header: Pbuf,
    data: Vec<u8>,
}

impl SimPbuf {
    pub(super) fn into_raw(data: Vec<u8>) -> *mut Pbuf {
        let mut pbuf = Box::new(SimPbuf {
            header: Pbuf {
                next: std::ptr::null_mut(),
                payload: std::ptr::null_mut(),
                tot_len: data.len() as u16,
                len: data.len() as u16,
            },
            data,
        });
        pbuf.header.payload = pbuf.data.as_mut_ptr().cast();

        Box::into_raw(pbuf).cast()
    }
}

/// The response the server sends for `status`.
pub(super) fn response(status: u16) -> Vec<u8> {
    format!("HTTP/1.1 {status} OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
}

/// "http://host/path" from a request's request line and Host header.
fn request_url(request: &[u8]) -> String {
    let text = String::from_utf8_lossy(request);
    let mut lines = text.split("\r\n");

    let path = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .unwrap_or("");
    let host = lines
        .find_map(|line| line.strip_prefix("Host: "))
        .unwrap_or("");

    format!("http://{host}{path}")
}

// --- DNS ---

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dns_gethostbyname(
    name: *const c_char,
    _addr: *mut IpAddr,
    found: DnsFoundFn,
    arg: *mut c_void,
) -> Err {
    let name = CString::from(unsafe { CStr::from_ptr(name) });

    world::with(|w| {
        if !w.connected {
            return ERR_RTE;
        }
        let delay = w.model.dns_us;
        w.schedule(
            delay,
            Event::DnsFound {
                found,
                arg: arg as usize,
                name,
            },
        );
        ERR_INPROGRESS
    })
}

/// Answers a lookup: every name resolves to the simulated server.
pub(super) fn dns_found(found: DnsFoundFn, arg: usize, name: &CStr) {
    let address = IpAddr { addr: SERVER_IP };
    unsafe { found(name.as_ptr(), &address, arg as *mut c_void) };
}

// --- TCP ---

fn pcb_key(pcb: *mut TcpPcb) -> usize {
    pcb as usize
}

#[unsafe(no_mangle)]
pub extern "C" fn tcp_new() -> *mut TcpPcb {
    let pcb = Box::into_raw(Box::new(0u8)).cast::<TcpPcb>();
    world::with(|w| w.pcbs.insert(pcb_key(pcb), Pcb::default()));

    pcb
}

fn with_pcb(pcb: *mut TcpPcb, f: impl FnOnce(&mut Pcb)) {
    world::with(|w| {
        if let Some(pcb) = w.pcbs.get_mut(&pcb_key(pcb)) {
            f(pcb);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn tcp_arg(pcb: *mut TcpPcb, arg: *mut c_void) {
    with_pcb(pcb, |p| p.arg = arg as usize);
}

#[unsafe(no_mangle)]
pub extern "C" fn tcp_recv(pcb: *mut TcpPcb, recv: Option<TcpRecvFn>) {
    with_pcb(pcb, |p| p.recv = recv);
}

#[unsafe(no_mangle)]
pub extern "C" fn tcp_err(pcb: *mut TcpPcb, err: Option<TcpErrFn>) {
    with_pcb(pcb, |p| p.err = err);
}

#[unsafe(no_mangle)]
pub extern "C" fn tcp_connect(
    pcb: *mut TcpPcb,
    _addr: *const IpAddr,
    _port: u16,
    connected: TcpConnectedFn,
) -> Err {
    world::with(|w| {
        if !w.connected {
            return ERR_RTE;
        }

        if let Some(p) = w.pcbs.get_mut(&pcb_key(pcb)) {
            p.connected = Some(connected);
        }

        let delay = w.model.tcp_connect_us;
        w.schedule(delay, Event::TcpConnected { pcb: pcb_key(pcb) });

        ERR_OK
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tcp_write(
    pcb: *mut TcpPcb,
    data: *const c_void,
    len: u16,
    _flags: u8,
) -> Err {
    let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), usize::from(len)) };
    with_pcb(pcb, |p| p.request.extend_from_slice(bytes));
    ERR_OK
}

/// Once the whole request is in, the server answers after `http_us`.
#[unsafe(no_mangle)]
pub extern "C" fn tcp_output(pcb: *mut TcpPcb) -> Err {
    world::with(|w| {
        let Some(p) = w.pcbs.get_mut(&pcb_key(pcb)) else {
            return;
        };

        if p.responded || !p.request.windows(4).any(|window| window == b"\r\n\r\n") {
            return;
        }

        p.responded = true;
        let url = request_url(&p.request);
        w.http_requests += 1;
        w.last_url = url;

        let delay = w.model.http_us;
        w.schedule(delay, Event::TcpResponse { pcb: pcb_key(pcb) });
    });
    ERR_OK
}

#[unsafe(no_mangle)]
pub extern "C" fn tcp_recved(_pcb: *mut TcpPcb, _len: u16) {}

fn free_pcb(pcb: *mut TcpPcb) -> Option<Pcb> {
    let removed = world::with(|w| w.pcbs.remove(&pcb_key(pcb)));

    if removed.is_some() {
        drop(unsafe { Box::from_raw(pcb.cast::<u8>()) });
    }

    removed
}

#[unsafe(no_mangle)]
pub extern "C" fn tcp_close(pcb: *mut TcpPcb) -> Err {
    free_pcb(pcb);
    ERR_OK
}

/// Like lwIP, reports ERR_ABRT to the error callback if one is still set.
#[unsafe(no_mangle)]
pub extern "C" fn tcp_abort(pcb: *mut TcpPcb) {
    if let Some(Pcb {
        err: Some(err),
        arg,
        ..
    }) = free_pcb(pcb)
    {
        unsafe { err(arg as *mut c_void, ERR_ABRT) };
    }
}

/// Calls the connection's callback, if the connection still exists.
pub(super) fn tcp_connected(pcb: usize) {
    let callback = world::with(|w| {
        w.pcbs
            .get(&pcb)
            .and_then(|p| p.connected.map(|f| (f, p.arg)))
    });

    if let Some((connected, arg)) = callback {
        unsafe { connected(arg as *mut c_void, pcb as *mut TcpPcb, ERR_OK) };
    }
}

/// Delivers `data` (or the remote close, for `None`) to the receive callback.
pub(super) fn tcp_deliver(pcb: usize, data: Option<Vec<u8>>) {
    let callback = world::with(|w| w.pcbs.get(&pcb).and_then(|p| p.recv.map(|f| (f, p.arg))));
    let Some((recv, arg)) = callback else {
        return;
    };

    let pbuf = data.map_or(std::ptr::null_mut(), SimPbuf::into_raw);
    unsafe { recv(arg as *mut c_void, pcb as *mut TcpPcb, pbuf, ERR_OK) };
}

// --- pbuf ---

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pbuf_free(p: *mut Pbuf) -> u8 {
    drop(unsafe { Box::from_raw(p.cast::<SimPbuf>()) });
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pbuf_copy_partial(
    p: *const Pbuf,
    data: *mut c_void,
    len: u16,
    offset: u16,
) -> u16 {
    let source = unsafe { &(*p.cast::<SimPbuf>()).data };
    let start = usize::from(offset).min(source.len());
    let count = (source.len() - start).min(usize::from(len));

    unsafe { std::ptr::copy_nonoverlapping(source[start..].as_ptr(), data.cast::<u8>(), count) };
    count as u16
}
