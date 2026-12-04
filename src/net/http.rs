//! A minimal HTTP/1.1 GET client on lwIP's raw TCP API: resolves the host,
//! sends the request and returns the response's status code. lwIP's
//! callbacks run in the SDK's context and only record what happened; the
//! async side waits for those records.
//!
//! One request at a time (the state is static).

use core::cell::RefCell;
use core::ffi::{c_char, c_void};
use core::fmt::Write;

use critical_section::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, with_timeout};
use heapless::{String, Vec};

use crate::platform::ffi::{self, IpAddr, Pbuf, TcpPcb};

/// Same as the Arduino HTTPClient's default.
pub const TIMEOUT: Duration = Duration::from_secs(5);

const PORT: u16 = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The host name didn't resolve.
    Dns,
    /// lwIP couldn't allocate a connection.
    OutOfMemory,
    /// lwIP reported this error code (e.g. -4 no route, -13 aborted).
    Tcp(i8),
    /// The server closed the connection before sending a status line.
    NoStatus,
    /// No response within `TIMEOUT`.
    Timeout,
    /// The host name or the request doesn't fit the buffers.
    TooLong,
}

#[derive(Default)]
struct State {
    pcb: usize,
    resolved: Option<Option<IpAddr>>,
    connected: Option<ffi::Err>,
    error: Option<ffi::Err>,
    closed: bool,
    status_line: Vec<u8, 32>,
}

static STATE: Mutex<RefCell<Option<State>>> = Mutex::new(RefCell::new(None));
static CHANGED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

fn update(f: impl FnOnce(&mut State)) {
    critical_section::with(|cs| {
        if let Some(state) = STATE.borrow_ref_mut(cs).as_mut() {
            f(state);
        }
    });

    CHANGED.signal(());
}

/// Waits until `check` finds what it's looking for in the state.
async fn wait_for<T>(mut check: impl FnMut(&State) -> Option<T>) -> T {
    loop {
        let found = critical_section::with(|cs| STATE.borrow_ref(cs).as_ref().and_then(&mut check));

        if let Some(found) = found {
            return found;
        }

        CHANGED.wait().await;
    }
}

/// Sends `GET path` to `host` and returns the response's status code.
pub async fn get(host: &str, path: &str) -> Result<u16, Error> {
    critical_section::with(|cs| *STATE.borrow_ref_mut(cs) = Some(State::default()));
    CHANGED.reset();

    let result = with_timeout(TIMEOUT, request(host, path))
        .await
        .unwrap_or(Err(Error::Timeout));

    let pcb =
        critical_section::with(|cs| STATE.borrow_ref_mut(cs).take().map_or(0, |state| state.pcb));
    if pcb != 0 {
        close(pcb as *mut TcpPcb);
    }

    result
}

async fn request(host: &str, path: &str) -> Result<u16, Error> {
    let address = resolve(host).await?;

    let pcb = unsafe { ffi::tcp_new() };
    if pcb.is_null() {
        return Err(Error::OutOfMemory);
    }

    update(|state| state.pcb = pcb as usize);

    unsafe {
        ffi::tcp_arg(pcb, core::ptr::null_mut());
        ffi::tcp_recv(pcb, Some(on_recv));
        ffi::tcp_err(pcb, Some(on_err));
    }

    let err = unsafe { ffi::tcp_connect(pcb, &address, PORT, on_connected) };
    if err != ffi::ERR_OK {
        return Err(Error::Tcp(err));
    }

    let err = wait_for(|state| state.connected.or(state.error)).await;
    if err != ffi::ERR_OK {
        return Err(Error::Tcp(err));
    }

    let mut request = String::<256>::new();
    write!(
        request,
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: ESP8266\r\nConnection: close\r\n\r\n"
    )
    .map_err(|_| Error::TooLong)?;

    let err = unsafe {
        ffi::tcp_write(
            pcb,
            request.as_ptr().cast(),
            request.len() as u16,
            ffi::TCP_WRITE_FLAG_COPY,
        )
    };

    if err != ffi::ERR_OK {
        return Err(Error::Tcp(err));
    }

    unsafe { ffi::tcp_output(pcb) };

    wait_for(|state| {
        if let Some(status) = parse_status(&state.status_line) {
            Some(Ok(status))
        } else if let Some(err) = state.error {
            Some(Err(Error::Tcp(err)))
        } else if state.closed {
            Some(Err(Error::NoStatus))
        } else {
            None
        }
    })
    .await
}

