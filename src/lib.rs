//! KilJoy: everything except the process entry point (`main.rs`).
//! Kept as a library so `cargo test` runs without the run-as-administrator manifest.

pub mod app;
pub mod config;
mod console;
pub mod fans;
mod hardware;
mod hp_bios;
mod modes;
pub mod omen_key;
pub mod platform;
mod services;
mod theme;
