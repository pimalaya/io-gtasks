//! # Google Tasks client error
//!
//! [`GtasksClientError`], what every method of the client surfaces fails
//! with: a Tasks exchange, or the implementor's own transport.

use core::fmt;

use alloc::boxed::Box;

use io_http::coroutine::{HttpSendError, http_send_error};

use crate::v1::send::GtasksSendError;

/// Errors returned by the client surfaces.
#[derive(Debug)]
pub enum GtasksClientError {
    /// A Tasks exchange failed.
    Send(GtasksSendError),
    /// The implementor's own transport failed.
    ///
    /// [`GtasksClientStd`] answers its network failures to the
    /// coroutine, so they come back in its error; this variant is for
    /// failures outside any coroutine, such as a JNI upcall or a
    /// runtime-specific socket error.
    ///
    /// [`GtasksClientStd`]: crate::v1::client::std::GtasksClientStd
    Transport(Box<dyn core::error::Error + Send + Sync>),
}

impl GtasksClientError {
    /// The HTTP exchange failure this error comes from, if any, whatever
    /// the method: the connection could not be opened
    /// ([`HttpSendError::Connect`], no byte of the request written), was
    /// lost or interrupted once the exchange started
    /// ([`HttpSendError::Net`]), or the response could not be read
    /// ([`HttpSendError::Send`]).
    ///
    /// `None` for a failure of the Tasks API's own: a status, a redirect,
    /// a response that does not parse, an argument refused; and `None`
    /// for a request refused before any byte of it was sent
    /// ([`HttpSendError::is_refused`]), which fails the same way when sent
    /// again.
    ///
    /// It walks the source chain with io-http's [`http_send_error`], so
    /// that a caller tells a network failure from a refusal without
    /// matching every method's error.
    pub fn http_send_error(&self) -> Option<&HttpSendError> {
        match self {
            Self::Transport(err) => http_send_error(err.as_ref()),
            err => http_send_error(err),
        }
    }
}

impl fmt::Display for GtasksClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(err) => fmt::Display::fmt(err, f),
            Self::Transport(err) => fmt::Display::fmt(err, f),
        }
    }
}

impl core::error::Error for GtasksClientError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Send(err) => err.source(),
            Self::Transport(err) => err.source(),
        }
    }
}

impl From<GtasksSendError> for GtasksClientError {
    fn from(err: GtasksSendError) -> Self {
        Self::Send(err)
    }
}
