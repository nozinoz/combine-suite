//! HV-036 P1: a WinUSB streaming harness for the Allen & Heath Xone:DB2 (audio firmware 1.2.0).
//!
//! Everything about the device here comes from the repo's own notes, in our own words:
//! `reference/handoff/db2-driver-plan.md` ("Protocol facts to implement") and
//! `reference/parity/db2-root-cause.md` (sections 2, 4 and 5). No driver code was copied.
//!
//! Layout:
//! - [`protocol`]: endpoints, vendor/class requests, transfer geometry.
//! - [`codec`]: the 512-byte PCM packet layouts (our reading of the notes).
//! - [`usb`]: the transport trait the engine talks to, so the real device and the fake are
//!   interchangeable.
//! - [`fake`]: a simulated DB2 with a configurable "halt" rule, used by every unit test.
//! - [`handshake`], [`stream`]: start-up sequence and the streaming engine with its IN watchdog.
//! - [`experiments`]: the P1 probe and the three experiments from the HV-036 row.
//! - `winusb` (Windows only): the real WinUSB transport (raw Win32, loaded at run time).

pub mod codec;
pub mod experiments;
pub mod fake;
pub mod handshake;
pub mod protocol;
pub mod stream;
pub mod usb;
#[cfg(windows)]
pub mod winusb;
