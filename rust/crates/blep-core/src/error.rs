use std::fmt;

/// Machine-readable error kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ErrorCode {
    Unknown = 0,
    NotFound = 1,
    NotConnected = 2,
    NotSupported = 3,
    Timeout = 4,
    InvalidArgument = 5,
    PermissionDenied = 6,
    AdapterUnavailable = 7,
    OperationFailed = 8,
    NotInitialized = 9,
}

#[derive(Debug, Clone)]
pub struct BleError {
    pub code: ErrorCode,
    pub message: String,
}

impl BleError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn not_connected(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotConnected, message)
    }

    pub fn not_supported(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotSupported, message)
    }

    pub fn invalid_argument(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidArgument, message)
    }
}

impl fmt::Display for BleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for BleError {}

impl From<btleplug::Error> for BleError {
    fn from(value: btleplug::Error) -> Self {
        use btleplug::Error as E;
        let code = match value {
            E::PermissionDenied => ErrorCode::PermissionDenied,
            E::DeviceNotFound | E::NoSuchCharacteristic => ErrorCode::NotFound,
            E::NotConnected => ErrorCode::NotConnected,
            E::NoAdapterAvailable => ErrorCode::AdapterUnavailable,
            E::NotSupported(_) => ErrorCode::NotSupported,
            E::TimedOut(_) => ErrorCode::Timeout,
            E::Uuid(_) | E::InvalidBDAddr(_) => ErrorCode::InvalidArgument,
            _ => ErrorCode::OperationFailed,
        };
        Self::new(code, value.to_string())
    }
}

impl From<uuid::Error> for BleError {
    fn from(value: uuid::Error) -> Self {
        Self::new(ErrorCode::InvalidArgument, value.to_string())
    }
}

pub type Result<T> = std::result::Result<T, BleError>;
