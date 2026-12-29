use std::{
    collections::VecDeque,
    ffi::CString,
    ops::{Deref, Div},
    ptr::null_mut,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use core_foundation::{
    base::{TCFType, kCFAllocatorDefault, mach_port_t},
    dictionary::{CFDictionary, CFMutableDictionaryRef},
};
use derive_more::Add;
use io_kit_sys::{
    IOMasterPort, IOObjectRelease, IORegistryEntryCreateCFProperties, IOServiceGetMatchingService,
    IOServiceMatching, ret::kIOReturnSuccess,
};
use serde::{Deserialize, Serialize};

use crate::{
    de::{IORegistry, repr},
    ffi::{InterfaceType, smc::SMCPowerData},
    util::{DictParseError, dict_into},
};

pub mod remote;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct NormalizedResource {
    pub is_local: bool,
    pub is_charging: bool,
    pub time_remain: Duration,
    pub last_update: i64,
    pub adapter_name: Option<String>,
    pub cycle_count: i32,
    pub current_capacity: Option<i32>,
    pub max_capacity: i32,
    #[serde(default)]
    pub design_capacity: i32,
    #[serde(default)]
    pub external_connected: bool,
    #[serde(flatten)]
    pub data: NormalizedData,
}

#[derive(Debug, Clone, Copy, Default, Add, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct NormalizedData {
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub system_in: f32,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub system_load: f32,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub battery_power: f32,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub adapter_power: f32,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub efficiency_loss: f32,
    /// 0 if not available
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub brightness_power: f32,
    /// 0 if not available
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub heatpipe_power: f32,
    pub battery_level: i32,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub absolute_battery_level: f32,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub temperature: f32,

    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub adapter_watts: f32,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub adapter_voltage: f32,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub adapter_amperage: f32,
}

impl NormalizedData {
    #[must_use]
    pub fn max_with(self, other: &Self) -> Self {
        Self {
            system_in: self.system_in.max(other.system_in),
            system_load: self.system_load.max(other.system_load),
            battery_power: self.battery_power.max(other.battery_power),
            adapter_power: self.adapter_power.max(other.adapter_power),
            efficiency_loss: self.efficiency_loss.max(other.efficiency_loss),
            battery_level: self.battery_level.max(other.battery_level),
            absolute_battery_level: self
                .absolute_battery_level
                .max(other.absolute_battery_level),
            temperature: self.temperature.max(other.temperature),
            brightness_power: self.brightness_power.max(other.brightness_power),
            heatpipe_power: self.heatpipe_power.max(other.heatpipe_power),
            adapter_watts: self.adapter_watts.max(other.adapter_watts),
            adapter_voltage: self.adapter_voltage.max(other.adapter_voltage),
            adapter_amperage: self.adapter_amperage.max(other.adapter_amperage),
        }
    }
}

impl Div<f32> for NormalizedData {
    type Output = Self;

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "rounded battery percentage always fits i32"
    )]
    fn div(self, rhs: f32) -> Self::Output {
        if rhs == 0.0 || !rhs.is_finite() {
            return Self::default();
        }
        Self {
            system_in: self.system_in / rhs,
            system_load: self.system_load / rhs,
            battery_power: self.battery_power / rhs,
            adapter_power: self.adapter_power / rhs,
            efficiency_loss: self.efficiency_loss / rhs,
            brightness_power: self.brightness_power / rhs,
            heatpipe_power: self.heatpipe_power / rhs,
            battery_level: (self.battery_level as f32 / rhs).round() as i32,
            absolute_battery_level: self.absolute_battery_level / rhs,
            temperature: self.temperature / rhs,
            adapter_watts: self.adapter_watts / rhs,
            adapter_voltage: self.adapter_voltage / rhs,
            adapter_amperage: self.adapter_amperage / rhs,
        }
    }
}

