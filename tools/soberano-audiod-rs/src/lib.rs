// language: Rust, file: src/lib.rs, target: soberano-audiod-rs
// Library surface shared by the binary and the integration tests.

pub mod backend;
pub mod cli;
pub mod coordinator;
#[cfg(feature = "gui")]
pub mod gui;
pub mod ipc;
pub mod model;
pub mod store;
