//! In-app updates: checks against the GitHub releases of HydrosPlays/Pelagix, the What's-new
//! notes after an update, and for the installed copy the signed setup of the new version through
//! the Tauri updater. Same `UpdateState` snapshots and events as the Electron build; see service.rs.

pub mod installer;
pub mod manifest;
pub mod model;
pub mod releases;
pub mod service;
pub mod store;
pub mod version;
