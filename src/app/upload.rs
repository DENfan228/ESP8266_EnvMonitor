//! Sending the reading to the server.

use core::fmt::Write;

use heapless::String;

use crate::config::{SERVER_HOST, SERVER_PATH};
use crate::net::http;

/// GETs `SERVER_PATH?t=..&h=..` (one decimal each) and logs the outcome.
pub(super) async fn send_reading(t: f32, h: f32) {
    let mut path = String::<64>::new();
    let _ = write!(path, "{SERVER_PATH}?t={t:.1}&h={h:.1}");
    log!("Sending request to: http://{SERVER_HOST}{path}");

    match http::get(SERVER_HOST, &path).await {
        Ok(status) => log!("HTTP Response code: {status}"),
        Err(error) => log!("HTTP request failed: {error:?}"),
    }
}
