//! # Google Tasks API v1
//!
//! `rest` mirrors the REST resource tree (`tasklists`, `tasks`); the
//! sibling modules hold the exchange, the tri-state of the writable
//! fields, and the commands extending io-free's runners with the session
//! they are lent.

#[cfg(feature = "client")]
pub mod client;
pub mod field;
pub mod rest;
#[cfg(feature = "client")]
pub mod send;
