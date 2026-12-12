//! BLEP core: a pure-Rust central-role Bluetooth Low Energy library.
//!
//! It scans for peripherals, connects, discovers GATT services, reads and
//! writes characteristics and subscribes to notifications, on macOS, Windows
//! and Linux, via `btleplug`.

pub mod backend;
pub mod error;
pub mod events;
pub mod peripheral;
pub mod types;

pub use backend::{Adapter, Backend};
pub use error::{BleError, ErrorCode, Result};
pub use events::{Event, EventSink};
pub use peripheral::Peripheral;
pub use types::{
    parse_uuid, uuid_to_string, CharacteristicInfo, DescriptorInfo, ServiceInfo,
};
