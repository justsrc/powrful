use core_foundation::{
    base::{kCFAllocatorDefault, TCFType},
    data::CFData,
    dictionary::CFDictionary,
    propertylist::{CFPropertyListCreateXMLData, CFPropertyListSubClass},
};
use serde::de::DeserializeOwned;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DictParseError {
    #[error("Failed to create XML data")]
    XmlData,

    #[error("Failed to parse plist: {0}")]
    Deserialize(#[from] plist::Error),
}

/// Converts a `CFDictionary` to the requested type via plist serialization.
///
/// # Errors
/// Returns [`DictParseError`] if the dictionary cannot be converted to XML
/// data or the resulting plist cannot be deserialized into `T`.
#[allow(
    clippy::needless_pass_by_value,
    reason = "CFDictionary is a raw CF type passed by value by design"
)]
pub fn dict_into<T: DeserializeOwned>(data: CFDictionary) -> Result<T, DictParseError> {
    let data = unsafe {
        CFPropertyListCreateXMLData(kCFAllocatorDefault, data.to_CFPropertyList().as_CFTypeRef())
    };

    if data.is_null() {
        return Err(DictParseError::XmlData);
    }

    let xml_data = unsafe { CFData::wrap_under_create_rule(data) };

    Ok(plist::from_bytes::<T>(xml_data.bytes())?)
}

#[must_use]
pub fn get_mac_name() -> Option<String> {
    let output = std::process::Command::new("scutil")
        .arg("--get")
        .arg("ComputerName")
        .output()
        .ok()?;

    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}
