//! The oracle's entry points: one module per mode, each a hidden mode of the crate's `oracle` test
//! target. A mode's `run(args) -> i32` answers its exit code rather than exiting with it.

pub mod canonical_pdf;
pub mod compare;
pub mod installation;
pub mod pdfium_child;
pub mod record;
