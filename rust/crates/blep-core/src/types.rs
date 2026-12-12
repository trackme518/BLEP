use crate::{BleError, Result};
use uuid::Uuid;

/// Bluetooth base UUID used for 16-bit and 32-bit short UUIDs.
const BASE_UUID: u128 = 0x0000_0000_0000_1000_8000_0080_5F9B_34FB;

/// Parses `"180f"`, `"0x180F"`, `"0000180f-0000-1000-8000-00805f9b34fb"` or any
/// other standard UUID representation.
pub fn parse_uuid(input: &str) -> Result<Uuid> {
    let trimmed = input.trim();
    let without_prefix = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);

    let parsed = match without_prefix.len() {
        4 => u16::from_str_radix(without_prefix, 16)
            .ok()
            .map(|short| Uuid::from_u128(BASE_UUID | ((short as u128) << 96))),
        8 => u32::from_str_radix(without_prefix, 16)
            .ok()
            .map(|short| Uuid::from_u128(BASE_UUID | ((short as u128) << 96))),
        _ => Uuid::parse_str(without_prefix).ok(),
    };

    parsed.ok_or_else(|| BleError::invalid_argument(format!("invalid UUID: {input}")))
}

/// Canonical lowercase hyphenated representation, used across the FFI boundary.
pub fn uuid_to_string(uuid: Uuid) -> String {
    uuid.hyphenated().to_string()
}

#[derive(Debug, Clone)]
pub struct DescriptorInfo {
    pub uuid: String,
}

#[derive(Debug, Clone)]
pub struct CharacteristicInfo {
    pub uuid: String,
    pub service_uuid: String,
    /// Raw GATT property bitmask (same layout as Bluetooth SIG):
    /// broadcast 0x01, read 0x02, write-without-response 0x04, write 0x08,
    /// notify 0x10, indicate 0x20, authenticated-signed-writes 0x40,
    /// extended-properties 0x80.
    pub properties: u8,
    pub descriptors: Vec<DescriptorInfo>,
}

impl CharacteristicInfo {
    pub fn can_read(&self) -> bool {
        self.properties & 0x02 != 0
    }

    pub fn can_write(&self) -> bool {
        self.properties & 0x08 != 0
    }

    pub fn can_write_without_response(&self) -> bool {
        self.properties & 0x04 != 0
    }

    pub fn can_notify(&self) -> bool {
        self.properties & 0x10 != 0
    }

    pub fn can_indicate(&self) -> bool {
        self.properties & 0x20 != 0
    }
}

#[derive(Debug, Clone)]
pub struct ServiceInfo {
    pub uuid: String,
    pub primary: bool,
    pub characteristics: Vec<CharacteristicInfo>,
}
