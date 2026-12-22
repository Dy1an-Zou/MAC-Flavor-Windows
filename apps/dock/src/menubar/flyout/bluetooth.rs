//! Paired AEPs use the same container identifiers as the accessory monitor.
//! Only an explicit "nearby" request starts active Bluetooth discovery.
use super::native::{Fault, RadioStatus, read_radio, wait};
use crate::accessories::wireless;
use muelle_shell::accessories::Kind;
pub(super) use muelle_shell::accessories::WirelessDevice as Device;
use std::{collections::BTreeMap, sync::atomic::AtomicBool};
use windows::{
    Devices::{
        Bluetooth::{BluetoothDevice, BluetoothLEDevice},
        Enumeration::{DeviceInformation, DeviceInformationKind, DevicePairingResultStatus},
        Radios::RadioKind,
    },
    Win32::{
        Foundation::PROPERTYKEY,
        Media::{
            Audio::{
                DEVICE_STATE, DEVICE_STATE_ACTIVE, DEVICE_STATE_UNPLUGGED, IDeviceTopology,
                IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
            },
            KernelStreaming::*,
        },
        System::Com::{
            CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ,
            StructuredStorage::{PropVariantClear, PropVariantToGUID},
        },
    },
    core::{GUID, HSTRING},
};
use windows_collections::IIterable;

const CONTAINER: &str = "System.Devices.Aep.ContainerId";
const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const CATEGORY: &str = "System.Devices.Aep.Category";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Pair(String),
    Audio(String, bool),
}
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(super) struct Bluetooth {
    pub radio: RadioStatus,
    pub devices: Vec<Device>,
    pub error: Option<Fault>,
}
fn props() -> IIterable<HSTRING> {
    [
        CONTAINER,
        CONNECTED,
        CATEGORY,
        "System.Devices.BatteryPlusChargingText",
        "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2",
    ]
    .into_iter()
    .map(HSTRING::from)
    .collect::<Vec<_>>()
    .into()
}
pub(super) fn read(nearby: bool, alive: &AtomicBool, cache: Option<&[Device]>) -> Bluetooth {
    let mut data = Bluetooth {
        radio: read_radio(RadioKind::Bluetooth),
        ..Bluetooth::default()
    };
    if matches!(
        data.radio,
        RadioStatus::Off | RadioStatus::Missing | RadioStatus::Blocked
    ) {
        return data;
    }
    let mut found = BTreeMap::<String, Device>::new();
    let mut add = |device: Device| {
        let key = device.container.clone();
        if let Some(old) = found.get(&key)
            && old.connected == Some(true)
            && device.connected != Some(true)
        {
            return;
        }
        found.insert(key, device);
    };
    if let Some(rows) = cache.filter(|_| !nearby) {
        for d in rows.iter().filter(|d| d.paired) {
            add(d.clone());
        }
    } else {
        // An OR of the two AEP protocols can wait for the full discovery
        // timeout even for paired devices. Ask each provider for its own
        // selector and overlap the operations. Only Nearby looks for unpaired devices.
        let operations = [
            BluetoothDevice::GetDeviceSelectorFromPairingState(!nearby),
            BluetoothLEDevice::GetDeviceSelectorFromPairingState(!nearby),
        ]
        .map(|selector| {
            selector.and_then(|q| {
                DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
                    &q,
                    &props(),
                    DeviceInformationKind::AssociationEndpoint,
                )
            })
        });
        for operation in operations {
            match wait(operation, alive, if nearby { 22 } else { 2 }) {
                Ok(rows) => {
                    for info in rows {
                        if info.Pairing().and_then(|p| p.IsPaired()).ok() == Some(!nearby)
                            && let Some(device) = wireless(&info, !nearby)
                        {
                            add(device);
                        }
                    }
                }
                Err(e) => data.error = Some(e),
            }
        }
    }
    if !nearby && !found.is_empty() {
        let _ = audio_controls(|key, ks| {
            if let Some(d) = found.get_mut(key)
                && let Some(connected) = d.connected
                && supports(ks, !connected)
            {
                d.audio_action = Some(!connected);
                d.kind = Some(Kind::Headset);
            }
            false
        });
    }
    data.devices = found.into_values().collect();
    data.devices
        .sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
    data
}