impl Deref for NormalizedResource {
    type Target = NormalizedData;

    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

struct ResolvedCapacities {
    current: Option<i32>,
    max: i32,
    design: i32,
    percentage: f32,
}

#[allow(
    clippy::cast_precision_loss,
    reason = "capacity values are small battery charges (mAh); f32 is exact here"
)]
fn resolved_capacities(io: &IORegistry) -> ResolvedCapacities {
    let battery = io.battery_data.as_ref();
    let current = battery
        .and_then(|data| {
            data.remaining_capacity
                .filter(|&capacity| capacity >= 0)
                .or_else(|| {
                    data.apple_raw_current_capacity
                        .filter(|&capacity| capacity >= 0)
                })
        })
        .or_else(|| {
            io.apple_raw_current_capacity
                .filter(|&capacity| capacity >= 0)
        });
    let max = battery
        .and_then(|data| {
            data.full_charge_capacity
                .filter(|&capacity| capacity > 0)
                .or_else(|| data.apple_raw_max_capacity.filter(|&capacity| capacity > 0))
        })
        .or_else(|| Some(io.apple_raw_max_capacity).filter(|&capacity| capacity > 0))
        .unwrap_or(0);
    let design = battery
        .and_then(|data| data.design_capacity)
        .filter(|&capacity| capacity > 0)
        .or_else(|| Some(io.design_capacity).filter(|&capacity| capacity > 0))
        .unwrap_or(0);
    let percentage = match current {
        Some(current) if max > 0 && max >= current => current as f32 / max as f32 * 100.,
        _ => io.current_capacity as f32,
    }
    .clamp(0., 100.);

    ResolvedCapacities {
        current,
        max,
        design,
        percentage,
    }
}

/// Apple `SmartBattery` / `SMBus` unknown-time sentinel (0xFFFF minutes).
const UNKNOWN_TIME_REMAINING_MINUTES: i32 = u16::MAX as i32;

#[allow(
    clippy::cast_sign_loss,
    reason = "guarded by the minutes > 0 check above the cast"
)]
const fn duration_from_minutes_i32(minutes: i32) -> Option<Duration> {
    if minutes <= 0 || minutes >= UNKNOWN_TIME_REMAINING_MINUTES {
        return None;
    }
    Some(Duration::from_secs(minutes as u64 * 60))
}

#[allow(
    clippy::cast_precision_loss,
    reason = "sentinel constant comparing in f32 is the existing behavior"
)]
fn duration_from_minutes_f32(minutes: f32) -> Option<Duration> {
    if !minutes.is_finite() || minutes <= 0.0 || minutes >= UNKNOWN_TIME_REMAINING_MINUTES as f32 {
        return None;
    }
    Duration::try_from_secs_f32(minutes * 60.0)
        .ok()
        .filter(|duration| !duration.is_zero())
}

fn non_empty_trimmed(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn is_external_connected(io: &IORegistry, smc: Option<&SMCPowerData>) -> bool {
    if io.is_charging {
        return true;
    }
    io.external_connected.unwrap_or_else(|| {
        io.adapter_details.watts.is_some_and(|watts| watts > 0)
            || io.ptd().is_some_and(|data| data.system_power_in > 0)
            || smc.is_some_and(|data| {
                data.is_charging() || data.delivery_rate.is_some_and(|rate| rate > 0.1)
            })
    })
}

fn resolved_adapter_name(io: &IORegistry, external_connected: bool) -> Option<String> {
    non_empty_trimmed(io.adapter_details.name.as_deref())
        .or_else(|| non_empty_trimmed(io.adapter_details.description.as_deref()))
        .or_else(|| {
            io.adapter_details
                .watts
                .filter(|&watts| watts > 0)
                .map(|watts| format!("{watts}W Adapter"))
        })
        .or_else(|| external_connected.then(|| "Power Adapter".to_owned()))
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            i64::try_from(duration.as_secs()).unwrap_or(i64::MAX)
        })
}

fn update_time_or_now(update_time: i64) -> i64 {
    if update_time > 0 {
        update_time
    } else {
        now_secs()
    }
}

fn smc_battery_power(smc: &SMCPowerData) -> Option<f32> {
    let net = smc
        .delivery_rate
        .zip(smc.system_total)
        .map(|(delivery, total)| delivery - total);
    smc.battery_rate.into_iter().chain(net).reduce(f32::max)
}

fn smc_time_remain(smc: &SMCPowerData, is_charging: bool) -> Option<Duration> {
    if is_charging {
        smc.time_to_full
    } else {
        smc.time_to_empty
    }
    .and_then(duration_from_minutes_f32)
}

