// SMC payloads are length-validated before decoding (see `value_with_int_order`
// and its unit tests), so narrowing casts of raw bytes are intentional here.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use core::{mem::size_of, str};
use std::{collections::HashMap, ffi::CString, str::FromStr};

use io_kit_sys::{
    IOConnectCallStructMethod, IOIteratorNext, IOMasterPort, IOObjectRelease, IOServiceClose,
    IOServiceGetMatchingServices, IOServiceMatching, IOServiceOpen,
    ret::{kIOReturnError, kIOReturnNotFound},
    types::{io_connect_t, io_service_t},
};
use mach2::{kern_return, kern_return::kern_return_t, port::mach_port_t, traps::mach_task_self};
use serde::{Deserialize, Serialize};

// Kernel values
const KERNEL_INDEX_SMC: i32 = 2;

// SMC CMD values
const CMD_READ_BYTES: u8 = 5;
const CMD_WRITE_BYTES: u8 = 6;
const CMD_READ_KEYINFO: u8 = 9;

const SMC_KEY_NOT_FOUND: u8 = 0x84;

const SMC_SENSORS: [&str; 11] = [
    "PPBR", "PDTR", "PSTR", "PHPC", "PDBR", "B0FC", "SBAR", "CHCC", "B0TE", "B0TF", "TB0T",
];

pub trait SMCReadSensor {
    fn read_sensor(&mut self) -> SMCPowerData;
}

impl SMCReadSensor for SMCConnection {
    fn read_sensor(&mut self) -> SMCPowerData {
        SMC_SENSORS
            .into_iter()
            .fold(SMCPowerData::default(), |mut acc, key| {
                if let Ok(Some(val)) = self.read_key(key).map(|v| v.value()) {
                    let val = Some(val);
                    match key {
                        "PPBR" => acc.battery_rate = val,
                        "PDTR" => acc.delivery_rate = val,
                        // System Total Power Consumed (Delayed 1 Second)
                        "PSTR" => acc.system_total = val,
                        "PHPC" => acc.heatpipe = val,
                        "PDBR" => acc.brightness = val,
                        "B0FC" => acc.full_charge_capacity = val,
                        "SBAR" => acc.current_capacity = val,
                        "CHCC" => acc.charging_status = val,
                        "B0TE" => acc.time_to_empty = val,
                        "B0TF" => acc.time_to_full = val,
                        "TB0T" => acc.temperature = val,
                        _ => (),
                    }
                }
                acc
            })
    }
}

/// SMC readings; `None` when a key is absent or undecodable so callers can
/// fall back to `IORegistry` values instead of treating missing keys as zero.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SMCPowerData {
    pub battery_rate: Option<f32>,
    pub delivery_rate: Option<f32>,
    pub system_total: Option<f32>,
    pub heatpipe: Option<f32>,
    pub brightness: Option<f32>,
    pub full_charge_capacity: Option<f32>,
    pub current_capacity: Option<f32>,
    pub charging_status: Option<f32>,
    pub time_to_empty: Option<f32>,
    pub time_to_full: Option<f32>,
    pub temperature: Option<f32>,
}