const DEVICE_CONTAINER: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c),
    pid: 2,
};
fn audio_controls(mut visit: impl FnMut(&str, &IKsControl) -> bool) -> windows::core::Result<()> {
    // SAFETY: use the audio endpoint's physical container, never a name
    // match. All COM resources stay in the current apartment.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let endpoints = enumerator.EnumAudioEndpoints(
            eRender,
            DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0),
        )?;
        for index in 0..endpoints.GetCount()? {
            let Ok(endpoint) = endpoints.Item(index) else {
                continue;
            };
            let Ok(mut value) = endpoint
                .OpenPropertyStore(STGM_READ)
                .and_then(|s| s.GetValue(&DEVICE_CONTAINER))
            else {
                continue;
            };
            let guid = PropVariantToGUID(&value);
            let _ = PropVariantClear(&mut value);
            let Ok(guid) = guid else {
                continue;
            };
            if guid == GUID::zeroed() {
                continue;
            }
            let Ok(topology) = endpoint.Activate::<IDeviceTopology>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(id) = topology
                .GetConnector(0)
                .and_then(|c| c.GetDeviceIdConnectedTo())
            else {
                continue;
            };
            let device: windows::core::Result<IMMDevice> =
                enumerator.GetDevice(windows::core::PCWSTR(id.0));
            CoTaskMemFree(Some(id.0.cast()));
            if let Ok(ks) = device.and_then(|d| d.Activate::<IKsControl>(CLSCTX_ALL, None))
                && visit(&format!("{guid:?}"), &ks)
            {
                break;
            }
        }
    }
    Ok(())
}

fn request(connect: bool, flags: u32) -> KSIDENTIFIER {
    let id = if connect {
        KSPROPERTY_ONESHOT_RECONNECT
    } else {
        KSPROPERTY_ONESHOT_DISCONNECT
    };
    KSIDENTIFIER {
        Anonymous: KSIDENTIFIER_0 {
            Anonymous: KSIDENTIFIER_0_0 {
                Set: KSPROPSETID_BtAudio,
                Id: id.0 as u32,
                Flags: flags,
            },
        },
    }
}
fn supports(ks: &IKsControl, connect: bool) -> bool {
    let mut flags = 0u32;
    let mut bytes = 0;
    // SAFETY: BASICSUPPORT only reads the supported operations. The actual
    // one-shot GET is state changing and is issued exclusively in 'change'.
    unsafe {
        ks.KsProperty(
            &request(connect, KSPROPERTY_TYPE_BASICSUPPORT),
            size_of::<KSIDENTIFIER>() as u32,
            (&raw mut flags).cast(),
            4,
            &mut bytes,
        )
        .is_ok()
            && bytes == 4
            && flags & KSPROPERTY_TYPE_GET != 0
    }
}
pub(super) fn change(action: &Change, alive: &AtomicBool) -> Result<(), Fault> {
    match action {
        Change::Pair(id) => {
            let info = wait(
                DeviceInformation::CreateFromIdAsyncWithKindAndAdditionalProperties(
                    &HSTRING::from(id.as_str()),
                    &props(),
                    DeviceInformationKind::AssociationEndpoint,
                ),
                alive,
                6,
            )?;
            let pairing = info.Pairing().map_err(|_| Fault::Unavailable)?;
            if pairing.IsPaired().unwrap_or(false) {
                return Ok(());
            }
            if !pairing.CanPair().unwrap_or(false) {
                return Err(Fault::Unavailable);
            }
            let result = wait(pairing.PairAsync(), alive, 90)?;
            match result.Status() {
                Ok(
                    DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired,
                ) => Ok(()),
                Ok(DevicePairingResultStatus::AccessDenied) => Err(Fault::Permission),
                _ => Err(Fault::Failed),
            }
        }
        Change::Audio(container, connect) => {
            let mut result = Err(Fault::Unavailable);
            audio_controls(|key, ks| {
                if key != container || !supports(ks, *connect) {
                    return false;
                }
                let mut returned = 0;
                // SAFETY: KSPROPSETID_BtAudio takes no data and only affects
                // the filter of this user-selected audio device.
                result = unsafe {
                    ks.KsProperty(
                        &request(*connect, KSPROPERTY_TYPE_GET),
                        size_of::<KSIDENTIFIER>() as u32,
                        std::ptr::null_mut(),
                        0,
                        &mut returned,
                    )
                }
                .map_err(|_| Fault::Failed);
                true
            })
            .map_err(|_| Fault::Temporary)?;
            // Success only acknowledges a request. The view waits for a
            // subsequent AEP update before displaying a connected state.
            result
        }
    }
}
