//! IP Helper and Windows VPN phonebook. Offline and unreadable are distinct.
use super::native::{Fault, wide};
use windows::{
    Win32::{
        Foundation::ERROR_BUFFER_OVERFLOW,
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp, Rras::*},
        Networking::WinSock::{
            AF_INET, AF_INET6, InetNtopW, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS,
        },
    },
    core::{HSTRING, PCWSTR},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Adapter {
    pub name: String,
    pub wired: bool,
    pub up: bool,
    pub addresses: Vec<String>,
    pub gateways: Vec<String>,
    pub dns: Vec<String>,
    pub metric: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Vpn {
    pub name: String,
    pub connected: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Network {
    pub profile: Option<String>,
    pub adapters: Result<Vec<Adapter>, Fault>,
    pub vpn: Result<Vec<Vpn>, Fault>,
}

fn address(addr: SOCKET_ADDRESS) -> Option<String> {
    let mut buf = [0_u16; 64];
    // SAFETY: sockaddr pointers are valid while iterating the adapter buffer.
    // Check the family and byte length before reading either concrete layout.
    unsafe {
        let family = addr.lpSockaddr.as_ref()?.sa_family;
        let ptr = match family {
            AF_INET if addr.iSockaddrLength >= size_of::<SOCKADDR_IN>() as i32 => {
                std::ptr::addr_of!((*addr.lpSockaddr.cast::<SOCKADDR_IN>()).sin_addr).cast()
            }
            AF_INET6 if addr.iSockaddrLength >= size_of::<SOCKADDR_IN6>() as i32 => {
                std::ptr::addr_of!((*addr.lpSockaddr.cast::<SOCKADDR_IN6>()).sin6_addr).cast()
            }
            _ => return None,
        };
        if InetNtopW(i32::from(family.0), ptr, &mut buf).is_null() {
            return None;
        }
    }
    Some(wide(&buf))
}
fn adapters() -> Result<Vec<Adapter>, Fault> {
    let mut bytes = 16_384u32;
    let mut out = Vec::new();
    // SAFETY: the backing vector is aligned and survives every walk of its
    // address chains. Retry boundedly if interfaces change during enumeration.
    unsafe {
        for _ in 0..3 {
            if bytes > 4 * 1024 * 1024 {
                return Err(Fault::Temporary);
            }
            let mut buffer = vec![0_u64; (bytes as usize).div_ceil(8)];
            let mut head = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            match GetAdaptersAddresses(
                0,
                GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST,
                None,
                Some(head),
                &mut bytes,
            ) {
                0 => {}
                n if n == ERROR_BUFFER_OVERFLOW.0 => continue,
                _ => return Err(Fault::Temporary),
            }
            while let Some(i) = head.as_ref() {
                head = i.Next;
                let up = i.OperStatus == IfOperStatusUp;
                let wired = i.IfType == IF_TYPE_ETHERNET_CSMACD;
                if i.IfType == IF_TYPE_SOFTWARE_LOOPBACK || (!up && !wired) {
                    continue;
                }
                let mut a = Adapter {
                    name: i.FriendlyName.to_string().unwrap_or_default(),
                    wired,
                    up,
                    metric: i.Ipv4Metric,
                    addresses: Vec::new(),
                    gateways: Vec::new(),
                    dns: Vec::new(),
                };
                let mut it = i.FirstUnicastAddress;
                while let Some(ip) = it.as_ref() {
                    a.addresses.extend(address(ip.Address));
                    it = ip.Next;
                }
                let mut it = i.FirstGatewayAddress;
                while let Some(ip) = it.as_ref() {
                    a.gateways.extend(address(ip.Address));
                    it = ip.Next;
                }
                let mut it = i.FirstDnsServerAddress;
                while let Some(ip) = it.as_ref() {
                    a.dns.extend(address(ip.Address));
                    it = ip.Next;
                }
                out.push(a);
            }
            out.sort_by_key(|a| (!a.up, a.gateways.is_empty(), a.metric));
            return Ok(out);
        }
    }
    Err(Fault::Temporary)
}

fn connected() -> Result<Vec<RASCONNW>, Fault> {
    let mut rows = vec![RASCONNW::default(); 8];
    for _ in 0..3 {
        rows[0].dwSize = size_of::<RASCONNW>() as u32;
        let mut bytes = size_of_val(rows.as_slice()) as u32;
        let mut count = 0;
        // SAFETY: array size in bytes, and dwSize initialized as required.
        match unsafe { RasEnumConnectionsW(Some(rows.as_mut_ptr()), &mut bytes, &mut count) } {
            0 => {
                rows.truncate(count as usize);
                return Ok(rows);
            }
            ERROR_BUFFER_TOO_SMALL if bytes <= 1_048_576 => rows.resize(
                (bytes as usize).div_ceil(size_of::<RASCONNW>()).max(1),
                Default::default(),
            ),
            _ => break,
        }
    }
    Err(Fault::Temporary)
}

fn vpn() -> Result<Vec<Vpn>, Fault> {
    let active = connected()?;
    let mut entries = vec![RASENTRYNAMEW::default(); 8];
    for _ in 0..3 {
        entries[0].dwSize = size_of::<RASENTRYNAMEW>() as u32;
        let mut bytes = size_of_val(entries.as_slice()) as u32;
        let mut count = 0;
        // SAFETY: buffers are owned, sized by bytes and bounded. Only
        // inspect entry type, keeping dial-up entries out of the VPN list.
        unsafe {
            match RasEnumEntriesW(
                PCWSTR::null(),
                PCWSTR::null(),
                Some(entries.as_mut_ptr()),
                &mut bytes,
                &mut count,
            ) {
                0 => {}
                ERROR_BUFFER_TOO_SMALL if bytes <= 2_097_152 => {
                    entries.resize(
                        (bytes as usize).div_ceil(size_of::<RASENTRYNAMEW>()).max(1),
                        Default::default(),
                    );
                    continue;
                }
                _ => return Err(Fault::Temporary),
            }
            let mut list = Vec::new();
            for e in entries.iter().take(count.min(256) as usize) {
                let name = wide(&e.szEntryName);
                let mut info = RASENTRYW {
                    dwSize: size_of::<RASENTRYW>() as u32,
                    ..Default::default()
                };
                let mut size = info.dwSize;
                if RasGetEntryPropertiesW(
                    PCWSTR::null(),
                    PCWSTR(e.szEntryName.as_ptr()),
                    Some(&mut info),
                    &mut size,
                    None,
                    None,
                ) != 0
                    || info.dwType != RASET_Vpn
                {
                    continue;
                }
                let connected = active.iter().any(|c| wide(&c.szEntryName) == name);
                list.push(Vpn { name, connected });
            }
            return Ok(list);
        }
    }
    Err(Fault::Temporary)
}

pub(super) fn toggle_vpn(entry: &Vpn) -> Result<(), Fault> {
    if !vpn()?.contains(entry) {
        return Err(Fault::Changed);
    }
    // SAFETY: only an explicitly chosen VPN entry. The Windows-owned RAS
    // dialog handles any authentication UI. No credentials enter Muelle.
    unsafe {
        if entry.connected {
            let connection = connected()?
                .into_iter()
                .find(|c| wide(&c.szEntryName) == entry.name)
                .ok_or(Fault::Changed)?;
            if RasHangUpW(connection.hrasconn) != 0 {
                return Err(Fault::Failed);
            }
        } else {
            let mut dlg = RASDIALDLG {
                dwSize: size_of::<RASDIALDLG>() as u32,
                ..Default::default()
            };
            if !RasDialDlgW(
                PCWSTR::null(),
                &HSTRING::from(entry.name.as_str()),
                PCWSTR::null(),
                &mut dlg,
            )
            .as_bool()
            {
                return Err(Fault::Failed);
            }
        }
    }
    Ok(())
}
pub(super) fn read() -> Network {
    let profile =
        windows::Networking::Connectivity::NetworkInformation::GetInternetConnectionProfile()
            .and_then(|profile| profile.ProfileName())
            .ok()
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
    Network {
        profile,
        adapters: adapters(),
        vpn: vpn(),
    }
}
