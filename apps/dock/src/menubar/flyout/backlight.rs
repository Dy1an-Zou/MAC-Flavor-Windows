//! Laptop panel backlights use the active WMI instance for this exact display.
//! No default-display fallback when the identity cannot be matched.
use anyhow::{Context, Result, ensure};
use windows::{
    Win32::System::{
        Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        Variant::VARIANT,
        Wmi::*,
    },
    core::{BSTR, PCWSTR, w},
};

fn instance_matches(device: &str, instance: &str) -> bool {
    let path = device
        .strip_prefix(r"\\?\")
        .unwrap_or(device)
        .split("#{")
        .next()
        .unwrap_or("")
        .replace('#', r"\");
    if path.is_empty() {
        return false;
    }
    let Some((prefix, suffix)) = instance.rsplit_once('_') else {
        return path.eq_ignore_ascii_case(instance);
    };
    prefix.eq_ignore_ascii_case(&path)
        && !suffix.is_empty()
        && suffix.chars().all(|v| v.is_ascii_digit())
}
fn field(item: &IWbemClassObject, name: PCWSTR) -> Result<VARIANT> {
    let mut v = VARIANT::default();
    unsafe {
        item.Get(name, 0, &mut v, None, None)?;
    }
    Ok(v)
}
fn query(svc: &IWbemServices, class: &str, display: &str) -> Result<IWbemClassObject> {
    // SAFETY: the WQL class is a constant, never a device-provided string.
    unsafe {
        let query = BSTR::from(format!("SELECT * FROM {class} WHERE Active=TRUE").as_str());
        let rows = svc.ExecQuery(
            &BSTR::from("WQL"),
            &query,
            WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY,
            None,
        )?;
        for _ in 0..16 {
            let mut row = [None];
            let mut count = 0;
            rows.Next(1500, &mut row, &mut count).ok()?;
            let Some(obj) = row[0].take() else {
                break;
            };
            let name = BSTR::try_from(&field(&obj, w!("InstanceName"))?)?.to_string();
            if instance_matches(display, &name) {
                return Ok(obj);
            }
        }
    }
    anyhow::bail!("no matching internal monitor")
}
pub(super) fn brightness(path: &str, set: Option<u8>) -> Result<u8> {
    // SAFETY: all calls use the menu worker's MTA, local WMI and an
    // instance path supplied by that same provider. VARIANTs clear on drop.
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let empty = BSTR::new();
        let svc = locator.ConnectServer(
            &BSTR::from(r"ROOT\WMI"),
            &empty,
            &empty,
            &empty,
            0,
            &empty,
            None,
        )?;
        if let Some(level) = set {
            let method = query(&svc, "WmiMonitorBrightnessMethods", path)?;
            let key = BSTR::try_from(&field(&method, w!("__PATH"))?)?;
            let mut class = None;
            svc.GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                WBEM_FLAG_RETURN_WBEM_COMPLETE,
                None,
                Some(&mut class),
                None,
            )?;
            let mut signature = None;
            class.context("method class")?.GetMethod(
                w!("WmiSetBrightness"),
                0,
                &mut signature,
                std::ptr::null_mut(),
            )?;
            let args = signature.context("input parameters")?.SpawnInstance(0)?;
            args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            args.Put(w!("Brightness"), 0, &VARIANT::from(level.min(100)), 0)?;
            let mut status = None;
            svc.ExecMethod(
                &key,
                &BSTR::from("WmiSetBrightness"),
                WBEM_FLAG_RETURN_WBEM_COMPLETE,
                None,
                &args,
                Some(&mut status),
                None,
            )?;
            ensure!(
                u32::try_from(&field(
                    &status.context("return status")?,
                    w!("ReturnValue")
                )?)? == 0,
                "brightness rejected"
            );
        }
        let panel = query(&svc, "WmiMonitorBrightness", path)?;
        let value = u32::try_from(&field(&panel, w!("CurrentBrightness"))?)?;
        ensure!(value <= 100, "invalid brightness");
        Ok(value as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_internal_backlight_is_bound_to_the_display_instance() {
        let path = r"\\?\DISPLAY#ACM1234#5&abc&2&UID1#{abc}";
        assert!(instance_matches(path, r"DISPLAY\acm1234\5&abc&2&UID1_0"));
        assert!(!instance_matches(path, r"DISPLAY\acm1234\5&abc&2&UID11_0"));
        assert!(!instance_matches(path, r"DISPLAY\acm1234\5&abc&2&UID1_bad"));
    }
}
