//! The clipboard on systems other than Windows: not implemented yet (ROADMAP, Linux host).

#[derive(Debug, PartialEq)]
pub enum ClipError {
    /// Another program keeps the clipboard open.
    Busy,
    /// A clipboard call failed (named).
    Failed(&'static str),
}

pub fn put(_text: &str) -> Result<(), ClipError> {
    Err(ClipError::Failed("no clipboard support on this system"))
}

pub fn holds(_text: &str) -> Result<bool, ClipError> {
    Err(ClipError::Failed("no clipboard support on this system"))
}
