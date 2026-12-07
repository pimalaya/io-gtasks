//! # Google Tasks API v1
//!
//! `rest` mirrors the REST resource tree (`tasklists`, `tasks`); the
//! sibling modules hold the exchange, the tri-state of the writable
//! fields and the client surfaces.

#[cfg(feature = "client")]
pub mod client;
pub mod field;
pub mod rest;
#[cfg(feature = "client")]
pub mod send;
