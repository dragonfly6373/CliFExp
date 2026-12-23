use std::fmt;
use std::io;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CmdError {
    Usage(String),
    Io { path: String, reason: String },
    Failed(String),
    Cancelled,
}

impl CmdError {
    #[must_use]
    pub fn usage(message: impl Into<String>) -> Self {
        Self::Usage(message.into())
    }

    #[must_use]
    pub fn failed(message: impl Into<String>) -> Self {
        Self::Failed(message.into())
    }

    #[must_use]
    pub fn io(path: impl fmt::Display, error: &io::Error) -> Self {
        Self::Io {
            path: path.to_string(),
            reason: io_reason(error),
        }
    }

    #[must_use]
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::Usage(_) => 2,
            Self::Io { .. } | Self::Failed(_) => 1,
            Self::Cancelled => 130,
        }
    }
}

impl fmt::Display for CmdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) | Self::Failed(message) => f.write_str(message),
            Self::Io { path, reason } => write!(f, "{path}: {reason}"),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for CmdError {}

#[must_use]
pub fn io_reason(error: &io::Error) -> String {
    let reason = match error.kind() {
        io::ErrorKind::NotFound => "no such file or directory",
        io::ErrorKind::PermissionDenied => "permission denied",
        io::ErrorKind::AlreadyExists => "file exists",
        io::ErrorKind::NotADirectory => "not a directory",
        io::ErrorKind::IsADirectory => "is a directory",
        io::ErrorKind::DirectoryNotEmpty => "directory not empty",
        io::ErrorKind::ReadOnlyFilesystem => "read-only file system",
        io::ErrorKind::StorageFull => "no space left on device",
        io::ErrorKind::CrossesDevices => "invalid cross-device link",
        io::ErrorKind::InvalidFilename => "file name too long or invalid",
        io::ErrorKind::Interrupted => "interrupted",
        _ => return error.to_string(),
    };
    reason.to_owned()
}
