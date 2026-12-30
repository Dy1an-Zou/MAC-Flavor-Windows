//! Gemini CLI and Antigravity quotas.

use chrono::{DateTime, Utc};
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use super::{Provider, ProviderUsage, Window, auth, home, ready, sign_in, unavailable};

/// Upper bound for one `agy usage --json` invocation so a stalled CLI never
/// blocks the usage worker (a cold CLI start can take ~10-15 s).
const ANTIGRAVITY_CLI_TIMEOUT: Duration = Duration::from_secs(25);

pub(super) fn fetch_gemini(client: &Client, antigravity: bool) -> ProviderUsage {
    // Antigravity and Gemini CLI have distinct accounts and quotas. Query
    // Antigravity through its official CLI rather than falling through to
    // Gemini CLI credentials.
    if antigravity {
        // A failed IDE query must not fall through to another client's account
        // or claim that signing into Gemini CLI would repair Antigravity.
        let mut usage = fetch_antigravity().unwrap_or_else(unavailable);
        usage.antigravity = true;
        return usage;
    }
    let config = env::var_os("GEMINI_CLI_HOME").map(PathBuf::from);
    let home = home();
    let Some(path) = auth::gemini_path(config.as_deref(), home.as_deref()) else {
        return unavailable();
    };
    fetch_gemini_cli_at(
        client,
        &path,
        "https://cloudcode-pa.googleapis.com/v1internal",
    )
}

