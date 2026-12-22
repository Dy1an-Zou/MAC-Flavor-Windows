//! The live accessibility element supplies both the label and the action.
//! Explorer's icon cache can only supply artwork and a persistent pin key.
use super::{native, registry::Record};
use std::collections::HashMap;
use windows::Win32::Foundation::RECT;

pub(super) fn caption(input: &str) -> String {
    let line = input
        .lines()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or("");
    // XAML sometimes joins the old and new accessible names into one line.
    // A changing status must not make a stale security or device claim.
    let normalized = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = normalized
        .split_once(" - ")
        .filter(|(s, _)| !s.is_empty())
        .map_or(&normalized[..], |(title, _)| title);
    if let Some((app, detail)) = title.split_once(" V")
        && detail.chars().next().is_some_and(|c| c.is_ascii_digit())
        && detail.ends_with(".json)")
    {
        return app.to_owned();
    }
    for (i, _) in title.match_indices(' ') {
        let (prefix, rest) = title.split_at(i);
        if let Some(tail) = rest.trim_start().strip_prefix(prefix)
            && (tail.is_empty() || tail.starts_with([' ', ':', '：', '·', '…']))
        {
            return prefix.to_owned();
        }
        if prefix.contains(' ') && rest.ends_with(&format!(" {prefix}")) {
            return rest.trim_start().to_owned();
        }
    }
    title.to_owned()
}

fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

// Use distinctive names to cross-check icon *artwork*. A stem never supplies
// a visible label, an invocation target, or a fallback application launch.
fn artwork_key(record: &Record) -> Option<String> {
    if let Some(hint) = record.tip.as_deref() {
        let key = compact(&caption(hint));
        if key.chars().count() >= 3 {
            return Some(key);
        }
    }
    let name = record.executable.as_ref()?.file_stem()?.to_str()?;
    let lower = compact(name);
    if matches!(
        lower.as_str(),
        "explorer" | "app" | "launcher" | "host" | "client"
    ) {
        return None;
    }
    let base = ["applauncher", "client", "desktop"]
        .into_iter()
        .find_map(|suffix| lower.strip_suffix(suffix))
        .unwrap_or(&lower);
    (base.chars().count() >= 3).then(|| base.to_owned())
}

pub(super) struct ButtonInfo<'a> {
    pub name: &'a str,
    pub rect: RECT,
    pub overflow: bool,
}

