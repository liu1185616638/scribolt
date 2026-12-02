//! Pure-Rust file handling: encoding detection, atomic I/O, CSV parsing,
//! formatting helpers, and external disk change watching.

pub mod csv_support;
pub mod encoding;
pub mod formatter;
pub mod io;
pub mod rich_doc;
pub mod watcher;