impl SMCPowerData {
    #[must_use]
    pub fn is_charging(&self) -> bool {
        self.charging_status.is_some_and(|v| v > f32::EPSILON)
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct DataVers {
    pub major: u8,
    pub minor: u8,
    pub build: u8,
    pub reserved: [u8; 1],
    pub release: u16,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct PLimitData {
    pub version: u16,
    pub length: u16,
    pub cpu_plimit: u32,
    pub gpu_plimit: u32,
    pub mem_plimit: u32,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct KeyInfo {
    pub data_size: u32,
    pub data_type: u32,
    pub data_attributes: u8,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct SMCKeyData {
    pub key: u32,
    pub vers: DataVers,
    pub plimit_data: PLimitData,
    pub key_info: KeyInfo,
    pub result: u8,
    pub status: u8,
    pub data8: u8,
    pub data32: u32,
    pub bytes: [u8; 32],
}

pub enum SMCType {
    CH8,
    FDS,
    FLAG,
    FLT,
    FP2E,
    FP4C,
    FP5B,
    FP88,
    FPE2,
    SI16,
    SI32,
    SI8,
    SP4B,
    SP78,
    UI16,
    UI32,
    UI8,
    IOFT,
    HEX,
}

impl FromStr for SMCType {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "ch8*" => Ok(Self::CH8),
            "{fds" => Ok(Self::FDS),
            "flag" => Ok(Self::FLAG),
            "flt" => Ok(Self::FLT),
            "fp2e" => Ok(Self::FP2E),
            "fp4c" => Ok(Self::FP4C),
            "fp5b" => Ok(Self::FP5B),
            "fp88" => Ok(Self::FP88),
            "fpe2" => Ok(Self::FPE2),
            "si16" => Ok(Self::SI16),
            "si32" => Ok(Self::SI32),
            "si8" => Ok(Self::SI8),
            "sp4b" => Ok(Self::SP4B),
            "sp78" => Ok(Self::SP78),
            "ui16" => Ok(Self::UI16),
            "ui32" => Ok(Self::UI32),
            "ui8" => Ok(Self::UI8),
            "ioft" => Ok(Self::IOFT),
            "_hex" => Ok(Self::HEX),
            _ => Err(()),
        }
    }
}

/// Decode SMC fixed-point types (`fpXY` unsigned / `spXY` signed), where `X`
/// and `Y` are hex integer and fractional bit counts summing to 16 (or 15
/// plus the sign bit for `spXY`). SMC fixed-point payloads are big-endian.
fn fixed_point_to_f32(data_type: &str, bytes: &[u8; 32]) -> Option<f32> {
    let mut chars = data_type.chars();
    let signed = match chars.next()? {
        'f' => false,
        's' => true,
        _ => return None,
    };
    if chars.next()? != 'p' {
        return None;
    }
    let int_bits = chars.next()?.to_digit(16)?;
    let fraction_bits = chars.next()?.to_digit(16)?;
    if chars.next().is_some() {
        return None;
    }
    let expected_bits = if signed { 15 } else { 16 };
    if int_bits + fraction_bits != expected_bits {
        return None;
    }
    let raw = u16::from_be_bytes([bytes[0], bytes[1]]);
    let value = if signed {
        f32::from(raw as i16)
    } else {
        f32::from(raw)
    };
    Some(value / (1u32 << fraction_bits) as f32)
}

/// Integer SMC values are little-endian on Apple Silicon and big-endian on
/// Intel Macs.
fn int_from_bytes<const N: usize>(bytes: &[u8; 32], big_endian: bool) -> u64 {
    let mut buf = [0u8; N];
    buf.copy_from_slice(&bytes[..N]);
    if big_endian {
        buf.iter().fold(0, |acc, b| (acc << 8) | u64::from(*b))
    } else {
        buf.iter()
            .rev()
            .fold(0, |acc, b| (acc << 8) | u64::from(*b))
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct SMCVal {
    pub key: [u8; 4],
    pub data_size: u32,
    pub data_type: [u8; 4],
    pub bytes: [u8; 32],
}

impl SMCVal {
    fn value(&self) -> Option<f32> {
        self.value_with_int_order(cfg!(target_arch = "x86_64"))
    }

    fn value_with_int_order(&self, big_endian_ints: bool) -> Option<f32> {
        if self.data_size == 0 {
            return None;
        }
        let data_type = self.data_type_str()?;
        let val = match SMCType::from_str(data_type) {
            Ok(SMCType::FLT) if self.data_size == 4 => {
                let mut buf = [0u8; 4];
                buf.copy_from_slice(&self.bytes[0..4]);
                Some(f32::from_ne_bytes(buf))
            }
            Ok(SMCType::UI8) if self.data_size == 1 => Some(f32::from(self.bytes[0])),
            Ok(SMCType::SI8) if self.data_size == 1 => Some(f32::from(self.bytes[0] as i8)),
            Ok(SMCType::UI16) if self.data_size == 2 => {
                Some(int_from_bytes::<2>(&self.bytes, big_endian_ints) as f32)
            }
            Ok(SMCType::SI16) if self.data_size == 2 => {
                Some(f32::from(
                    int_from_bytes::<2>(&self.bytes, big_endian_ints) as u16 as i16,
                ))
            }
            Ok(SMCType::UI32) if self.data_size == 4 => {
                Some(int_from_bytes::<4>(&self.bytes, big_endian_ints) as f32)
            }
            Ok(SMCType::SI32) if self.data_size == 4 => {
                Some(int_from_bytes::<4>(&self.bytes, big_endian_ints) as u32 as i32 as f32)
            }
            // 48.16 fixed point, native endianness
            Ok(SMCType::IOFT) if self.data_size == 8 => {
                let mut buf = [0u8; 8];
                buf.copy_from_slice(&self.bytes[0..8]);
                Some(u64::from_ne_bytes(buf) as f32 / 65536.0)
            }
            Ok(
                SMCType::FP2E
                | SMCType::FP4C
                | SMCType::FP5B
                | SMCType::FP88
                | SMCType::FPE2
                | SMCType::SP4B
                | SMCType::SP78,
            )
            | Err(()) => (self.data_size == 2)
                .then(|| fixed_point_to_f32(data_type, &self.bytes))
                .flatten(),
            Ok(
                SMCType::CH8
                | SMCType::FDS
                | SMCType::FLAG
                | SMCType::HEX
                | SMCType::FLT
                | SMCType::UI8
                | SMCType::SI8
                | SMCType::UI16
                | SMCType::SI16
                | SMCType::UI32
                | SMCType::SI32
                | SMCType::IOFT,
            ) => None,
        };
        val.filter(|v| v.is_finite())
    }

    fn data_type_str(&self) -> Option<&str> {
        str::from_utf8(&self.data_type)
            .ok()
            .map(|s| s.trim_matches(|c: char| c == '\0' || c.is_whitespace()))
    }
}

pub struct SMCConnection {
    conn: io_connect_t,
    key_info_cache: HashMap<u32, KeyInfo>,
}

impl SMCConnection {
    /// Opens a connection to the SMC service.
    ///
    /// # Errors
    /// Returns the `kern_return_t` error if the master port, service matching,
    /// or connection open fails, or if `service_name` contains an interior NUL.
    pub fn new(service_name: &str) -> Result<Self, kern_return_t> {
        let mut master_port: mach_port_t = 0;
        let mut iterator = 0;
        let device: io_service_t;
        let mut conn: io_connect_t = 0;

        unsafe {
            // Get master port
            let result = IOMasterPort(0, &raw mut master_port);
            if result != kern_return::KERN_SUCCESS {
                return Err(result);
            }

            // Create matching dictionary
            let service =
                CString::new(service_name).map_err(|_| kern_return::KERN_INVALID_ARGUMENT)?;
            let matching = IOServiceMatching(service.as_ptr());

            // Get matching services
            let result = IOServiceGetMatchingServices(master_port, matching, &raw mut iterator);
            if result != kern_return::KERN_SUCCESS {
                return Err(result);
            }

            // Get first device
            device = IOIteratorNext(iterator);
            if device == 0 {
                IOObjectRelease(iterator);
                return Err(kern_return::KERN_FAILURE);
            }

            // Open connection
            let result = IOServiceOpen(device, mach_task_self(), 0, &raw mut conn);

            // Cleanup
            IOObjectRelease(device);
            IOObjectRelease(iterator);

            if result != kern_return::KERN_SUCCESS {
                return Err(result);
            }
        }

        Ok(Self {
            conn,
            key_info_cache: HashMap::with_capacity(100),
        })
    }

    /// Reads the value of a single SMC key.
    ///
    /// # Errors
    /// Returns the `kern_return_t` error if the key is not found or the SMC
    /// read fails.
    pub fn read_key(&mut self, key: &str) -> Result<SMCVal, kern_return_t> {
        let key_int = key_str_to_u32(key)?;
        let mut val = SMCVal::default();

        // First get key info from cache or SMC
        let key_info = self.get_key_info(key_int)?;

        // Setup input structure
        let input = SMCKeyData {
            key: key_int,
            data8: CMD_READ_BYTES,
            key_info,
            ..Default::default()
        };

        // Call SMC
        let output = self.call(KERNEL_INDEX_SMC, &input)?;

        // Copy data to val
        val.key.copy_from_slice(key.as_bytes());
        val.data_size = key_info.data_size;
        val.data_type
            .copy_from_slice(&u32_to_bytes(key_info.data_type));
        val.bytes = output.bytes;

        Ok(val)
    }

    fn get_key_info(&mut self, key: u32) -> Result<KeyInfo, kern_return_t> {
        // Try cache first
        if let Some(info) = self.key_info_cache.get(&key) {
            return Ok(*info);
        }

        // Not in cache, need to query SMC
        let input = SMCKeyData {
            key,
            data8: CMD_READ_KEYINFO,
            ..Default::default()
        };

        let output = self.call(KERNEL_INDEX_SMC, &input)?;

        // Cache only valid key metadata so missing/unreadable keys cannot poison
        // future lookups.
        let info = output.key_info;
        if info.data_size == 0 || info.data_type == 0 {
            return Err(kIOReturnNotFound);
        }
        self.key_info_cache.insert(key, info);

        Ok(info)
    }

    #[allow(dead_code)]
    /// Writes a value to an SMC key.
    ///
    /// # Errors
    /// Returns the `kern_return_t` error if the key info lookup or the SMC
    /// write fails.
    pub fn write_key(&mut self, val: &SMCVal) -> Result<(), kern_return_t> {
        let key = match std::str::from_utf8(&val.key) {
            Ok(key) => key_str_to_u32(key)?,
            Err(_) => return Err(kern_return::KERN_INVALID_ARGUMENT),
        };

        // Get key info first
        let key_info = self.get_key_info(key)?;

        // Verify data size matches
        if key_info.data_size != val.data_size {
            return Err(kern_return::KERN_INVALID_ARGUMENT);
        }

        let input = SMCKeyData {
            key,
            data8: CMD_WRITE_BYTES,
            bytes: val.bytes,
            key_info,
            ..Default::default()
        };

        self.call(KERNEL_INDEX_SMC, &input)?;
        Ok(())
    }

    fn call(&self, index: i32, input: &SMCKeyData) -> Result<SMCKeyData, kern_return_t> {
        let mut output = SMCKeyData::default();

        unsafe {
            let result = IOConnectCallStructMethod(
                self.conn,
                index as u32,
                std::ptr::from_ref(input).cast(),
                size_of::<SMCKeyData>(),
                (&raw mut output).cast(),
                &mut size_of::<SMCKeyData>(),
            );

            if result != kern_return::KERN_SUCCESS {
                return Err(result);
            }
        }

        smc_output_result(output)
    }
}

const fn smc_output_result(output: SMCKeyData) -> Result<SMCKeyData, kern_return_t> {
    match output.result {
        0 => Ok(output),
        SMC_KEY_NOT_FOUND => Err(kIOReturnNotFound),
        _ => Err(kIOReturnError),
    }
}

impl Drop for SMCConnection {
    fn drop(&mut self) {
        unsafe {
            IOServiceClose(self.conn);
        }
    }
}

fn key_str_to_u32(s: &str) -> Result<u32, kern_return_t> {
    let bytes = s.as_bytes();
    if bytes.len() != 4 {
        return Err(kern_return::KERN_INVALID_ARGUMENT);
    }
    Ok((u32::from(bytes[0]) << 24)
        | (u32::from(bytes[1]) << 16)
        | (u32::from(bytes[2]) << 8)
        | u32::from(bytes[3]))
}

const fn u32_to_bytes(val: u32) -> [u8; 4] {
    [
        (val >> 24) as u8,
        (val >> 16) as u8,
        (val >> 8) as u8,
        val as u8,
    ]
}

#[cfg(test)]
#[allow(clippy::float_cmp, reason = "decoded fixed-point values are exact")]
mod tests {
    use super::*;

    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "test helper; callers pass byte-string literals"
    )]
    fn val(data_type: &[u8; 4], size: u32, bytes: &[u8]) -> SMCVal {
        let mut v = SMCVal {
            data_type: *data_type,
            data_size: size,
            ..Default::default()
        };
        v.bytes[..bytes.len()].copy_from_slice(bytes);
        v
    }

    #[test]
    fn decodes_fixed_point_big_endian() {
        assert_eq!(val(b"sp78", 2, &[0x1a, 0x80]).value(), Some(26.5));
        assert_eq!(val(b"fpe2", 2, &[0x00, 0x10]).value(), Some(4.0));
        assert_eq!(val(b"sp96", 2, &[0xff, 0x80]).value(), Some(-2.0));
        assert_eq!(val(b"sp78", 1, &[0x1a]).value(), None);
        assert_eq!(val(b"sp78", 4, &[0x1a, 0x80, 0, 0]).value(), None);
        assert_eq!(val(b"fp00", 2, &[0x10, 0x00]).value(), None);
        assert_eq!(val(b"spff", 2, &[0x10, 0x00]).value(), None);
        assert_eq!(val(b"fp11", 2, &[0x10, 0x00]).value(), None);
    }

    #[test]
    fn decodes_float_ioft_and_rejects_missing_or_invalid_types() {
        assert_eq!(val(b"flt ", 4, &1.5f32.to_ne_bytes()).value(), Some(1.5));
        assert_eq!(val(b"flt ", 2, &[0, 0]).value(), None);
        assert_eq!(val(b"flt ", 4, &f32::NAN.to_ne_bytes()).value(), None);
        assert_eq!(val(b"flt ", 4, &f32::INFINITY.to_ne_bytes()).value(), None);
        assert_eq!(
            val(b"flt ", 4, &f32::NEG_INFINITY.to_ne_bytes()).value(),
            None
        );
        assert_eq!(
            val(b"ioft", 8, &(3u64 << 16 | 0x8000).to_ne_bytes()).value(),
            Some(3.5)
        );
        assert_eq!(val(b"ioft", 4, &[0, 0, 0, 0]).value(), None);
        assert_eq!(val(b"flag", 1, &[1]).value(), None);
        assert_eq!(val(b"\0\0\0\0", 0, &[]).value(), None);
        assert_eq!(val(b"\xff\xff\xff\xff", 4, &[1, 2, 3, 4]).value(), None);
    }

    #[test]
    fn decodes_eight_bit_integers() {
        assert_eq!(val(b"ui8 ", 1, &[200]).value(), Some(200.0));
        assert_eq!(val(b"si8 ", 1, &[0xf6]).value(), Some(-10.0));
        assert_eq!(val(b"ui8 ", 2, &[200, 0]).value(), None);
        assert_eq!(val(b"si8 ", 2, &[0xf6, 0]).value(), None);
    }

    #[test]
    fn decodes_integers_in_both_endiannesses() {
        // Apple Silicon little-endian
        assert_eq!(
            val(b"ui16", 2, &[0x89, 0x11]).value_with_int_order(false),
            Some(4489.0)
        );
        assert_eq!(
            val(b"si16", 2, &[0xc5, 0xff]).value_with_int_order(false),
            Some(-59.0)
        );
        assert_eq!(
            val(b"ui32", 4, &70_000u32.to_le_bytes()).value_with_int_order(false),
            Some(70_000.0)
        );
        assert_eq!(
            val(b"si32", 4, &(-1234i32).to_le_bytes()).value_with_int_order(false),
            Some(-1234.0)
        );

        // Intel big-endian
        assert_eq!(
            val(b"ui16", 2, &[0x11, 0x89]).value_with_int_order(true),
            Some(4489.0)
        );
        assert_eq!(
            val(b"si16", 2, &[0xff, 0xc5]).value_with_int_order(true),
            Some(-59.0)
        );
        assert_eq!(
            val(b"ui32", 4, &70_000u32.to_be_bytes()).value_with_int_order(true),
            Some(70_000.0)
        );
        assert_eq!(
            val(b"si32", 4, &(-1234i32).to_be_bytes()).value_with_int_order(true),
            Some(-1234.0)
        );
        assert_eq!(
            val(b"ui16", 4, &[0x89, 0x11, 0, 0]).value_with_int_order(false),
            None
        );
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn decodes_integers_little_endian_on_apple_silicon() {
        assert_eq!(val(b"ui16", 2, &[0x89, 0x11]).value(), Some(4489.0));
        assert_eq!(val(b"si16", 2, &[0xc5, 0xff]).value(), Some(-59.0));
        assert_eq!(
            val(b"ui32", 4, &70_000u32.to_le_bytes()).value(),
            Some(70_000.0)
        );
        assert_eq!(
            val(b"si32", 4, &(-1234i32).to_le_bytes()).value(),
            Some(-1234.0)
        );
    }

    #[test]
    fn rejects_nonzero_smc_firmware_result_and_bad_key_lengths() {
        let ok = SMCKeyData {
            result: 0,
            ..Default::default()
        };
        assert!(smc_output_result(ok).is_ok());

        let missing = SMCKeyData {
            result: SMC_KEY_NOT_FOUND,
            ..Default::default()
        };
        assert_eq!(smc_output_result(missing).unwrap_err(), kIOReturnNotFound);

        let unreadable = SMCKeyData {
            result: 0x85,
            ..Default::default()
        };
        assert_eq!(smc_output_result(unreadable).unwrap_err(), kIOReturnError);

        assert_eq!(
            key_str_to_u32("ABC").unwrap_err(),
            kern_return::KERN_INVALID_ARGUMENT
        );
        assert_eq!(
            key_str_to_u32("ABCDE").unwrap_err(),
            kern_return::KERN_INVALID_ARGUMENT
        );
    }
}
