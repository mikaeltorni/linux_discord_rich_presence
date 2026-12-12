//! Redacted Discord rich presence driven by ACC (Agent Command Center) tracker state.
//!
//! The crate reads aggregate activity statistics from the ACC tracker state
//! directory and publishes them to Discord over the local IPC socket. It publishes
//! aggregate values and the favorite model with its reasoning effort.

pub mod acc_stats;
pub mod date;
pub mod ipc;
pub mod presence;
pub mod setup;

pub mod token_stats;
