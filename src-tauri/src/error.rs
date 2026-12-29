//! One error type for the whole launcher. Messages are written for players: they say what went wrong and what
//! to try next. Details for developers go to the log file.

use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Msg(String),
    #[error("Network error: {0}. Check your internet connection and try again.")]
    Net(String),
    #[error("File error: {0}")]
    Io(String),
    #[error("Cancelled")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn msg(text: impl Into<String>) -> Error {
    Error::Msg(text.into())
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        // never put URLs with query strings into messages (they could contain codes)
        let e = e.without_url();
        if e.is_timeout() {
            Error::Net("the server did not answer in time".into())
        } else if e.is_connect() {
            Error::Net("could not connect".into())
        } else {
            Error::Net(e.to_string())
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Msg(format!("Unexpected data: {e}"))
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Io(e.to_string())
    }
}

impl Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}
