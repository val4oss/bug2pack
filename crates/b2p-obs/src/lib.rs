//! BuildService adapter for OBS and IBS (through `osc`).

pub mod client;
pub mod dto;
pub mod runner;

pub use client::{DEFAULT_IBS_URL, DEFAULT_OBS_URL, ObsAdapter};
pub use runner::{DEFAULT_TIMEOUT, OscRunner, ProcessOscRunner};
