//! Crate adapters. Each adapter reads a foreign library format into neutral staged records that the
//! library's staging and identity path (crate_identity) then matches; adapters never open music files
//! for writing.
pub mod anchors;
pub mod diff;
pub mod matcher;
pub mod merge;
pub mod rekordbox_xml;
pub mod undo;
