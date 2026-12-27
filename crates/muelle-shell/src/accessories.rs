//! Cached accessory data shared by the native reader and the menu bar.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub const MAX_DEVICES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mouse,
    Headset,
    Keyboard,
}

impl Kind {
    pub fn from_categories(categories: &[String]) -> Option<Self> {
        categories.iter().find_map(|category| {
            if category == "Input.Mouse" {
                Some(Self::Mouse)
            } else if category == "Input.Keyboard" {
                Some(Self::Keyboard)
            } else if category == "Audio.Headphones"
                || category.starts_with("Communication.Headset")
            {
                Some(Self::Headset)
            } else {
                None
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub percent: Option<u8>,
    pub conflicting: bool,
    /// The USB device has not replied since this cached observation.
    #[serde(default)]
    pub last_known: bool,
    pub active_audio: bool,
    /// The reading came from an enumerated USB receiver.
    #[serde(default)]
    pub usb: bool,
    /// True only when the device explicitly reports charging.
    #[serde(default)]
    pub charging: bool,
}

/// Information already received from the paired Bluetooth endpoint watcher.
/// The UI must probe operation support independently for each open menu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WirelessDevice {
    pub id: String,
    pub container: String,
    pub name: String,
    pub kind: Option<Kind>,
    pub controller: bool,
    pub paired: bool,
    #[serde(skip)]
    pub can_pair: bool,
    pub connected: Option<bool>,
    pub percent: Option<u8>,
    #[serde(skip)]
    pub audio_action: Option<bool>,
    pub battery_status: Option<String>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Loading,
    Ready,
    Unavailable,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub state: State,
    pub devices: Vec<Device>,
    /// None while enumerating or after a provider failure. Some(empty) means no pairings.
    #[serde(default)]
    pub paired: Option<Vec<WirelessDevice>>,
    /// Time Windows' cached data was received, not a measurement by the peripheral.
    pub received_at: Option<u64>,
}

impl Snapshot {
    pub fn valid(&self) -> bool {
        let mut ids = BTreeSet::new();
        let mut paired_ids = BTreeSet::new();
        self.paired.as_ref().is_none_or(|rows| {
            rows.len() <= MAX_DEVICES * 2
                && rows.iter().all(|device| {
                    device.paired
                        && !device.can_pair
                        && device.audio_action.is_none()
                        && !device.id.is_empty()
                        && device.id.len() <= 512
                        && paired_ids.insert(&device.id)
                        && !device.container.is_empty()
                        && device.container.len() <= 512
                        && !device.name.is_empty()
                        && device.name.len() <= 512
                        && device
                            .battery_status
                            .as_ref()
                            .is_none_or(|s| s.len() <= 256)
                        && device.percent.is_none_or(|percent| percent <= 100)
                })
        }) && self.devices.len() <= MAX_DEVICES
            && self.devices.iter().all(|device| {
                !device.id.is_empty()
                    && device.id.len() <= 512
                    && ids.insert(&device.id)
                    && !device.name.is_empty()
                    && device.name.len() <= 512
                    && device.percent.is_none_or(|percent| percent <= 100)
                    && (!device.last_known || (device.usb && !device.charging))
                    && !(device.conflicting && device.percent.is_some())
            })
    }

    /// Stable representatives, one of each category. A source failure never
    /// presents a previous percentage as a current reading.
    pub fn compact(&self) -> [Option<&Device>; 3] {
        if self.state != State::Ready {
            return [None, None, None];
        }
        [Kind::Mouse, Kind::Headset, Kind::Keyboard].map(|kind| {
            self.devices
                .iter()
                .filter(|device| device.kind == kind)
                .min_by_key(|device| (device.last_known, !device.active_audio))
        })
    }
}

pub struct Endpoint {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub connected: Option<bool>,
}

pub fn assemble(endpoints: Vec<Endpoint>, levels: BTreeMap<String, BTreeSet<u8>>) -> Vec<Device> {
    let mut devices = BTreeMap::new();
    for endpoint in endpoints {
        if endpoint.connected != Some(true) {
            continue;
        }
        let values: BTreeSet<u8> = levels
            .get(&endpoint.id)
            .into_iter()
            .flatten()
            .copied()
            .filter(|value| *value <= 100)
            .collect();
        let (percent, conflicting) = match values.len() {
            0 => (None, false),
            1 => (values.first().copied(), false),
            // True wireless earbuds can expose separate live battery nodes for
            // left/right buds (or buds + case) under one container. Report the
            // lowest bud level instead of discarding it as a conflict (#234).
            _ if endpoint.kind == Kind::Headset => (values.first().copied(), false),
            _ => (None, true),
        };
        let device = Device {
            id: endpoint.id.clone(),
            name: endpoint.name,
            kind: endpoint.kind,
            percent,
            conflicting,
            last_known: false,
            active_audio: false,
            charging: false,
            usb: false,
        };
        // A2DP, hands-free and BLE endpoints may describe the same accessory.
        devices
            .entry(endpoint.id)
            .and_modify(|old: &mut Device| {
                if device.name < old.name {
                    old.name.clone_from(&device.name);
                }
            })
            .or_insert(device);
    }
    let mut devices: Vec<_> = devices.into_values().collect();
    devices.sort_by(|a, b| (a.kind, &a.id).cmp(&(b.kind, &b.id)));
    devices.truncate(MAX_DEVICES);
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(id: &str, connected: Option<bool>) -> Endpoint {
        Endpoint {
            id: id.into(),
            name: "Same name".into(),
            kind: Kind::Mouse,
            connected,
        }
    }
    #[test]
    fn only_confirmed_connections_are_shown() {
        assert!(
            assemble(
                vec![endpoint("off", Some(false)), endpoint("unknown", None)],
                BTreeMap::new()
            )
            .is_empty()
        );
    }
    #[test]
    fn zero_missing_and_conflicting_levels_remain_distinct() {
        let rows = assemble(
            vec![
                endpoint("a", Some(true)),
                endpoint("b", Some(true)),
                endpoint("c", Some(true)),
            ],
            BTreeMap::from([
                ("a".into(), BTreeSet::from([0])),
                ("c".into(), BTreeSet::from([20, 80])),
            ]),
        );
        assert_eq!(rows[0].percent, Some(0));
        assert_eq!(rows[1].percent, None);
        assert!(!rows[1].conflicting);
        assert_eq!(rows[2].percent, None);
        assert!(rows[2].conflicting);
    }
    #[test]
    fn headset_with_multiple_bud_levels_reports_lowest_without_conflict() {
        let headset = Endpoint {
            id: "buds".into(),
            name: "Wireless Earbuds".into(),
            kind: Kind::Headset,
            connected: Some(true),
        };
        let rows = assemble(
            vec![headset],
            BTreeMap::from([("buds".into(), BTreeSet::from([78, 84, 100]))]),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].percent, Some(78));
        assert!(!rows[0].conflicting);
    }
    #[test]
    fn identities_not_names_deduplicate_endpoints() {
        let rows = assemble(
            vec![
                endpoint("a", Some(true)),
                endpoint("a", Some(true)),
                endpoint("b", Some(true)),
            ],
            BTreeMap::new(),
        );
        assert_eq!(rows.len(), 2);
    }
    #[test]
    fn source_failure_does_not_reuse_compact_percentages() {
        let mut snapshot = Snapshot {
            state: State::Ready,
            devices: assemble(vec![endpoint("a", Some(true))], BTreeMap::new()),
            paired: None,
            received_at: Some(1),
        };
        assert_eq!(snapshot.compact().into_iter().flatten().count(), 1);
        snapshot.state = State::Unavailable;
        assert!(
            snapshot
                .compact()
                .into_iter()
                .all(|device| device.is_none())
        );
    }
    #[test]
    fn cached_computers_and_phones_are_not_accessories() {
        assert_eq!(Kind::from_categories(&["Communication.Phone".into()]), None);
        assert_eq!(Kind::from_categories(&["Computer.Laptop".into()]), None);
        assert_eq!(
            Kind::from_categories(&["Input.Mouse".into()]),
            Some(Kind::Mouse)
        );
        assert_eq!(
            Kind::from_categories(&["Input.Keyboard".into()]),
            Some(Kind::Keyboard)
        );
        assert_eq!(
            Kind::from_categories(&["Communication.Headset.Wireless".into()]),
            Some(Kind::Headset)
        );
    }

    #[test]
    fn automatic_selection_prefers_active_audio_and_falls_back_on_disconnect() {
        let mut data = Snapshot {
            state: State::Ready,
            ..Default::default()
        };
        data.devices = ["a", "b"]
            .into_iter()
            .map(|id| Device {
                id: id.into(),
                name: "Same headset name".into(),
                kind: Kind::Headset,
                percent: Some(50),
                conflicting: false,
                last_known: false,
                active_audio: id == "b",
                charging: false,
                usb: false,
            })
            .collect();
        assert_eq!(
            data.compact()[1].map(|device| device.id.as_str()),
            Some("b")
        );
        data.devices[1].usb = true;
        data.devices[1].last_known = true;
        assert!(data.valid());
        assert_eq!(
            data.compact()[1].map(|device| device.id.as_str()),
            Some("a")
        );
        data.devices[1].charging = true;
        assert!(
            !data.valid(),
            "a stale USB reading must not claim active charging"
        );
        data.devices[1].charging = false;
        data.devices[1].usb = false;
        assert!(!data.valid(), "only a USB reading may have this marker");
        data.devices.retain(|device| device.id != "b");
        assert_eq!(
            data.compact()[1].map(|device| device.id.as_str()),
            Some("a")
        );
        data.devices.clear();
        assert!(data.compact().into_iter().all(|device| device.is_none()));
    }

    #[test]
    fn protocol_rejects_duplicate_ids_and_invalid_levels() {
        let mut data = Snapshot {
            state: State::Ready,
            devices: assemble(vec![endpoint("a", Some(true))], BTreeMap::new()),
            paired: None,
            received_at: None,
        };
        assert!(data.valid());
        data.devices[0].percent = Some(101);
        assert!(!data.valid());
        data.devices[0].percent = Some(50);
        data.devices.push(data.devices[0].clone());
        assert!(!data.valid());
    }
}
