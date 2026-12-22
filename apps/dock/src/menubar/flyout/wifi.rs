//! Native Wi-Fi. Only profile names, SSIDs, signal and connection state
//! reach the view. Windows owns authentication and saved profile data.
use super::native::{Fault, RadioStatus, read_radio, wide};
use std::{
    ffi::c_void,
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::Devices::Radios::RadioKind;
use windows::{
    Win32::{Foundation::HANDLE, NetworkManagement::WiFi::*},
    core::{GUID, HSTRING, PCWSTR},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub interface: GUID,
    pub profile: String,
    pub ssid: Vec<u8>,
    pub protected: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Network {
    pub target: Target,
    pub name: String,
    pub connected: bool,
    pub quality: Option<u8>,
    pub connectable: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Scan,
    Connect(Target),
    Disconnect(Target),
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Wifi {
    pub radio: RadioStatus,
    pub networks: Vec<Network>,
    pub error: Option<Fault>,
    pub airplane: Option<bool>,
}
type Outcome<T> = Result<T, Fault>;

fn check(code: u32) -> Outcome<()> {
    match code {
        0 => Ok(()),
        5 => Err(Fault::Permission),
        1062 | 1168 => Err(Fault::Unavailable),
        _ => Err(Fault::Temporary),
    }
}
struct Allocation<T>(*mut T);
impl<T> Drop for Allocation<T> {
    fn drop(&mut self) {
        // SAFETY: all allocations originate from the WLAN API.
        if !self.0.is_null() {
            unsafe {
                WlanFreeMemory(self.0.cast());
            }
        }
    }
}
type Event = (GUID, u32, bool);
struct Client {
    handle: HANDLE,
    // A stable address even when Client moves. WlanCloseHandle waits for
    // callbacks before the sender can be dropped.
    tx: Box<mpsc::Sender<Event>>,
    rx: mpsc::Receiver<Event>,
}
impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: always on the owner thread, never in 'notify'.
        unsafe {
            WlanCloseHandle(self.handle, None);
        }
    }
}
unsafe extern "system" fn notify(data: *mut L2_NOTIFICATION_DATA, context: *mut c_void) {
    // SAFETY: both pointers are valid for this callback. Only copy values,
    // never retain the WLAN payload, touch the UI, or block a callback.
    unsafe {
        let (Some(note), Some(tx)) = (
            data.as_ref(),
            context.cast::<mpsc::Sender<Event>>().as_ref(),
        ) else {
            return;
        };
        let code = note.NotificationCode;
        let ok = code != wlan_notification_acm_connection_complete.0 as u32
            || (!note.pData.is_null()
                && note.dwDataSize as usize >= size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>()
                && (*note.pData.cast::<WLAN_CONNECTION_NOTIFICATION_DATA>()).wlanReasonCode
                    == WLAN_REASON_CODE_SUCCESS);
        let _ = tx.send((note.InterfaceGuid, code, ok));
    }
}

fn from_available(interface: GUID, value: &WLAN_AVAILABLE_NETWORK) -> Option<Network> {
    let raw = &value.dot11Ssid;
    let ssid = raw.ucSSID.get(..raw.uSSIDLength as usize)?.to_vec();
    let profile = if value.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0 {
        wide(&value.strProfileName)
    } else {
        String::new()
    };
    let name = if ssid.is_empty() {
        profile.clone()
    } else {
        String::from_utf8_lossy(&ssid).into_owned()
    };
    if name.trim().is_empty() {
        return None;
    }
    Some(Network {
        name,
        target: Target {
            interface,
            ssid,
            profile,
            protected: value.bSecurityEnabled.as_bool(),
        },
        connected: value.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
        quality: Some(value.wlanSignalQuality.min(100) as u8),
        connectable: value.bNetworkConnectable.as_bool()
            && value.dot11BssType == dot11_BSS_type_infrastructure,
    })
}

impl Client {
    fn open() -> Outcome<Self> {
        let mut handle = HANDLE::default();
        let mut version = 0;
        // SAFETY: valid out pointers. 'handle' is owned only on success.
        unsafe {
            check(WlanOpenHandle(2, None, &mut version, &mut handle))?;
        }
        let (tx, rx) = mpsc::channel();
        Ok(Self {
            handle,
            tx: Box::new(tx),
            rx,
        })
    }
    fn interfaces(&self) -> Outcome<Vec<GUID>> {
        let mut list = Allocation::<WLAN_INTERFACE_INFO_LIST>(ptr::null_mut());
        // SAFETY: count belongs to the trailing array in this WLAN allocation.
        unsafe {
            check(WlanEnumInterfaces(self.handle, None, &mut list.0))?;
            let p = list.0.as_ref().ok_or(Fault::Temporary)?;
            let rows = std::slice::from_raw_parts(
                ptr::addr_of!((*list.0).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>(),
                p.dwNumberOfItems.min(64) as usize,
            );
            Ok(rows.iter().map(|i| i.InterfaceGuid).collect())
        }
    }
    fn available(&self, guid: GUID) -> Outcome<Vec<Network>> {
        let mut list = Allocation::<WLAN_AVAILABLE_NETWORK_LIST>(ptr::null_mut());
        // SAFETY: Windows owns the list format and returns a counted tail.
        unsafe {
            check(WlanGetAvailableNetworkList(
                self.handle,
                &guid,
                0,
                None,
                &mut list.0,
            ))?;
            let p = list.0.as_ref().ok_or(Fault::Temporary)?;
            let rows = std::slice::from_raw_parts(
                ptr::addr_of!((*list.0).Network).cast::<WLAN_AVAILABLE_NETWORK>(),
                p.dwNumberOfItems.min(1024) as usize,
            );
            Ok(rows
                .iter()
                .filter_map(|row| from_available(guid, row))
                .collect())
        }
    }
    fn known(&self, guid: GUID) -> Outcome<Vec<String>> {
        let mut list = Allocation::<WLAN_PROFILE_INFO_LIST>(ptr::null_mut());
        // SAFETY: profile names only. No profile XML or keys are requested.
        unsafe {
            check(WlanGetProfileList(self.handle, &guid, None, &mut list.0))?;
            let p = list.0.as_ref().ok_or(Fault::Temporary)?;
            let rows = std::slice::from_raw_parts(
                ptr::addr_of!((*list.0).ProfileInfo).cast::<WLAN_PROFILE_INFO>(),
                p.dwNumberOfItems.min(512) as usize,
            );
            Ok(rows
                .iter()
                .map(|p| wide(&p.strProfileName))
                .filter(|s| !s.is_empty())
                .collect())
        }
    }
    fn wait(
        &self,
        interface: GUID,
        success: WLAN_NOTIFICATION_ACM,
        failure: Option<WLAN_NOTIFICATION_ACM>,
        timeout: u64,
        alive: &AtomicBool,
    ) -> Outcome<()> {
        let deadline = Instant::now() + Duration::from_secs(timeout);
        while Instant::now() < deadline && alive.load(Ordering::Acquire) {
            if let Ok((guid, code, ok)) = self.rx.recv_timeout(Duration::from_millis(150))
                && guid == interface
            {
                if code == success.0 as u32 {
                    return if ok { Ok(()) } else { Err(Fault::Failed) };
                }
                if failure.is_some_and(|c| c.0 as u32 == code) {
                    return Err(Fault::Failed);
                }
            }
        }
        Err(Fault::Timeout)
    }
    fn change(&self, change: &Change, alive: &AtomicBool) -> Outcome<()> {
        // SAFETY: the boxed sender remains fixed through WlanCloseHandle.
        unsafe {
            check(WlanRegisterNotification(
                self.handle,
                WLAN_NOTIFICATION_SOURCE_ACM,
                false,
                Some(notify),
                Some(ptr::from_ref(self.tx.as_ref()).cast()),
                None,
                None,
            ))?;
        }
        match change {
            Change::Scan => {
                let interfaces = self.interfaces()?;
                if interfaces.is_empty() {
                    return Err(Fault::Unavailable);
                }
                for guid in interfaces {
                    if !alive.load(Ordering::Acquire) {
                        break;
                    }
                    // SAFETY: scan this adapter once, without a filter.
                    unsafe {
                        check(WlanScan(self.handle, &guid, None, None, None))?;
                    }
                    self.wait(
                        guid,
                        wlan_notification_acm_scan_complete,
                        Some(wlan_notification_acm_scan_fail),
                        5,
                        alive,
                    )?;
                }
            }
            Change::Disconnect(t) => {
                if !self
                    .available(t.interface)?
                    .iter()
                    .any(|n| n.connected && n.target == *t)
                {
                    return Err(Fault::Changed);
                }
                // SAFETY: target connection was rechecked before disconnect.
                unsafe {
                    check(WlanDisconnect(self.handle, &t.interface, None))?;
                }
                self.wait(
                    t.interface,
                    wlan_notification_acm_disconnected,
                    None,
                    8,
                    alive,
                )?;
            }
            Change::Connect(t) => {
                let current = self.available(t.interface)?;
                if !current.iter().any(|n| n.target == *t && n.connectable) {
                    return Err(Fault::Changed);
                }
                let name = HSTRING::from(t.profile.as_str());
                let mut ssid = DOT11_SSID::default();
                let mut params = WLAN_CONNECTION_PARAMETERS {
                    dot11BssType: dot11_BSS_type_infrastructure,
                    ..Default::default()
                };
                if t.profile.is_empty() {
                    if t.protected || t.ssid.is_empty() || t.ssid.len() > 32 {
                        return Err(Fault::Permission);
                    }
                    ssid.uSSIDLength = t.ssid.len() as u32;
                    ssid.ucSSID[..t.ssid.len()].copy_from_slice(&t.ssid);
                    params.wlanConnectionMode = wlan_connection_mode_discovery_unsecure;
                    params.pDot11Ssid = &mut ssid;
                } else {
                    params.wlanConnectionMode = wlan_connection_mode_profile;
                    params.strProfile = PCWSTR(name.as_ptr());
                }
                // SAFETY: profile and SSID storage are live for the call.
                unsafe {
                    check(WlanConnect(self.handle, &t.interface, &params, None))?;
                }
                self.wait(
                    t.interface,
                    wlan_notification_acm_connection_complete,
                    Some(wlan_notification_acm_connection_attempt_fail),
                    25,
                    alive,
                )?;
                if !self
                    .available(t.interface)?
                    .iter()
                    .any(|n| n.connected && n.target == *t)
                {
                    return Err(Fault::Failed);
                }
            }
        }
        Ok(())
    }
}
pub(super) fn change(change: &Change, alive: &AtomicBool) -> Outcome<()> {
    Client::open()?.change(change, alive)
}

pub(super) fn read(list: bool) -> Wifi {
    let mut data = Wifi {
        radio: read_radio(RadioKind::WiFi),
        airplane: muelle_shell::status::airplane_state(),
        ..Wifi::default()
    };
    if !list || data.radio == RadioStatus::Off {
        return data;
    }
    let client = match Client::open() {
        Ok(c) => c,
        Err(err) => {
            data.error = Some(err);
            return data;
        }
    };
    let interfaces = match client.interfaces() {
        Ok(v) => v,
        Err(err) => {
            data.error = Some(err);
            return data;
        }
    };
    if interfaces.is_empty() {
        data.radio = RadioStatus::Missing;
    }
    for guid in interfaces {
        match client.available(guid) {
            Ok(rows) => data.networks.extend(rows),
            Err(err) => data.error = Some(err),
        }
        if let Ok(profiles) = client.known(guid) {
            for profile in profiles {
                if !data
                    .networks
                    .iter()
                    .any(|v| v.target.interface == guid && v.target.profile == profile)
                {
                    data.networks.push(Network {
                        name: profile.clone(),
                        target: Target {
                            interface: guid,
                            profile,
                            ssid: Vec::new(),
                            protected: false,
                        },
                        connected: false,
                        quality: None,
                        connectable: false,
                    });
                }
            }
        }
    }
    data.networks.sort_by_key(|row| {
        (
            !row.connected,
            row.target.profile.is_empty(),
            std::cmp::Reverse(row.quality),
        )
    });
    data
}
