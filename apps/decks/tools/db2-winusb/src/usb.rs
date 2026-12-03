//! The transport the engine talks to. The real WinUSB device (`winusb.rs`) and the simulated
//! DB2 (`fake.rs`) both implement [`Usb`], so every experiment runs unchanged on either.
//!
//! The model is the one WinUSB gives: control requests are synchronous and bounded; pipe
//! transfers are submitted and complete later, in order per pipe, through one completion queue.

use crate::protocol::Setup;
use std::fmt;

/// How a pipe transfer ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    /// Cancelled by an abort (ERROR_OPERATION_ABORTED on WinUSB).
    Cancelled,
    /// Any other error, with the OS code (0 in the fake).
    Failed(u32),
}

#[derive(Clone, Debug)]
pub struct Completion {
    pub tag: u64,
    pub ep: u8,
    pub status: Status,
    /// IN: the bytes received. OUT: empty.
    pub data: Vec<u8>,
    /// When the harness saw the completion (microseconds on the transport's clock).
    pub at_us: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsbError {
    /// The device stalled the request (ERROR_GEN_FAILURE on WinUSB): retry is allowed.
    Stall,
    /// The request's guard expired: stop, never retry, never overlap another request.
    Timeout,
    /// The device has left (cable, soft reset, re-enumeration).
    Gone,
    /// The host stack would not send the request (e.g. WinUSB and SET_CONFIGURATION).
    Refused(String),
    /// Any other OS error.
    Os(u32),
}

impl fmt::Display for UsbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UsbError::Stall => write!(f, "stalled"),
            UsbError::Timeout => write!(f, "guard expired"),
            UsbError::Gone => write!(f, "device gone"),
            UsbError::Refused(s) => write!(f, "refused by the host stack ({s})"),
            UsbError::Os(e) => write!(f, "OS error {e}"),
        }
    }
}

pub trait Usb {
    /// Monotonic clock in microseconds.
    fn now_us(&mut self) -> u64;
    /// Waits; completions that arrive meanwhile are queued, not lost.
    fn sleep_us(&mut self, us: u64);
    /// A bounded control request on EP0. `data` is the data stage (read into for IN requests).
    /// Returns the bytes transferred.
    fn control(&mut self, setup: Setup, data: &mut [u8]) -> Result<usize, UsbError>;
    /// SET_INTERFACE on interface `iface`.
    fn set_alt(&mut self, iface: u8, alt: u8) -> Result<(), UsbError>;
    /// Queues a transfer on `ep`. OUT: `buf` is the data. IN: `buf.len()` is the size read.
    fn submit(&mut self, ep: u8, buf: Vec<u8>) -> Result<u64, UsbError>;
    /// The next completion, or None if none arrives within `timeout_us`.
    fn wait(&mut self, timeout_us: u64) -> Option<Completion>;
    /// Cancels every transfer pending on `ep` (they complete as `Cancelled`).
    fn abort(&mut self, ep: u8) -> Result<(), UsbError>;
    /// Resets the pipe and clears an endpoint halt (CLEAR_FEATURE(ENDPOINT_HALT)).
    fn clear_halt(&mut self, ep: u8) -> Result<(), UsbError>;
    /// Closes and reopens the device after it re-enumerated, waiting at most `within_us`.
    fn reopen(&mut self, within_us: u64) -> Result<(), UsbError>;
}
