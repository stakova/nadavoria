use std::fmt;

use crate::log::redact;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// The network failed; the text is already free of URLs.
    Net(String),
    Http(u16),
    /// YouTube refused what may work later or with another visitor.
    Refused(String),
    /// This video does not play here; the text is YouTube's own reason.
    Unplayable(String),
    Parse(&'static str),
    Io(std::io::Error),
    SignedOut,
    SessionRejected,
    Cancelled,
}

impl Error {
    pub fn net(e: impl fmt::Display) -> Error {
        Error::Net(redact(e.to_string().trim_start_matches("io: ")))
    }

    pub fn retryable(&self) -> bool {
        matches!(self, Error::Net(_) | Error::Refused(_) | Error::Http(429 | 500..=599))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Net(_) => f.write_str(
                "No answer from the internet. Check your connection, and the proxy in Settings if you use one.",
            ),
            Error::Http(code) => write!(f, "YouTube answered HTTP {code}"),
            Error::Refused(why) | Error::Unplayable(why) => f.write_str(why),
            Error::Parse(what) => write!(f, "YouTube's answer was not understood ({what})"),
            Error::Io(e) => write!(f, "File problem: {e}"),
            Error::SignedOut => f.write_str("Sign in to YouTube Music first"),
            Error::SessionRejected => {
                f.write_str("YouTube no longer accepts this sign-in. Paste a fresh Cookie header.")
            }
            Error::Cancelled => f.write_str("Cancelled"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retryable_is_for_passing_trouble_only() {
        assert!(Error::Net("x".into()).retryable());
        assert!(Error::Refused("x".into()).retryable());
        assert!(Error::Http(503).retryable() && Error::Http(429).retryable());
        assert!(!Error::Http(404).retryable());
        assert!(!Error::Unplayable("x".into()).retryable());
    }
}
