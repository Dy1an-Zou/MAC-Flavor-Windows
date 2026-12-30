//! Preserve the on-disk spelling when starting a program.
use std::borrow::Cow;
use windows::core::{HSTRING, PCWSTR};

#[must_use]
pub(crate) fn canonical_program_path(program: &str) -> Cow<'_, str> {
    if !crate::tracker::is_program(program) {
        return Cow::Borrowed(program);
    }
    resolve_disk_casing(program).map_or(Cow::Borrowed(program), Cow::Owned)
}

fn resolve_disk_casing(path: &str) -> Option<String> {
    use std::path::{Component, Path, Prefix};
    use windows::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, WIN32_FIND_DATAW};

    let mut resolved = String::with_capacity(path.len());
    let mut components = Path::new(path).components();
    match components.next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(drive) => {
                resolved.push((drive as char).to_ascii_uppercase());
                resolved.push(':');
            }
            _ => return None,
        },
        _ => return None,
    }
    match components.next()? {
        Component::RootDir => resolved.push('\\'),
        _ => return None,
    }
    for component in components {
        let Component::Normal(segment) = component else {
            return None;
        };
        if !resolved.ends_with('\\') {
            resolved.push('\\');
        }
        let segment = segment.to_str()?;
        let keep = resolved.len();
        resolved.push_str(segment);
        let query = HSTRING::from(&resolved);
        let mut data = WIN32_FIND_DATAW::default();
        // SAFETY: `query` lives for the call and `handle` is closed below.
        let handle = unsafe { FindFirstFileW(PCWSTR(query.as_ptr()), &mut data) }.ok()?;
        // SAFETY: `handle` was just returned by `FindFirstFileW`.
        let _ = unsafe { FindClose(handle) };
        let len = data
            .cFileName
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(data.cFileName.len());
        let name = String::from_utf16(&data.cFileName[..len]).ok()?;
        resolved.truncate(keep);
        resolved.push_str(&name);
    }
    Some(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_program_path_restores_disk_casing_without_touching_non_programs() {
        let temp = std::env::temp_dir().join(format!("muelle-case-test-{}", std::process::id()));
        let nested = temp.join("Telegram Desktop");
        let exe = nested.join("Telegram.exe");
        let _ = std::fs::remove_dir_all(&temp);
        assert!(std::fs::create_dir_all(&nested).is_ok());
        assert!(std::fs::write(&exe, b"").is_ok());

        let lower = exe.to_string_lossy().to_lowercase();
        let resolved = canonical_program_path(&lower);
        assert!(resolved.ends_with(r"\Telegram Desktop\Telegram.exe"));
        assert!(
            resolved
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_uppercase())
        );

        // Non-programs and missing paths are returned unchanged.
        let url = "https://example.com/App.exe";
        assert_eq!(
            canonical_program_path("ms-settings:display"),
            "ms-settings:display"
        );
        assert_eq!(canonical_program_path(url), url);
        let missing = r"c:\muelle-missing-dir\app.exe";
        assert_eq!(canonical_program_path(missing), missing);
        assert_eq!(canonical_program_path("taskmgr.exe"), "taskmgr.exe");

        let _ = std::fs::remove_dir_all(&temp);
    }
}
