//! Kontrol X1 MK1 (HV-008): both units through Native Instruments' own installed driver, the
//! way the original reaches them (no WinUSB, no driver change). Protocol facts and the control
//! map: reference/parity/x1mk1-usb.md ("Proven on the laptop") and x1mk1-map.json.
//!
//! Parts:
//! - **Protocol** (pure): the driver's messages to control events (`Parser`), the batch the
//!   first read returns (`batch_messages`), the serial in the interface path, the LED command.
//! - **Preferences** (`X1Settings`, Preferences > Traktor X1): Default Setups, LED brightness,
//!   SHIFT / HOTCUE hold or toggle, knob calibration; saved as x1.txt in the app's data folder.
//! - **Mapping** (pure, UI thread, HV-048): a `Mapping` gives every `Control` a `Job` per `Layer`
//!   (normal, SHIFT, HOTCUE, HOTCUE+SHIFT), Traktor's default by default, saved per unit serial
//!   (x1-mapping-<serial>.txt); `clashes` flags a job twice in a layer or a layer key mapped
//!   away. `Mapper` runs a unit's mapping (soft takeover for the knobs, Learn); `led_frame`
//!   lights each button by its job. `import_tsi` reads Traktor 3's Traktor Settings.tsi.
//! - **Device** (threads): a scan thread finds the units every second; one thread per unit opens
//!   it, starts its reports, reads (one read always pending), writes the LED frame when it
//!   changed (at most 60 a second) and reconnects after an unplug. Nothing here touches the
//!   audio thread: the UI thread applies the `Act`s through the keyboard's paths.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::engine::{Engine, HOTCUES, NDECKS};
use crate::fx::FxMode;
use crate::keyboard::{Ctl, Effect};
use crate::transport::{MoveMode, MoveSize};


mod protocol;
mod mapping;
mod device;
#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub(crate) use protocol::*;
#[allow(unused_imports)]
pub(crate) use mapping::*;
#[allow(unused_imports)]
pub(crate) use device::*;