pub(super) fn fetch_gemini_cli_at(client: &Client, path: &Path, endpoint: &str) -> ProviderUsage {
    let auth = match auth::read_credentials(path, Provider::Gemini) {
        Ok(value) => value,
        Err(state) => {
            return ProviderUsage {
                state,
                ..Default::default()
            };
        }
    };
    let Some(token) = auth
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
    else {
        return sign_in();
    };
    if auth
        .get("expiry_date")
        .and_then(Value::as_i64)
        .is_some_and(|expiry_ms| expiry_ms <= Utc::now().timestamp_millis())
    {
        return sign_in();
    }
    let Ok(response) = client
        .post(format!("{endpoint}:loadCodeAssist"))
        .bearer_auth(token)
        .header("Content-Type", "application/json")
        .body(r#"{"metadata":{"ideType":"GEMINI_CLI","pluginType":"GEMINI"}}"#)
        .send()
    else {
        return unavailable();
    };
    let project = match auth::response_json(response, Provider::Gemini) {
        Ok(value) => value,
        Err(state) => {
            return ProviderUsage {
                state,
                ..Default::default()
            };
        }
    };
    let body = project
        .get("cloudaicompanionProject")
        .and_then(Value::as_str)
        .map_or_else(
            || "{}".to_owned(),
            |project| serde_json::json!({"project": project}).to_string(),
        );
    let Ok(response) = client
        .post(format!("{endpoint}:retrieveUserQuota"))
        .bearer_auth(token)
        .header("Content-Type", "application/json")
        .body(body)
        .send()
    else {
        return unavailable();
    };
    let value = match auth::response_json(response, Provider::Gemini) {
        Ok(value) => value,
        Err(state) => {
            return ProviderUsage {
                state,
                ..Default::default()
            };
        }
    };
    let windows = parse_gemini(&value);
    if windows.is_empty() {
        unavailable()
    } else {
        ready(windows)
    }
}

pub(super) fn agy_executable(
    path_var: Option<&OsStr>,
    local_app_data: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(paths) = path_var {
        for dir in env::split_paths(paths) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let candidate = dir.join("agy.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Some(local) = local_app_data.filter(|path| path.is_absolute()) {
        for relative in ["agy\\bin\\agy.exe", "Programs\\antigravity\\bin\\agy.exe"] {
            let candidate = local.join(relative);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn fetch_antigravity() -> Option<ProviderUsage> {
    // Desktop and agy can have separate sessions. Installing a signed-out CLI
    // must not hide the quota from a running desktop session.
    fetch_antigravity_with(
        fetch_antigravity_daemon(),
        installed_agy,
        super::process::output,
    )
}

fn installed_agy() -> Option<PathBuf> {
    let path_var = env::var_os("PATH");
    let local_app_data = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    agy_executable(path_var.as_deref(), local_app_data.as_deref())
}

fn fetch_antigravity_with(
    desktop: Option<ProviderUsage>,
    executable: impl FnOnce() -> Option<PathBuf>,
    run: impl FnOnce(&mut Command, Duration) -> anyhow::Result<Vec<u8>>,
) -> Option<ProviderUsage> {
    if desktop.is_some() {
        return desktop;
    }
    // agy's detached updater can open a terminal even when agy itself is
    // hidden. Opt out only for this quota read, leaving interactive agy alone.
    let mut command = Command::new(executable()?);
    command
        .args(["usage", "--json"])
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
    let stdout = run(&mut command, ANTIGRAVITY_CLI_TIMEOUT).ok()?;
    let value: Value = serde_json::from_slice(&stdout).ok()?;
    let windows = parse_antigravity(&value);
    (!windows.is_empty()).then(|| ready(windows))
}

fn desktop_server(image: &Path) -> bool {
    image.file_name().is_some_and(|name| {
        [
            "language_server.exe",
            "language_server_windows_x64.exe",
            "language_server_windows_arm64.exe",
        ]
        .iter()
        .any(|exe| name.eq_ignore_ascii_case(OsStr::new(exe)))
    })
}

fn fetch_antigravity_daemon() -> Option<ProviderUsage> {
    let daemon = home()?.join(".gemini/antigravity/daemon");
    let mut files = fs::read_dir(daemon)
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with("hub_") && name.ends_with(".json"))
        })
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect::<Vec<_>>();
    files.sort_unstable_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    let client = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(700))
        .danger_accept_invalid_certs(true)
        .build()
        .ok()?;
    for (_, path) in files.into_iter().take(8) {
        let Ok(contents) = fs::read(path) else {
            continue;
        };
        let Ok(info) = serde_json::from_slice::<Value>(&contents) else {
            continue;
        };
        // Old hub files outlive the desktop process. Skip stale entries
        // before sending any credentials to a local port.
        let server = info
            .get("pid")
            .and_then(Value::as_u64)
            .and_then(|pid| u32::try_from(pid).ok())
            .and_then(muelle_shell::tracker::process_image);
        if !server.is_some_and(|image| desktop_server(Path::new(&image))) {
            continue;
        }
        let Some(token) = info.get("csrfToken").and_then(Value::as_str) else {
            continue;
        };
        if token.is_empty() || token.len() > 512 {
            continue;
        }
        for (scheme, port) in [
            ("https", info.get("httpsPort").and_then(Value::as_u64)),
            ("http", info.get("httpPort").and_then(Value::as_u64)),
        ] {
            let Some(port) = port.filter(|port| (1..=65535).contains(port)) else {
                continue;
            };
            for method in [
                "RetrieveUserQuotaSummary",
                "GetUserStatus",
                "GetCommandModelConfigs",
            ] {
                let endpoint = format!(
                    "{scheme}://127.0.0.1:{port}/exa.language_server_pb.LanguageServerService/{method}"
                );
                let Ok(response) = client
                    .post(endpoint)
                    .header("X-Codeium-Csrf-Token", token)
                    .header("Connect-Protocol-Version", "1")
                    .header("Content-Type", "application/json")
                    .body(r#"{"metadata":{"ideName":"antigravity","extensionName":"antigravity","locale":"en","ideVersion":"unknown"}}"#)
                    .send()
                else {
                    continue;
                };
                let Ok(body) = response.error_for_status().and_then(|value| value.text()) else {
                    continue;
                };
                let Ok(value) = serde_json::from_str::<Value>(&body) else {
                    continue;
                };
                let windows = if method == "RetrieveUserQuotaSummary" {
                    parse_antigravity(&value)
                } else {
                    parse_antigravity_legacy(&value)
                };
                if !windows.is_empty() {
                    return Some(ready(windows));
                }
            }
        }
    }
    None
}

pub(super) fn parse_antigravity(value: &Value) -> Vec<Window> {
    if value
        .get("status")
        .and_then(Value::as_str)
        .is_some_and(|status| !status.eq_ignore_ascii_case("SUCCESS"))
    {
        return Vec::new();
    }
    let groups = value
        .pointer("/command/data/groups")
        .or_else(|| value.pointer("/response/groups"))
        .or_else(|| value.get("groups"))
        .and_then(Value::as_array);
    let Some(groups) = groups else {
        return Vec::new();
    };
    let mut windows = Vec::new();
    for group in groups {
        let name = group
            .get("name")
            .or_else(|| group.get("displayName"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if !name.to_ascii_lowercase().contains("gemini") {
            continue;
        }
        let Some(buckets) = group.get("buckets").and_then(Value::as_array) else {
            continue;
        };
        for bucket in buckets {
            let id = bucket
                .get("id")
                .or_else(|| bucket.get("bucketId"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let cadence = bucket.get("window").and_then(Value::as_str).unwrap_or(id);
            let minutes = match cadence.to_ascii_lowercase().as_str() {
                "5h" | "gemini-5h" => 300,
                "weekly" | "week" | "7d" | "gemini-weekly" => 10_080,
                _ => continue,
            };
            let fraction = bucket
                .get("remaining_fraction")
                .or_else(|| bucket.pointer("/remaining/remainingFraction"))
                .or_else(|| bucket.get("remainingFraction"))
                .and_then(Value::as_f64);
            let Some(fraction) =
                fraction.filter(|value| value.is_finite() && (0.0..=1.0).contains(value))
            else {
                continue;
            };
            let resets_at = bucket
                .get("reset_time")
                .or_else(|| bucket.pointer("/remaining/resetTime"))
                .or_else(|| bucket.get("resetTime"))
                .and_then(Value::as_str)
                .and_then(|time| DateTime::parse_from_rfc3339(time).ok())
                .map(|time| time.with_timezone(&Utc));
            windows.push(Window {
                label: None,
                minutes,
                used_percent: ((1.0 - fraction) * 100.0).round() as u8,
                resets_at,
            });
        }
    }
    windows.sort_unstable_by_key(|window| window.minutes);
    windows
}

pub(super) fn parse_antigravity_legacy(value: &Value) -> Vec<Window> {
    let configs = value
        .pointer("/userStatus/cascadeModelConfigData/clientModelConfigs")
        .or_else(|| value.get("clientModelConfigs"))
        .and_then(Value::as_array);
    let Some(configs) = configs else {
        return Vec::new();
    };
    ["Pro", "Flash"]
        .into_iter()
        .filter_map(|family| {
            let (_, model) = configs
                .iter()
                .filter(|model| {
                    let label = model
                        .get("label")
                        .or_else(|| model.get("displayName"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    label.contains("gemini")
                        && label.contains(&family.to_ascii_lowercase())
                        && !label.contains("lite")
                        && !label.contains("image")
                })
                .filter_map(|model| {
                    let fraction = model.pointer("/quotaInfo/remainingFraction")?.as_f64()?;
                    (fraction.is_finite() && (0.0..=1.0).contains(&fraction))
                        .then_some((fraction, model))
                })
                .min_by(|left, right| left.0.total_cmp(&right.0))?;
            let fraction = model.pointer("/quotaInfo/remainingFraction")?.as_f64()?;
            let resets_at = model
                .pointer("/quotaInfo/resetTime")
                .and_then(Value::as_str)
                .and_then(|time| DateTime::parse_from_rfc3339(time).ok())
                .map(|time| time.with_timezone(&Utc));
            Some(Window {
                label: Some(family.to_owned()),
                minutes: 0,
                used_percent: ((1.0 - fraction) * 100.0).round() as u8,
                resets_at,
            })
        })
        .collect()
}

pub(super) fn parse_gemini(value: &Value) -> Vec<Window> {
    let Some(buckets) = value.get("buckets").and_then(Value::as_array) else {
        return Vec::new();
    };
    ["Pro", "Flash"]
        .into_iter()
        .filter_map(|family| {
            let bucket = buckets
                .iter()
                .filter(|bucket| {
                    bucket
                        .get("modelId")
                        .and_then(Value::as_str)
                        .is_some_and(|model| {
                            let model = model.to_ascii_lowercase();
                            if family == "Pro" {
                                model.contains("pro")
                            } else {
                                model.contains("flash") && !model.contains("flash-lite")
                            }
                        })
                })
                .filter_map(|bucket| {
                    let remaining = bucket.get("remainingFraction")?.as_f64()?;
                    (remaining.is_finite() && (0.0..=1.0).contains(&remaining))
                        .then_some((remaining, bucket))
                })
                .min_by(|left, right| left.0.total_cmp(&right.0))?;
            let resets_at = bucket
                .1
                .get("resetTime")
                .and_then(Value::as_str)
                .and_then(|time| DateTime::parse_from_rfc3339(time).ok())
                .map(|time| time.with_timezone(&Utc));
            Some(Window {
                label: Some(family.to_owned()),
                minutes: 0,
                used_percent: ((1.0 - bucket.0) * 100.0).round() as u8,
                resets_at,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::State;

    #[test]
    fn antigravity_accepts_desktop_server_names_but_not_unrelated_processes() {
        assert!(desktop_server(Path::new(
            r"C:\Antigravity\bin\language_server.exe"
        )));
        assert!(desktop_server(Path::new("language_server_windows_x64.EXE")));
        assert!(!desktop_server(Path::new("language_server.exe.old")));
        assert!(!desktop_server(Path::new("agy.exe")));
    }

    #[test]
    fn antigravity_desktop_quota_skips_cli_discovery_and_launch() {
        let desktop = ready(parse_antigravity(&serde_json::json!({
            "groups": [{"name":"Gemini","buckets":[{"window":"5h","remainingFraction":0.6}]}]
        })));
        let result = fetch_antigravity_with(
            Some(desktop.clone()),
            || panic!("unexpected agy lookup"),
            |_, _| panic!("unexpected agy launch"),
        );
        assert!(result == Some(desktop));
    }

    #[test]
    fn antigravity_fallback_runs_a_scoped_read_only_quota_command() -> anyhow::Result<()> {
        let path = Path::new(r"C:\Program Files\agy\bin\agy.exe");
        let usage = fetch_antigravity_with(
            None,
            || Some(path.to_owned()),
            |command, timeout| {
                assert_eq!(command.get_program(), path.as_os_str());
                assert!(command.get_args().eq(["usage", "--json"].map(OsStr::new)));
                assert!(command.get_envs().any(|(key, value)| {
                    key == "AGY_CLI_DISABLE_AUTO_UPDATE" && value == Some(OsStr::new("true"))
                }));
                assert_eq!(timeout, Duration::from_secs(25));
                Ok(br#"{"command":{"data":{"groups":[{"name":"Gemini","buckets":[{"window":"5h","remaining_fraction":0.8}]}]}}}"#.to_vec())
            },
        )
        .ok_or_else(|| anyhow::anyhow!("missing CLI measurement"))?;
        assert!(usage.state == State::Ready);
        let window = usage
            .main_window()
            .ok_or_else(|| anyhow::anyhow!("missing main window"))?;
        assert_eq!((window.minutes, window.used_percent), (300, 20));
        Ok(())
    }
}
