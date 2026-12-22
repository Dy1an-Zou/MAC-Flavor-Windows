//! Active Windows display paths and their physical brightness controls.
//! Slow monitor I/O is always outside the compositor thread.
use super::{
    backlight,
    native::{Fault, wide},
};
use muelle_shell::system;
use windows::Win32::{
    Devices::Display::*,
    Foundation::{POINT, RECT},
    Graphics::Gdi::{
        GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFOEXW, MonitorFromPoint,
    },
};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Display {
    pub id: String,
    pub name: String,
    pub screen: RECT,
    pub hz: u32,
    pub internal: bool,
    pub brightness: Option<u8>,
    pub hdr: Option<bool>,
    pub can_hdr: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Projection {
    Local,
    Clone,
    Extend,
    External,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Brightness(String, u8),
    Hdr(String, bool),
    Projection(Projection),
}

struct Physical(Vec<PHYSICAL_MONITOR>);
impl Drop for Physical {
    fn drop(&mut self) {
        // SAFETY: the complete array of acquired handles is released once.
        unsafe {
            let _ = DestroyPhysicalMonitors(&self.0);
        }
    }
}
fn percent(min: u32, current: u32, max: u32) -> Option<u8> {
    if min >= max || current < min || current > max {
        return None;
    }
    let range = u64::from(max - min);
    Some(((u64::from(current - min) * 100 + range / 2) / range) as u8)
}
fn absolute(min: u32, pct: u8, max: u32) -> u32 {
    min + ((u64::from(max.saturating_sub(min)) * u64::from(pct.min(100)) + 50) / 100) as u32
}
fn ddc(h: HMONITOR, level: Option<u8>) -> Option<u8> {
    // SAFETY: cloned/combined displays have ambiguous physical addresses.
    // Never write when one logical source controls multiple panels.
    unsafe {
        let mut count = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut count).ok()?;
        if count != 1 {
            return None;
        }
        let mut p = vec![PHYSICAL_MONITOR::default()];
        GetPhysicalMonitorsFromHMONITOR(h, &mut p).ok()?;
        let p = Physical(p);
        let handle = p.0[0].hPhysicalMonitor;
        let (mut lo, mut current, mut hi) = (0, 0, 0);
        if GetMonitorBrightness(handle, &mut lo, &mut current, &mut hi) == 0 {
            // Some monitors omit the DDC capability string required by
            // the high-level API but implement MCCS luminance (VCP 10h).
            // Only set a continuous control with a sane supported range.
            let mut kind = MC_VCP_CODE_TYPE::default();
            if GetVCPFeatureAndVCPFeatureReply(
                handle,
                0x10,
                Some(&mut kind),
                &mut current,
                Some(&mut hi),
            ) == 0
                || kind != MC_SET_PARAMETER
                || hi > 65535
            {
                return None;
            }
            let old = percent(0, current, hi)?;
            if let Some(v) = level
                && old != v
            {
                if SetVCPFeature(handle, 0x10, absolute(0, v, hi)) == 0
                    || GetVCPFeatureAndVCPFeatureReply(
                        handle,
                        0x10,
                        None,
                        &mut current,
                        Some(&mut hi),
                    ) == 0
                {
                    return None;
                }
                return percent(0, current, hi);
            }
            return Some(old);
        }
        let old = percent(lo, current, hi)?;
        if let Some(v) = level
            && old != v
        {
            if SetMonitorBrightness(handle, absolute(lo, v, hi)) == 0 {
                return None;
            }
            if GetMonitorBrightness(handle, &mut lo, &mut current, &mut hi) == 0 {
                return None;
            }
            return percent(lo, current, hi);
        }
        Some(old)
    }
}

struct Route {
    path: DISPLAYCONFIG_PATH_INFO,
    source: String,
    id: String,
    name: String,
    internal: bool,
}
fn routes() -> Result<Vec<Route>, Fault> {
    let mut paths = 0;
    let mut modes = 0;
    // SAFETY: both arrays have exactly the reported capacity. A concurrent
    // layout change causes an error instead of indexing stale paths.
    unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes).ok()?;
        if paths == 0 || paths > 128 || modes > 1024 {
            return Err(Fault::Temporary);
        }
        let mut p = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut m = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            p.as_mut_ptr(),
            &mut modes,
            m.as_mut_ptr(),
            None,
        )
        .ok()?;
        let mut routes = Vec::new();
        for path in p.into_iter().take(paths as usize) {
            let src = path.sourceInfo;
            let dst = path.targetInfo;
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: src.adapterId,
                    id: src.id,
                },
                ..Default::default()
            };
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: dst.adapterId,
                    id: dst.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0
                || DisplayConfigGetDeviceInfo(&mut target.header) != 0
            {
                continue;
            }
            let id = wide(&target.monitorDevicePath);
            if id.is_empty() {
                continue;
            }
            let source = wide(&source.viewGdiDeviceName);
            let mut name = wide(&target.monitorFriendlyDeviceName);
            if name.is_empty() {
                name = source.clone();
            }
            let internal = matches!(
                dst.outputTechnology,
                DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
                    | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
                    | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS
                    | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED
            );
            routes.push(Route {
                path,
                source,
                id,
                name,
                internal,
            });
        }
        Ok(routes)
    }
}