#[allow(
    clippy::cast_precision_loss,
    reason = "i64 milliwatt-scale telemetry values are far below f32 exact-integer range"
)]
#[allow(
    clippy::option_if_let_else,
    reason = "the SMC match has two large arms; map_or_else would obscure them"
)]
fn normalized_from_sources(io: &IORegistry, smc: Option<&SMCPowerData>) -> NormalizedResource {
    let capacities = resolved_capacities(io);
    let external_connected = is_external_connected(io, smc);
    let efficiency_loss = io
        .ptd()
        .map_or(0.0, |d| d.adapter_efficiency_loss as f32 / 1000.);
    let (io_system_in, io_system_load, io_battery_power, io_adapter_power) =
        if let Some(d) = io.ptd() {
            (
                d.system_power_in as f32 / 1000.,
                d.system_load as f32 / 1000.,
                d.battery_power as f32 / 1000.,
                (d.system_power_in + d.adapter_efficiency_loss) as f32 / 1000.,
            )
        } else {
            Default::default()
        };
    let io_temperature = io.temperature as f32 / 100.;

    let (
        is_local,
        time_remain,
        system_in,
        system_load,
        battery_power,
        adapter_power,
        brightness_power,
        heatpipe_power,
        temperature,
    ) = match smc {
        Some(smc) => {
            let time_remain = smc_time_remain(smc, io.is_charging)
                .or_else(|| duration_from_minutes_i32(io.time_remaining))
                .unwrap_or(Duration::ZERO);
            let system_in = smc.delivery_rate.unwrap_or(io_system_in);
            let system_load = smc.system_total.unwrap_or(io_system_load);
            let battery_power = smc_battery_power(smc).unwrap_or(io_battery_power);
            let adapter_power = smc
                .delivery_rate
                .map_or(io_adapter_power, |delivery| delivery + efficiency_loss);
            (
                true,
                time_remain,
                system_in,
                system_load,
                battery_power,
                adapter_power,
                smc.brightness.unwrap_or(0.),
                smc.heatpipe.unwrap_or(0.),
                smc.temperature.unwrap_or(io_temperature),
            )
        }
        None => (
            false,
            duration_from_minutes_i32(io.time_remaining).unwrap_or(Duration::ZERO),
            io_system_in,
            io_system_load,
            io_battery_power,
            io_adapter_power,
            0.,
            0.,
            io_temperature,
        ),
    };

    NormalizedResource {
        is_local,
        is_charging: io.is_charging,
        external_connected,
        time_remain,
        last_update: update_time_or_now(io.update_time),
        adapter_name: resolved_adapter_name(io, external_connected),
        cycle_count: io.cycle_count,
        max_capacity: capacities.max,
        design_capacity: capacities.design,
        current_capacity: capacities.current,
        data: NormalizedData {
            system_in,
            system_load,
            battery_power,
            adapter_power,
            efficiency_loss,
            brightness_power,
            heatpipe_power,
            battery_level: io.current_capacity,
            absolute_battery_level: capacities.percentage,
            temperature,
            adapter_watts: io.adapter_details.watts.unwrap_or_default() as f32,
            adapter_voltage: io.adapter_details.adapter_voltage.unwrap_or_default() as f32 / 1000.,
            adapter_amperage: io.adapter_details.current.unwrap_or_default() as f32 / 1000.,
        },
    }
}

impl From<&IORegistry> for NormalizedResource {
    fn from(io: &IORegistry) -> Self {
        normalized_from_sources(io, None)
    }
}

impl From<(&IORegistry, &SMCPowerData)> for NormalizedResource {
    fn from((io, smc): (&IORegistry, &SMCPowerData)) -> Self {
        normalized_from_sources(io, Some(smc))
    }
}

const fn smc_has_battery_keys(smc: &SMCPowerData) -> bool {
    smc.battery_rate.is_some()
        || smc.full_charge_capacity.is_some()
        || smc.current_capacity.is_some()
        || smc.charging_status.is_some()
        || smc.time_to_empty.is_some()
        || smc.time_to_full.is_some()
}

