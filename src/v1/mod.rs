//! Google Tasks API v1.
//!
//! `rest` mirrors the REST resource tree (`tasklists`, `tasks`); the
//! sibling modules hold the exchange, the tri-state of the writable
//! fields, the query serializer and the client surfaces.

#[cfg(feature = "client")]
pub mod client;
pub mod field;
#[cfg(feature = "client")]
pub mod query;
pub mod rest;
#[cfg(feature = "client")]
pub mod send;