/// Return the artwork index for each live button, never the other way around.
/// If the cache and tree change between reads, keep valid independent matches
/// and leave ambiguous artwork unbound until the next structure notification.
pub(super) fn pair(
    buttons: &[ButtonInfo<'_>],
    records: &[Record],
    locations: &HashMap<u64, RECT>,
) -> Vec<Option<usize>> {
    let mut available = records
        .iter()
        .enumerate()
        .filter_map(|(i, r)| locations.contains_key(&r.id).then_some(i))
        .collect::<Vec<_>>();
    let mut result = vec![None; buttons.len()];
    for (i, item) in buttons.iter().enumerate() {
        let mut matching = available
            .iter()
            .copied()
            .filter(|&j| native::contains(item.rect, locations[&records[j].id]));
        if let Some(j) = matching.next()
            && matching.next().is_none()
            && buttons
                .iter()
                .filter(|b| native::contains(b.rect, locations[&records[j].id]))
                .count()
                == 1
        {
            result[i] = Some(j);
        }
    }
    available.retain(|j| !result.contains(&Some(*j)));
    let hidden: Vec<_> = buttons
        .iter()
        .enumerate()
        .filter(|(i, b)| b.overflow && result[*i].is_none())
        .map(|(i, b)| (i, compact(b.name)))
        .collect();
    if hidden.is_empty() {
        return result;
    }
    // The closed overflow reports empty rectangles, and Shell returns the
    // same chevron for every hidden icon. UIOrderList includes old installs:
    // filter to the active Shell identities *before* comparing ranks.
    available.sort_unstable_by_key(|&j| records[j].order);
    let keys = available
        .iter()
        .map(|&j| artwork_key(&records[j]))
        .collect::<Vec<_>>();
    let mut links = Vec::new();
    for (rank, key) in keys.iter().enumerate() {
        let Some(key) = key.as_deref() else { continue };
        let score = |title: &str| {
            if title == key {
                3
            } else if title.starts_with(key)
                || title
                    .strip_prefix("打开")
                    .is_some_and(|s| s.starts_with(key))
            {
                2
            } else if title.ends_with(key) {
                1
            } else {
                0
            }
        };
        let best = hidden.iter().map(|(_, s)| score(s)).max().unwrap_or(0);
        if best == 0 {
            continue;
        }
        let mut matches = hidden
            .iter()
            .enumerate()
            .filter(|(_, (_, s))| score(s) == best);
        if let Some((row, _)) = matches.next()
            && matches.next().is_none()
        {
            links.push((row, rank));
        }
    }
    let anchors = links
        .iter()
        .copied()
        .filter(|(i, _)| links.iter().filter(|(j, _)| i == j).count() == 1)
        .collect::<Vec<_>>();
    for &(row, rank) in &anchors {
        result[hidden[row].0] = Some(available[rank]);
    }
    // Shell may retain a registered but application-hidden icon. Interpolate
    // only *balanced* runs between non-conflicting anchors. An extra record at
    // the start cannot shift every image after it by one position.
    if available.iter().all(|&j| records[j].order.is_some())
        && anchors.windows(2).all(|p| p[0].0 < p[1].0)
        && (!anchors.is_empty() || hidden.len() == 1)
    {
        let (mut start, mut first) = (0, 0);
        for (end, last) in anchors
            .iter()
            .copied()
            .chain([(hidden.len(), available.len())])
        {
            if end - start == last - first {
                for (row, index) in (start..end).zip(first..last) {
                    result[hidden[row].0] = Some(available[index]);
                }
            }
            start = end + 1;
            first = last + 1;
        }
    }
    #[cfg(all(test, feature = "tray-lab"))]
    if std::env::var_os("MUELLE_MENU_PREVIEW").is_some() {
        eprintln!(
            "MUELLE_ART buttons={} records={} ordered={} anchors={anchors:?} missing={:?}",
            hidden.len(),
            available.len(),
            available
                .iter()
                .filter(|&&j| records[j].order.is_some())
                .count(),
            hidden
                .iter()
                .enumerate()
                .filter_map(|(n, (i, _))| result[*i].is_none().then_some(n))
                .collect::<Vec<_>>()
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captions_preserve_real_titles_and_strip_repeated_details() {
        assert_eq!(caption("  \n 火绒安全软件\n版本号：6.0"), "火绒安全软件");
        assert_eq!(
            caption("Airdrop for Windows Airdrop for Windows · 2"),
            "Airdrop for Windows"
        );
        assert_eq!(
            caption("Windows 安全中心 - OK Windows 安全中心 - Warning"),
            "Windows 安全中心"
        );
        assert_eq!(caption("蓝牙设备"), "蓝牙设备");
        assert_eq!(caption("安全删除硬件并弹出媒体"), "安全删除硬件并弹出媒体");
        assert_eq!(
            caption("打开 Chrome 中的 Gemini"),
            "打开 Chrome 中的 Gemini"
        );
    }
    fn record(id: u64, order: usize, exe: &str) -> Record {
        Record {
            tip: None,
            id,
            order: Some(order),
            executable: Some(exe.into()),
            uid: None,
            guid: None,
            promoted: None,
        }
    }
    fn hidden(name: &str) -> ButtonInfo<'_> {
        ButtonInfo {
            name,
            rect: RECT::default(),
            overflow: true,
        }
    }
    #[test]
    fn unlisted_programs_do_not_shift_following_artwork() {
        let records = [
            record(1, 1, "First.exe"),
            record(2, 2, "Unused.exe"),
            record(3, 3, "Control.exe"),
            record(4, 4, "explorer.exe"),
            record(5, 5, "Last.exe"),
        ];
        let buttons = [
            hidden("First"),
            hidden("Control"),
            hidden("蓝牙设备"),
            hidden("Last"),
        ];
        let locations = records.iter().map(|r| (r.id, RECT::default())).collect();
        assert_eq!(
            pair(&buttons, &records, &locations),
            [Some(0), Some(2), Some(3), Some(4)]
        );
    }
    #[test]
    fn same_chevron_empty_rects_and_two_explorer_icons_do_not_create_duplicate_actions() {
        let shared = RECT {
            left: 2000,
            top: 1000,
            right: 2048,
            bottom: 1056,
        };
        let visible = RECT {
            left: 2048,
            right: 2096,
            ..shared
        };
        let records = [
            record(1, 147, "explorer.exe"),
            record(2, 130, "ChatGPT.exe"),
            record(3, 2, "stale.exe"),
            record(4, 141, "explorer.exe"),
            record(5, 0, "PimaxClient.exe"),
        ];
        let locations = HashMap::from([(1, shared), (2, visible), (4, shared), (5, shared)]);
        let mut buttons = [
            ButtonInfo {
                name: "ChatGPT",
                rect: visible,
                overflow: false,
            },
            hidden("Pimax"),
            hidden("安全删除硬件并弹出媒体"),
            hidden("蓝牙设备"),
        ];
        assert_eq!(
            pair(&buttons, &records, &locations),
            [Some(1), Some(4), Some(3), Some(0)]
        );
        buttons.swap(1, 3);
        assert_eq!(
            pair(&buttons, &records, &locations),
            [Some(1), None, None, Some(4)]
        );
        assert_eq!(
            pair(&buttons[..3], &records, &locations),
            [Some(1), None, None]
        );
    }
}