// WinSDK 26100 wingdi.h. The locked windows crate has only the older
// advanced-color structures, which cannot distinguish WCG from HDR.
#[repr(C)]
struct ColorInfo2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    encoding: u32,
    bits: u32,
    mode: u32,
}
#[repr(C)]
struct SetHdr {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    enable: u32,
}
fn header<T>(path: &DISPLAYCONFIG_PATH_INFO, code: i32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(code),
        size: size_of::<T>() as u32,
        adapterId: path.targetInfo.adapterId,
        id: path.targetInfo.id,
    }
}
fn hdr(path: &DISPLAYCONFIG_PATH_INFO) -> (Option<bool>, bool) {
    let mut packet = ColorInfo2 {
        header: header::<ColorInfo2>(path, 15),
        flags: 0,
        encoding: 0,
        bits: 0,
        mode: 0,
    };
    // SAFETY: repr(C), header is first. Unknown packet types on older
    // versions must fall back to Windows, not enable advanced color blindly.
    if unsafe { DisplayConfigGetDeviceInfo(&mut packet.header) } != 0
        || packet.flags & (1 << 4) == 0
    {
        return (None, false);
    }
    (Some(packet.mode == 2), packet.flags & (1 << 3) == 0)
}
fn monitors() -> Vec<(HMONITOR, String, RECT)> {
    system::monitors()
        .into_iter()
        .filter_map(|m| {
            let rect = m.screen;
            // SAFETY: read the logical monitor's current GDI source name.
            unsafe {
                let handle = MonitorFromPoint(
                    POINT {
                        x: rect.left,
                        y: rect.top,
                    },
                    MONITOR_DEFAULTTONULL,
                );
                let mut info = MONITORINFOEXW::default();
                info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
                GetMonitorInfoW(handle, &mut info.monitorInfo)
                    .as_bool()
                    .then(|| (handle, wide(&info.szDevice), rect))
            }
        })
        .collect()
}
impl Route {
    fn level(&self, h: HMONITOR, requested: Option<u8>, unambiguous: bool) -> Option<u8> {
        if self.internal {
            backlight::brightness(&self.id, requested).ok()
        } else if unambiguous {
            ddc(h, requested)
        } else {
            None
        }
    }
}
pub(super) fn read() -> Result<Vec<Display>, Fault> {
    let routes = routes()?;
    let mut out = Vec::new();
    for (h, name, screen) in monitors() {
        let targets: Vec<_> = routes.iter().filter(|r| r.source == name).collect();
        for route in &targets {
            let refresh = route.path.targetInfo.refreshRate;
            let hz = if refresh.Denominator == 0 {
                0
            } else {
                (f64::from(refresh.Numerator) / f64::from(refresh.Denominator)).round() as u32
            };
            let (hdr, can_hdr) = hdr(&route.path);
            let brightness = route.level(h, None, targets.len() == 1);
            out.push(Display {
                id: route.id.clone(),
                name: route.name.clone(),
                screen,
                hz,
                internal: route.internal,
                brightness,
                hdr,
                can_hdr,
            });
        }
    }
    if out.is_empty() {
        Err(Fault::Temporary)
    } else {
        Ok(out)
    }
}
pub(super) fn change(change: &Change) -> Result<(), Fault> {
    if let Change::Projection(mode) = change {
        let topology = match mode {
            Projection::Local => SDC_TOPOLOGY_INTERNAL,
            Projection::External => SDC_TOPOLOGY_EXTERNAL,
            Projection::Clone => SDC_TOPOLOGY_CLONE,
            Projection::Extend => SDC_TOPOLOGY_EXTEND,
        };
        // SAFETY: called only after explicit in-menu confirmation. Windows
        // validates the saved topology before applying it.
        unsafe {
            if SetDisplayConfig(None, None, topology | SDC_VALIDATE) != 0 {
                return Err(Fault::Unavailable);
            }
            if SetDisplayConfig(None, None, topology | SDC_APPLY) != 0 {
                return Err(Fault::Failed);
            }
        }
        return Ok(());
    }
    let routes = routes()?;
    match change {
        Change::Hdr(id, enabled) => {
            let route = routes.iter().find(|r| r.id == *id).ok_or(Fault::Changed)?;
            let (old, can) = hdr(&route.path);
            if !can {
                return Err(Fault::Unavailable);
            }
            if old == Some(*enabled) {
                return Ok(());
            }
            let p = SetHdr {
                header: header::<SetHdr>(&route.path, 16),
                enable: u32::from(*enabled),
            };
            // SAFETY: exact active path, HDR capability and owner checked.
            if unsafe { DisplayConfigSetDeviceInfo(&p.header) } != 0 {
                return Err(Fault::Failed);
            }
            Ok(())
        }
        Change::Brightness(id, level) => {
            let route = routes.iter().find(|r| r.id == *id).ok_or(Fault::Changed)?;
            let (h, _, _) = monitors()
                .into_iter()
                .find(|(_, name, _)| *name == route.source)
                .ok_or(Fault::Changed)?;
            let unique = routes.iter().filter(|r| r.source == route.source).count() == 1;
            route.level(h, Some(*level), unique).ok_or(Fault::Failed)?;
            Ok(())
        }
        Change::Projection(_) => Err(Fault::Changed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brightness_respects_actual_ddc_range_and_never_invents_zero() {
        assert_eq!(percent(20, 60, 100), Some(50));
        assert_eq!(absolute(20, 50, 100), 60);
        assert_eq!(absolute(20, 101, 100), 100);
        assert_eq!(percent(0, 0, 0), None);
        assert_eq!(percent(20, 19, 100), None);
        assert_eq!(percent(20, 101, 100), None);
        assert_eq!(percent(0, u32::MAX, u32::MAX), Some(100));
    }
}
