use core_foundation::{base::TCFType, dictionary::CFDictionary};
use thiserror::Error;

use crate::{
    cfdic,
    de::{IORegistry, repr},
    ffi::wrapper::ServiceConnection,
    util::{DictParseError, dict_into},
};

#[derive(Debug, Error)]
pub enum DeviceDataError {
    #[error("Failed to send message: {0}")]
    Send(i32),
    #[error("Failed to receive message: {0}")]
    Receive(i32),
    #[error("Failed to parse message: {0}")]
    Parse(#[from] DictParseError),
}

/// Requests the `IOPMPowerSource` `IORegistry` snapshot from a remote device.
///
/// # Errors
/// Returns [`DeviceDataError`] if sending the request, receiving the
/// response, or parsing it fails.
pub fn get_device_ioreg(conn: &ServiceConnection) -> Result<IORegistry, DeviceDataError> {
    unsafe {
        conn.send(
            cfdic! {
                "EntryClass" = "IOPMPowerSource"
                "Request" = "IORegistry"
            }
            .as_concrete_TypeRef(),
        )
        .map_err(DeviceDataError::Send)
    }?;

    let response = unsafe {
        CFDictionary::wrap_under_create_rule(conn.receive().map_err(DeviceDataError::Receive)?)
    };

    let data = dict_into::<repr::IORegistryDiagnostic>(response)?;

    Ok(data.diagnostics.ioregistry.into())
}
