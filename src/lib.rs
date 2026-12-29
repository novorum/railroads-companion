pub mod launcher;
pub mod patch;
pub mod pe;

use std::fmt;

#[derive(Debug)]
pub enum Error {
    InvalidPe(String),
    InvalidArgument(String),
    InvalidOutput(String),
    UnsupportedExecutable(String),
    UnsupportedPlatform(String),
    GameNotFound(String),
    PatchMismatch { patch: &'static str, offset: usize },
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPe(message) => write!(formatter, "Invalid PE executable: {message}"),
            Self::InvalidArgument(message) => write!(formatter, "{message}"),
            Self::InvalidOutput(message) => {
                write!(formatter, "Output verification failed: {message}")
            }
            Self::UnsupportedExecutable(message) => {
                write!(formatter, "Unsupported executable: {message}")
            }
            Self::UnsupportedPlatform(message) => {
                write!(formatter, "Unsupported platform: {message}")
            }
            Self::GameNotFound(message) => write!(formatter, "Game not found: {message}"),
            Self::PatchMismatch { patch, offset } => {
                write!(
                    formatter,
                    "Original bytes do not match {patch} at file offset {offset:#x}"
                )
            }
            Self::Io(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