impl From<&SMCPowerData> for NormalizedResource {
    fn from(smc: &SMCPowerData) -> Self {
        let is_charging = smc.is_charging();
        let has_battery = smc_has_battery_keys(smc);
        let external_connected =
            !has_battery || is_charging || smc.delivery_rate.is_some_and(|rate| rate > 0.1);
        let system_in = smc.delivery_rate.unwrap_or(0.);
        let battery_power = if has_battery {
            smc_battery_power(smc).unwrap_or(0.)
        } else {
            0.
        };
        Self {
            is_local: true,
            is_charging,
            external_connected,
            adapter_name: external_connected.then(|| "Power Adapter".to_owned()),
            time_remain: smc_time_remain(smc, is_charging).unwrap_or(Duration::ZERO),
            last_update: now_secs(),
            data: NormalizedData {
                system_in,
                system_load: smc.system_total.unwrap_or(0.),
                battery_power,
                adapter_power: system_in,
                brightness_power: smc.brightness.unwrap_or(0.),
                heatpipe_power: smc.heatpipe.unwrap_or(0.),
                temperature: smc.temperature.unwrap_or(0.),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

impl NormalizedResource {
    /// Build a local sample from whichever telemetry sources are present, so
    /// desktop Macs without `AppleSmartBattery` still receive SMC readings.
    #[must_use]
    pub fn local(io: Option<&IORegistry>, smc: Option<&SMCPowerData>) -> Self {
        io.map_or_else(
            || {
                smc.map_or_else(
                    || Self {
                        is_local: true,
                        last_update: now_secs(),
                        ..Default::default()
                    },
                    Self::from,
                )
            },
            |io| {
                let mut resource = normalized_from_sources(io, smc);
                resource.is_local = true;
                resource
            },
        )
    }
}

/// Errors returned while reading local `AppleSmartBattery` `IORegistry` state.
#[derive(Debug, thiserror::Error)]
pub enum MacBatteryError {
    #[error("could not get master port")]
    MasterPort,
    #[error("AppleSmartBattery service not found")]
    ServiceNotFound,
    #[error("could not get AppleSmartBattery properties (status={0})")]
    Properties(i32),
    #[error("failed to parse AppleSmartBattery properties: {0}")]
    Parse(#[from] DictParseError),
}

fn get_mac_ioreg_dict_typed() -> Result<CFDictionary, MacBatteryError> {
    let mut master_port: mach_port_t = 0;
    if unsafe { IOMasterPort(0, &raw mut master_port) } != 0 {
        return Err(MacBatteryError::MasterPort);
    }
    let name = CString::new("AppleSmartBattery").unwrap();
    let matching_dict = unsafe { IOServiceMatching(name.as_ptr()) };

    let service = unsafe { IOServiceGetMatchingService(master_port, matching_dict) };
    if service == 0 {
        return Err(MacBatteryError::ServiceNotFound);
    }

    let mut properties: CFMutableDictionaryRef = null_mut();
    let status = unsafe {
        IORegistryEntryCreateCFProperties(service, &raw mut properties, kCFAllocatorDefault, 0)
    };
    unsafe { IOObjectRelease(service) };
    if status != kIOReturnSuccess || properties.is_null() {
        return Err(MacBatteryError::Properties(status));
    }

    unsafe { Ok(CFDictionary::wrap_under_create_rule(properties)) }
}

/// Reads the Mac `IORegistry` properties dictionary.
///
/// # Errors
/// Returns an error if reading the `IORegistry` dictionary fails.
pub fn get_mac_ioreg_dict() -> anyhow::Result<CFDictionary> {
    Ok(get_mac_ioreg_dict_typed()?)
}

/// Reads and parses the Mac `IORegistry` battery properties.
///
/// # Errors
/// Returns [`MacBatteryError`] if reading or parsing the `IORegistry` fails.
pub fn read_mac_ioreg() -> Result<IORegistry, MacBatteryError> {
    let dic = get_mac_ioreg_dict_typed()?;
    Ok(dict_into::<repr::IORegistry>(dic)?.into())
}

/// Reads and parses the Mac `IORegistry` battery properties.
///
/// # Errors
/// Returns an error if reading or parsing the `IORegistry` fails.
pub fn get_mac_ioreg() -> anyhow::Result<IORegistry> {
    let dic = get_mac_ioreg_dict()?;
    parse_mac_ioreg(dic)
}

fn parse_mac_ioreg(dic: CFDictionary) -> anyhow::Result<IORegistry> {
    Ok(dict_into::<repr::IORegistry>(dic)?.into())
}

#[derive(Debug)]
pub struct MergedPowerData {
    pub from: PowerDataFrom,
    pub smc: Option<SMCPowerData>,
    pub ioreg: IORegistry,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PowerDataFrom {
    #[default]
    Local,
    Remote((String, String, InterfaceType)),
}

impl Deref for MergedPowerData {
    type Target = IORegistry;

    fn deref(&self) -> &Self::Target {
        &self.ioreg
    }
}

#[derive(Debug, Default)]
pub struct PowerStatistic {
    pub max_battery_power: f32,
    pub max_input_power: f32,
    pub max_system_power: f32,

    pub battery_history: VecDeque<u64>,
    pub input_history: VecDeque<u64>,
    pub system_history: VecDeque<u64>,
}

impl PowerStatistic {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "history buckets are whole-lane magnitudes; float-to-int casts saturate"
    )]
    pub fn update(&mut self, battery_power: f32, input_power: f32, system_power: f32) {
        if battery_power > self.max_battery_power {
            self.max_battery_power = battery_power;
        }

        if input_power > self.max_input_power {
            self.max_input_power = input_power;
        }

        if system_power > self.max_system_power {
            self.max_system_power = system_power;
        }

        self.battery_history.push_back(battery_power.abs() as u64);
        if self.battery_history.len() > 50 {
            self.battery_history.pop_front();
        }

        self.input_history.push_back(input_power.abs() as u64);
        if self.input_history.len() > 50 {
            self.input_history.pop_front();
        }

        self.system_history.push_back(system_power.abs() as u64);
        if self.system_history.len() > 200 {
            self.system_history.pop_front();
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::float_cmp,
    reason = "assertions compare computed values against exact expected fixtures"
)]
mod tests {
    use super::*;
    use crate::de::BatteryData;

    #[test]
    fn malformed_registry_returns_a_formattable_error() {
        let dictionary = crate::cfdic! { "Voltage" = "invalid" }.to_untyped();
        let error = parse_mac_ioreg(dictionary).unwrap_err();
        assert!(error.downcast_ref::<DictParseError>().is_some());
        assert!(format!("{error:?}").contains("Failed to parse plist"));
    }

    fn assert_capacity_normalizations(
        entries: &str,
        nested: Option<(Option<i32>, Option<i32>, Option<i32>)>,
        expected: (Option<i32>, i32, i32, f32),
    ) {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <plist version="1.0"><dict>
                <key>CurrentCapacity</key><integer>73</integer>
                {entries}
            </dict></plist>"#
        );
        let source: repr::IORegistry = plist::from_bytes(xml.as_bytes()).unwrap();
        assert_eq!(
            source.battery_data.as_ref().map(|data| (
                data.full_charge_capacity,
                data.design_capacity,
                data.remaining_capacity,
            )),
            nested
        );
        let io = IORegistry::from(source);
        assert_eq!(
            io.battery_data.as_ref().map(|data| (
                data.full_charge_capacity,
                data.design_capacity,
                data.remaining_capacity,
            )),
            nested
        );
        let smc = SMCPowerData::default();
        for normalized in [
            NormalizedResource::from(&io),
            NormalizedResource::from((&io, &smc)),
        ] {
            assert_eq!(normalized.current_capacity, expected.0);
            assert_eq!(normalized.max_capacity, expected.1);
            assert_eq!(normalized.design_capacity, expected.2);
            assert_eq!(normalized.battery_level, 73);
            assert!((normalized.absolute_battery_level - expected.3).abs() < 0.0001);
        }
    }

    const LEGACY_CAPACITIES: &str = "
        <key>AppleRawCurrentCapacity</key><integer>4000</integer>
        <key>AppleRawMaxCapacity</key><integer>5000</integer>
        <key>DesignCapacity</key><integer>6000</integer>";

    #[test]
    fn macos27_nested_capacities_without_raw_root() {
        assert_capacity_normalizations(
            "<key>BatteryData</key><dict>
                <key>FullChargeCapacity</key><integer>8322</integer>
                <key>DesignCapacity</key><integer>8694</integer>
                <key>RemainingCapacity</key><integer>7623</integer>
                <key>NominalChargeCapacity</key><integer>8200</integer>
            </dict>",
            Some((Some(8322), Some(8694), Some(7623))),
            (Some(7623), 8322, 8694, 7623. / 8322. * 100.),
        );
    }

    #[test]
    fn legacy_capacities_without_battery_data() {
        assert_capacity_normalizations(LEGACY_CAPACITIES, None, (Some(4000), 5000, 6000, 80.));
    }

    #[test]
    fn partial_nested_capacities_resolve_independently() {
        for (entries, nested, expected) in [
            (
                "<key>FullChargeCapacity</key><integer>8322</integer>",
                (Some(8322), None, None),
                (Some(4000), 8322, 6000, 4000. / 8322. * 100.),
            ),
            (
                "<key>DesignCapacity</key><integer>8694</integer>",
                (None, Some(8694), None),
                (Some(4000), 5000, 8694, 80.),
            ),
            (
                "<key>RemainingCapacity</key><integer>7623</integer>",
                (None, None, Some(7623)),
                (Some(7623), 5000, 6000, 73.),
            ),
            ("", (None, None, None), (Some(4000), 5000, 6000, 80.)),
        ] {
            assert_capacity_normalizations(
                &format!("{LEGACY_CAPACITIES}<key>BatteryData</key><dict>{entries}</dict>"),
                Some(nested),
                expected,
            );
        }
    }

    #[test]
    fn missing_current_capacity_with_positive_maximum_is_unavailable() {
        assert_capacity_normalizations(
            "<key>AppleRawMaxCapacity</key><integer>5000</integer>
            <key>BatteryData</key><dict>
                <key>FullChargeCapacity</key><integer>8322</integer>
                <key>DesignCapacity</key><integer>8694</integer>
            </dict>",
            Some((Some(8322), Some(8694), None)),
            (None, 8322, 8694, 73.),
        );
    }

    #[test]
    fn explicit_legacy_zero_capacity_is_preserved() {
        assert_capacity_normalizations(
            "<key>AppleRawCurrentCapacity</key><integer>0</integer>
             <key>AppleRawMaxCapacity</key><integer>5000</integer>",
            None,
            (Some(0), 5000, 0, 0.),
        );
    }

    #[test]
    fn missing_or_negative_legacy_current_capacity_is_unavailable() {
        for entries in [
            "",
            "<key>AppleRawCurrentCapacity</key><integer>-1</integer>",
        ] {
            assert_capacity_normalizations(
                &format!("<key>AppleRawMaxCapacity</key><integer>5000</integer>{entries}"),
                None,
                (None, 5000, 0, 73.),
            );
        }
    }

    #[test]
    fn zero_remaining_capacity_overrides_legacy_current() {
        assert_capacity_normalizations(
            &format!(
                "{LEGACY_CAPACITIES}<key>BatteryData</key><dict>
                    <key>FullChargeCapacity</key><integer>0</integer>
                    <key>DesignCapacity</key><integer>0</integer>
                    <key>RemainingCapacity</key><integer>0</integer>
                </dict>"
            ),
            Some((Some(0), Some(0), Some(0))),
            (Some(0), 5000, 6000, 0.),
        );
    }

    #[test]
    fn negative_nested_capacities_fall_back_to_legacy() {
        assert_capacity_normalizations(
            &format!(
                "{LEGACY_CAPACITIES}<key>BatteryData</key><dict>
                    <key>FullChargeCapacity</key><integer>-8322</integer>
                    <key>DesignCapacity</key><integer>-8694</integer>
                    <key>RemainingCapacity</key><integer>-7623</integer>
                </dict>"
            ),
            Some((Some(-8322), Some(-8694), Some(-7623))),
            (Some(4000), 5000, 6000, 80.),
        );
    }

    #[test]
    fn nominal_charge_capacity_is_not_a_maximum() {
        assert_capacity_normalizations(
            "<key>BatteryData</key><dict>
                <key>NominalChargeCapacity</key><integer>8322</integer>
                <key>DesignCapacity</key><integer>8694</integer>
                <key>RemainingCapacity</key><integer>7623</integer>
            </dict>",
            Some((None, Some(8694), Some(7623))),
            (Some(7623), 0, 8694, 73.),
        );
    }

    #[test]
    fn nonpositive_resolved_capacities_become_unavailable() {
        for value in [0, -5000] {
            assert_capacity_normalizations(
                &format!(
                    "<key>AppleRawMaxCapacity</key><integer>{value}</integer>
                    <key>DesignCapacity</key><integer>{value}</integer>
                    <key>BatteryData</key><dict>
                        <key>FullChargeCapacity</key><integer>-8322</integer>
                        <key>DesignCapacity</key><integer>-8694</integer>
                        <key>RemainingCapacity</key><integer>7623</integer>
                    </dict>"
                ),
                Some((Some(-8322), Some(-8694), Some(7623))),
                (Some(7623), 0, 0, 73.),
            );
        }
    }

    #[test]
    fn maximum_below_current_charge_uses_reported_percentage() {
        for nested_max in ["", "<key>FullChargeCapacity</key><integer>5000</integer>"] {
            assert_capacity_normalizations(
                &format!(
                    "{LEGACY_CAPACITIES}<key>BatteryData</key><dict>
                        <key>RemainingCapacity</key><integer>7623</integer>
                        {nested_max}
                    </dict>"
                ),
                Some(((!nested_max.is_empty()).then_some(5000), None, Some(7623))),
                (Some(7623), 5000, 6000, 73.),
            );
        }
    }

    #[test]
    fn resolved_percentage_is_bounded_by_one_hundred() {
        for (current, max, expected) in [
            (Some(7623), 5000, 73.),
            (Some(4000), 5000, 80.),
            (Some(5000), 5000, 100.),
            (Some(0), 0, 73.),
            (Some(5000), -5000, 73.),
            (Some(7623), 8322, 7623. / 8322. * 100.),
        ] {
            let io = IORegistry {
                current_capacity: 73,
                apple_raw_current_capacity: None,
                apple_raw_max_capacity: max,
                battery_data: Some(BatteryData {
                    remaining_capacity: current,
                    ..Default::default()
                }),
                ..Default::default()
            };
            assert_eq!(
                NormalizedResource::from(&io).absolute_battery_level,
                expected
            );
            assert_eq!(
                NormalizedResource::from((&io, &SMCPowerData::default())).absolute_battery_level,
                expected
            );
        }
    }

    #[test]
    fn nested_apple_raw_capacities_act_as_battery_data_fallback() {
        assert_capacity_normalizations(
            "<key>AppleRawCurrentCapacity</key><integer>4000</integer>
            <key>AppleRawMaxCapacity</key><integer>5000</integer>
            <key>BatteryData</key><dict>
                <key>AppleRawCurrentCapacity</key><integer>3233</integer>
                <key>AppleRawMaxCapacity</key><integer>8194</integer>
            </dict>",
            Some((None, None, None)),
            (Some(3233), 8194, 0, 3233. / 8194. * 100.),
        );
    }

    #[test]
    fn missing_raw_capacity_uses_reported_battery_percentage() {
        let io = IORegistry {
            current_capacity: 73,
            ..Default::default()
        };
        assert_eq!(NormalizedResource::from(&io).absolute_battery_level, 73.);
        assert_eq!(
            NormalizedResource::from((&io, &SMCPowerData::default())).absolute_battery_level,
            73.
        );
    }

    #[test]
    fn time_remain_ignores_sentinel_negative_and_non_finite_values() {
        for invalid in [-15, 0, 65_535, 70_000] {
            let io = IORegistry {
                time_remaining: invalid,
                ..Default::default()
            };
            assert_eq!(NormalizedResource::from(&io).time_remain, Duration::ZERO);
            assert_eq!(
                NormalizedResource::from((&io, &SMCPowerData::default())).time_remain,
                Duration::ZERO
            );
        }

        for invalid_smc in [
            -5.0,
            0.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            65_535.0,
        ] {
            let io = IORegistry {
                is_charging: true,
                time_remaining: 65_535,
                ..Default::default()
            };
            let smc = SMCPowerData {
                time_to_full: Some(invalid_smc),
                time_to_empty: Some(invalid_smc),
                ..Default::default()
            };
            assert_eq!(
                NormalizedResource::from((&io, &smc)).time_remain,
                Duration::ZERO
            );
        }

        let valid_io = IORegistry {
            time_remaining: 42,
            ..Default::default()
        };
        assert_eq!(
            NormalizedResource::from(&valid_io).time_remain,
            Duration::from_mins(42)
        );
        let valid_smc = SMCPowerData {
            time_to_empty: Some(19.0),
            time_to_full: Some(65_535.0),
            ..Default::default()
        };
        assert_eq!(
            NormalizedResource::from((&valid_io, &valid_smc)).time_remain,
            Duration::from_mins(19)
        );
    }

    #[test]
    fn charging_flag_follows_ioregistry_while_external_connected_tracks_adapter() {
        let io = IORegistry {
            is_charging: false,
            external_connected: Some(true),
            time_remaining: 65_535,
            ..Default::default()
        };
        let smc = SMCPowerData {
            charging_status: Some(1.0),
            delivery_rate: Some(18.5),
            system_total: Some(18.5),
            time_to_full: Some(65_535.0),
            time_to_empty: Some(65_535.0),
            ..Default::default()
        };
        let normalized = NormalizedResource::from((&io, &smc));
        assert!(!normalized.is_charging);
        assert!(normalized.external_connected);
        assert_eq!(normalized.time_remain, Duration::ZERO);
        assert_eq!(normalized.adapter_name.as_deref(), Some("Power Adapter"));

        let disconnected = IORegistry {
            is_charging: false,
            external_connected: Some(false),
            ..Default::default()
        };
        let on_battery = NormalizedResource::from((&disconnected, &SMCPowerData::default()));
        assert!(!on_battery.is_charging);
        assert!(!on_battery.external_connected);
        assert_eq!(on_battery.adapter_name, None);
    }

    #[test]
    fn adapter_name_falls_back_from_empty_strings_to_watts_or_generic_label() {
        use crate::de::AdapterDetails;

        let named = IORegistry {
            external_connected: Some(true),
            adapter_details: AdapterDetails {
                name: Some("  96W USB-C Power Adapter ".to_owned()),
                description: Some("pd charger".to_owned()),
                watts: Some(96),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            NormalizedResource::from(&named).adapter_name.as_deref(),
            Some("96W USB-C Power Adapter")
        );

        let blank_with_watts = IORegistry {
            external_connected: Some(true),
            adapter_details: AdapterDetails {
                name: Some("   ".to_owned()),
                description: Some(String::new()),
                watts: Some(100),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            NormalizedResource::from(&blank_with_watts)
                .adapter_name
                .as_deref(),
            Some("100W Adapter")
        );

        let generic = IORegistry {
            is_charging: true,
            ..Default::default()
        };
        assert_eq!(
            NormalizedResource::from(&generic).adapter_name.as_deref(),
            Some("Power Adapter")
        );
    }

    #[test]
    fn missing_smc_keys_fall_back_to_ioregistry_values() {
        use crate::de::PowerTelemetryData;

        let io = IORegistry {
            temperature: 3150,
            power_telemetry_data: Some(PowerTelemetryData {
                adapter_efficiency_loss: 250,
                battery_power: 11_500,
                system_load: 8_500,
                system_power_in: 20_000,
                ..Default::default()
            }),
            ..Default::default()
        };
        let smc = SMCPowerData {
            heatpipe: Some(2.2),
            ..Default::default()
        };

        let normalized = NormalizedResource::from((&io, &smc));
        assert_eq!(normalized.system_in, 20.0);
        assert_eq!(normalized.system_load, 8.5);
        assert_eq!(normalized.battery_power, 11.5);
        assert_eq!(normalized.adapter_power, 20.25);
        assert_eq!(normalized.heatpipe_power, 2.2);
        assert_eq!(normalized.brightness_power, 0.0);
        assert_eq!(normalized.temperature, 31.5);
    }

    #[test]
    fn missing_update_time_falls_back_to_current_unix_timestamp() {
        assert!(NormalizedResource::from(&IORegistry::default()).last_update > 0);
        assert!(NormalizedResource::local(None, None).last_update > 0);
    }

    #[test]
    fn smc_only_local_resource_populates_desktop_mac_metrics() {
        let smc = SMCPowerData {
            delivery_rate: Some(28.0),
            system_total: Some(19.5),
            heatpipe: Some(4.2),
            brightness: Some(1.3),
            temperature: Some(36.5),
            ..Default::default()
        };
        let resource = NormalizedResource::local(None, Some(&smc));
        assert!(resource.is_local);
        assert!(!resource.is_charging);
        assert!(resource.external_connected);
        assert_eq!(resource.adapter_name.as_deref(), Some("Power Adapter"));
        assert_eq!(resource.system_in, 28.0);
        assert_eq!(resource.system_load, 19.5);
        assert_eq!(resource.battery_power, 0.0);
        assert_eq!(resource.adapter_power, 28.0);
        assert_eq!(resource.heatpipe_power, 4.2);
        assert_eq!(resource.brightness_power, 1.3);
        assert_eq!(resource.temperature, 36.5);
        assert!(resource.last_update > 0);
    }

    #[test]
    fn smc_only_desktop_mac_without_delivery_rate_stays_on_external_power() {
        let smc = SMCPowerData {
            system_total: Some(19.5),
            temperature: Some(38.0),
            ..Default::default()
        };
        let resource = NormalizedResource::local(None, Some(&smc));
        assert!(resource.external_connected);
        assert_eq!(resource.adapter_name.as_deref(), Some("Power Adapter"));
        assert_eq!(resource.system_in, 0.0);
        assert_eq!(resource.system_load, 19.5);
        assert_eq!(resource.battery_power, 0.0);
    }

    #[test]
    fn smc_only_battery_sample_respects_battery_keys() {
        let smc = SMCPowerData {
            charging_status: Some(0.0),
            system_total: Some(12.0),
            battery_rate: Some(-12.0),
            ..Default::default()
        };
        let resource = NormalizedResource::local(None, Some(&smc));
        assert!(!resource.is_charging);
        assert!(!resource.external_connected);
        assert_eq!(resource.adapter_name, None);
        assert_eq!(resource.battery_power, -12.0);
    }

    #[test]
    fn normalized_data_div_rounds_battery_level_and_guards_zero() {
        let data = NormalizedData {
            system_load: 15.0,
            battery_level: 85,
            ..Default::default()
        };
        let avg = data / 2.0;
        assert_eq!(avg.system_load, 7.5);
        assert_eq!(avg.battery_level, 43);

        let zero_div = data / 0.0;
        assert_eq!(zero_div.system_load, 0.0);
        assert_eq!(zero_div.battery_level, 0);
    }
}
