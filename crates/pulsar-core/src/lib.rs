//! Pulsar core domain: click plans, scheduling and statistics.
//!
//! This crate is platform- and GUI-agnostic. Everything Windows-specific
//! lives in `pulsar-app`.

pub mod clock;
pub mod engine;
pub mod model;
pub mod ports;
pub mod scheduler;
pub mod stats;
pub mod testing;
