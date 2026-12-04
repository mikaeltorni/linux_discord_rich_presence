//! Redacted Discord rich presence driven by ACC (Agent Command Center) tracker state.
//!
//! The crate reads aggregate activity statistics from the ACC tracker state
//! directory and publishes them to Discord over the local IPC socket. Only
//! redacted, aggregate values are ever published: repository names, agent
//! types, model names and star activity are never included in the payload.

pub mod acc_stats;
pub mod date;
pub mod ipc;
pub mod presence;
pub mod setup;