async fn resolve(host: &str) -> Result<IpAddr, Error> {
    let mut name = String::<64>::new();
    name.push_str(host).map_err(|_| Error::TooLong)?;
    name.push('\0').map_err(|_| Error::TooLong)?;

    let mut address = IpAddr::default();
    let err = unsafe {
        ffi::dns_gethostbyname(
            name.as_ptr().cast(),
            &mut address,
            on_dns_found,
            core::ptr::null_mut(),
        )
    };

    match err {
        ffi::ERR_OK => Ok(address),
        ffi::ERR_INPROGRESS => wait_for(|state| state.resolved).await.ok_or(Error::Dns),
        _ => Err(Error::Dns),
    }
}

/// Detaches the callbacks and closes the connection (aborting it if lwIP
/// can't close it right now).
fn close(pcb: *mut TcpPcb) {
    unsafe {
        ffi::tcp_arg(pcb, core::ptr::null_mut());
        ffi::tcp_recv(pcb, None);
        ffi::tcp_err(pcb, None);

        if ffi::tcp_close(pcb) != ffi::ERR_OK {
            ffi::tcp_abort(pcb);
        }
    }
}

/// The status code from "HTTP/1.x NNN ...", once the whole line is in.
fn parse_status(line: &[u8]) -> Option<u16> {
    let end = line.windows(2).position(|pair| pair == b"\r\n")?;
    let line = core::str::from_utf8(&line[..end]).ok()?;
    let mut parts = line.split(' ');

    parts.next()?.starts_with("HTTP/").then_some(())?;
    parts.next()?.parse().ok()
}

// --- lwIP callbacks ---

unsafe extern "C" fn on_dns_found(_name: *const c_char, address: *const IpAddr, _arg: *mut c_void) {
    let address = unsafe { address.as_ref() }.copied();
    update(|state| state.resolved = Some(address));
}

unsafe extern "C" fn on_connected(_arg: *mut c_void, _pcb: *mut TcpPcb, err: ffi::Err) -> ffi::Err {
    update(|state| state.connected = Some(err));
    ffi::ERR_OK
}

unsafe extern "C" fn on_recv(
    _arg: *mut c_void,
    pcb: *mut TcpPcb,
    p: *mut Pbuf,
    _err: ffi::Err,
) -> ffi::Err {
    if p.is_null() {
        update(|state| state.closed = true);
        return ffi::ERR_OK;
    }

    let total = unsafe { (*p).tot_len };
    let mut chunk = [0u8; 32];
    let copied =
        unsafe { ffi::pbuf_copy_partial(p, chunk.as_mut_ptr().cast(), chunk.len() as u16, 0) };

    // Only the start of the response matters; acknowledge all of it.
    unsafe {
        ffi::tcp_recved(pcb, total);
        ffi::pbuf_free(p);
    }

    update(|state| {
        let room = state.status_line.capacity() - state.status_line.len();
        let _ = state
            .status_line
            .extend_from_slice(&chunk[..usize::from(copied).min(room)]);
    });

    ffi::ERR_OK
}

/// lwIP has already freed the connection when this is called.
unsafe extern "C" fn on_err(_arg: *mut c_void, err: ffi::Err) {
    update(|state| {
        state.pcb = 0;
        state.error = Some(err);
    });
}

#[cfg(test)]
mod tests {
    use super::parse_status;

    #[test]
    fn parses_the_status_code() {
        assert_eq!(parse_status(b"HTTP/1.1 200 OK\r\n"), Some(200));
        assert_eq!(
            parse_status(b"HTTP/1.0 503 Service Unavailable\r\nServer"),
            Some(503)
        );
    }

    #[test]
    fn waits_for_the_whole_status_line() {
        assert_eq!(parse_status(b"HTTP/1.1 20"), None);
    }

    #[test]
    fn rejects_lines_that_are_not_http() {
        assert_eq!(parse_status(b"SSH-2.0-OpenSSH\r\n"), None);
    }
}
