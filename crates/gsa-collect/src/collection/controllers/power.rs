//! Saved power-policy requests and current sysfs configuration. No policy changes.
use super::*;
use gsa_core::model::FactKind;
use std::collections::BTreeMap;

pub const WRAPPER_REVISION: &str = "f79b237defab24c45c1d49ad570abd9d3dc03609";
pub const WRAPPER_HASH: &str = "51abdbe9dce6b8783981d1058f72b7db29adbf88c466049354ab9be822f5f551";
const SOURCES: &str = "C034 · CPU power-policy controls\nhttps://github.com/FeralInteractive/gamemode/tree/c54d6d4243b0dd0afcb49f2c9836d432da171a2b\nhttps://github.com/CachyOS/CachyOS-Settings/blob/f79b237defab24c45c1d49ad570abd9d3dc03609/usr/bin/game-performance\nhttps://gitlab.freedesktop.org/upower/power-profiles-daemon/-/blob/5b4994c8a91290481bef87a5bae95391d0ec677f/src/ppd-driver-intel-pstate.c\nhttps://gitlab.freedesktop.org/upower/power-profiles-daemon/-/blob/5b4994c8a91290481bef87a5bae95391d0ec677f/src/ppd-driver-amd-pstate.c";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PowerKey {
    DesiredGovernor,
    DefaultGovernor,
    IgpuGovernor,
}
impl PowerKey {
    pub fn name(self) -> &'static str {
        match self {
            Self::DesiredGovernor => "desiredgov",
            Self::DefaultGovernor => "defaultgov",
            Self::IgpuGovernor => "igpu_desiredgov",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Governor {
    Performance,
    Powersave,
    Schedutil,
    Ondemand,
    Conservative,
    Userspace,
}
impl Governor {
    pub fn name(self) -> &'static str {
        match self {
            Self::Performance => "performance",
            Self::Powersave => "powersave",
            Self::Schedutil => "schedutil",
            Self::Ondemand => "ondemand",
            Self::Conservative => "conservative",
            Self::Userspace => "userspace",
        }
    }
    fn parse(value: &str) -> Option<Self> {
        [
            Self::Performance,
            Self::Powersave,
            Self::Schedutil,
            Self::Ondemand,
            Self::Conservative,
            Self::Userspace,
        ]
        .into_iter()
        .find(|v| v.name() == value)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PowerConfig {
    pub source: ConfigSource,
    /// Absent key, explicit empty/unsupported value and a known literal stay distinct.
    pub values: BTreeMap<PowerKey, Option<Governor>>,
    pub issue: Option<CollectionIssue>,
}
pub(super) fn parse_config(bytes: &[u8], source: ConfigSource) -> PowerConfig {
    let mut result = PowerConfig {
        source,
        values: BTreeMap::new(),
        issue: None,
    };
    let parse = || -> Result<BTreeMap<PowerKey, Option<Governor>>, CollectionIssue> {
        let text = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
        // Validate the whole file, but read power values without stripping quotes.
        super::super::tools::ini(bytes)?;
        let mut general = false;
        let mut values = BTreeMap::new();
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                general = line == "[general]";
                continue;
            }
            if !general || line.starts_with(['#', ';']) {
                continue;
            }
            if let Some((key, value)) = line.split_once('=')
                && let Some(key) = [
                    PowerKey::DesiredGovernor,
                    PowerKey::DefaultGovernor,
                    PowerKey::IgpuGovernor,
                ]
                .into_iter()
                .find(|k| k.name() == key.trim())
            {
                values.insert(key, Governor::parse(value.trim()));
            }
        }
        Ok(values)
    };
    match parse() {
        Ok(values) => result.values = values,
        Err(issue) => result.issue = Some(issue),
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CpuDriver {
    IntelPstate,
    AmdPstateEpp,
    AmdPstate,
    AcpiCpufreq,
    Other,
}
impl CpuDriver {
    pub fn name(self) -> &'static str {
        match self {
            Self::IntelPstate => "intel_pstate",
            Self::AmdPstateEpp => "amd-pstate-epp",
            Self::AmdPstate => "amd-pstate",
            Self::AcpiCpufreq => "acpi-cpufreq",
            Self::Other => "other driver",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CpuPolicy {
    pub driver: CpuDriver,
    pub governor: Option<Governor>,
    /// The EPP interface exists; its value is not a performance measurement.
    pub epp_available: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WrapperFile {
    pub sha256: String,
    pub size: u64,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PowerSetup {
    pub gamemode: Vec<PowerConfig>,
    pub game_performance: Option<WrapperFile>,
    pub wrapper_issue: Option<CollectionIssue>,
    pub policies: Vec<CpuPolicy>,
    pub policies_issue: Option<CollectionIssue>,
    /// Live read-only D-Bus ActiveProfile from power-profiles-daemon / tuned-ppd.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ppd_active_profile: Option<String>,
}

#[cfg(feature = "dbus")]
fn sanitize_ppd_profile(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if matches!(trimmed, "power-saver" | "balanced" | "performance") {
        return Some(trimmed.to_owned());
    }
    (!trimmed.is_empty()
        && trimmed.len() <= 32
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
    .then(|| trimmed.to_owned())
}

#[cfg(feature = "dbus")]
fn probe_ppd_active_profile() -> Option<String> {
    let conn = zbus::blocking::connection::Builder::system()
        .ok()?
        .method_timeout(std::time::Duration::from_millis(250))
        .build()
        .ok()?;
    let dbus = zbus::blocking::fdo::DBusProxy::new(&conn).ok()?;
    for (dest, path, iface) in [
        (
            "org.freedesktop.UPower.PowerProfiles",
            "/org/freedesktop/UPower/PowerProfiles",
            "org.freedesktop.UPower.PowerProfiles",
        ),
        (
            "net.hadess.PowerProfiles",
            "/net/hadess/PowerProfiles",
            "net.hadess.PowerProfiles",
        ),
    ] {
        let Ok(bus_name) = dest.try_into() else {
            continue;
        };
        if !dbus.name_has_owner(bus_name).unwrap_or(false) {
            continue;
        }
        let Ok(proxy) = zbus::blocking::Proxy::new(&conn, dest, path, iface) else {
            continue;
        };
        if let Ok(profile) = proxy.get_property::<String>("ActiveProfile")
            && let Some(sanitized) = sanitize_ppd_profile(&profile)
        {
            return Some(sanitized);
        }
    }
    None
}

#[cfg(not(feature = "dbus"))]
fn probe_ppd_active_profile() -> Option<String> {
    None
}

fn policy_value(host: &impl Host, path: &Path) -> Result<Vec<u8>, CollectionIssue> {
    // Sysfs reports a page-sized file even for a short value. Allow metadata up
    // to a 64-KiB page, then enforce the small content bound independently.
    let data = host.read(path, 65_536)?;
    if data.bytes.len() > 128 {
        return Err(CollectionIssue::TooLarge);
    }
    Ok(data.bytes)
}

pub(super) fn collect<H: Host>(c: &mut Collector<'_, H>, paths: &Paths, result: &mut PowerSetup) {
    let path = paths
        .share
        .parent()
        .unwrap_or(Path::new("/usr"))
        .join("bin/game-performance");
    match c.host.read(&path, 16_384) {
        Ok(data) => {
            result.game_performance = Some(WrapperFile {
                sha256: data.hash.clone(),
                size: data.bytes.len() as u64,
            });
            c.observations.push(Observation {
                source: "controllers.game_performance_script".into(),
                method: Method::Configuration,
                kind: FactKind::Included,
                sha256: Some(data.hash),
            });
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => result.wrapper_issue = Some(issue),
    }
    if c.host.is_live_host()
        && paths.sys == Path::new("/sys")
        && paths.proc == Path::new("/proc")
        && paths.etc == Path::new("/etc")
    {
        result.ppd_active_profile = probe_ppd_active_profile();
    }
    let root = paths.sys.join("devices/system/cpu/cpufreq");
    let entries = match c.host.list(&root) {
        Ok(entries) => entries,
        Err(issue) => {
            result.policies_issue = Some(issue);
            return;
        }
    };
    let mut entries: Vec<_> = entries
        .into_iter()
        .filter(|e| {
            e.name.to_str().is_some_and(|n| {
                n.strip_prefix("policy")
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            })
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    if entries.len() > 512 {
        result.policies_issue = Some(CollectionIssue::SelectionLimit);
        return;
    }
    for entry in entries {
        if entry.kind != Kind::Directory {
            result.policies_issue = Some(CollectionIssue::UnsafePath);
            continue;
        }
        let dir = root.join(entry.name);
        let policy = (|| {
            let driver = policy_value(c.host, &dir.join("scaling_driver"))?;
            let governor = policy_value(c.host, &dir.join("scaling_governor"))?;
            let driver = std::str::from_utf8(&driver)
                .map_err(|_| CollectionIssue::UnsupportedFormat)?
                .trim();
            let governor = std::str::from_utf8(&governor)
                .map_err(|_| CollectionIssue::UnsupportedFormat)?
                .trim();
            let epp_available =
                match policy_value(c.host, &dir.join("energy_performance_preference")) {
                    Ok(data) => {
                        let value = std::str::from_utf8(&data)
                            .map_err(|_| CollectionIssue::UnsupportedFormat)?
                            .trim();
                        if !matches!(
                            value,
                            "default"
                                | "performance"
                                | "balance_performance"
                                | "balance_power"
                                | "power"
                        ) && value.parse::<u8>().ok().is_none()
                        {
                            return Err(CollectionIssue::UnsupportedFormat);
                        }
                        true
                    }
                    Err(CollectionIssue::Missing) => false,
                    Err(issue) => return Err(issue),
                };
            Ok(CpuPolicy {
                driver: match driver {
                    "intel_pstate" => CpuDriver::IntelPstate,
                    "amd-pstate-epp" => CpuDriver::AmdPstateEpp,
                    "amd-pstate" => CpuDriver::AmdPstate,
                    "acpi-cpufreq" => CpuDriver::AcpiCpufreq,
                    _ => CpuDriver::Other,
                },
                governor: Governor::parse(governor),
                epp_available,
            })
        })();
        match policy {
            Ok(policy) => result.policies.push(policy),
            Err(issue) => {
                result.policies_issue = Some(issue);
                if matches!(issue, CollectionIssue::Cancelled | CollectionIssue::Limit) {
                    break;
                }
            }
        }
    }
}

pub fn requested(report: &AutomaticReport) -> bool {
    report
        .launch
        .chain
        .wrappers
        .contains(&Wrapper::GamePerformance)
        || matches!(
            report
                .configuration
                .tools
                .get("game_performance.launcher_requested"),
            Some(SettingValue::Boolean(true) | SettingValue::Integer(1))
        )
        || report.launch.goverlay_profiles.iter().any(|p| {
            p.selected.tweaks_enabled
                && p.selected
                    .game_performance
                    .is_some_and(super::super::environment::GoverlayPerformance::present)
        })
}
pub fn governor(controllers: &Controllers, key: PowerKey) -> Option<(Governor, ConfigSource)> {
    let configs = &controllers.power.as_ref()?.gamemode;
    if configs.iter().any(|c| c.issue.is_some())
        || configs
            .iter()
            .map(|c| c.source)
            .collect::<BTreeSet<_>>()
            .len()
            != configs.len()
    {
        return None;
    }
    let selected = configs
        .iter()
        .filter(|c| c.values.contains_key(&key))
        .max_by_key(|c| c.source)?;
    Some((
        selected.values.get(&key).copied().flatten()?,
        selected.source,
    ))
}
pub fn verified_wrapper(power: &PowerSetup) -> bool {
    power.wrapper_issue.is_none()
        && power
            .game_performance
            .as_ref()
            .is_some_and(|f| f.sha256 == WRAPPER_HASH && f.size == 878)
}
pub fn overlap(report: &AutomaticReport) -> Option<Governor> {
    let controllers = report.inspection.controllers.as_ref()?;
    let power = controllers.power.as_ref()?;
    let seen = controllers
        .observed
        .contains(&Controller::PowerProfilesDaemon)
        || controllers
            .name_only
            .contains(&Controller::PowerProfilesDaemon);
    if !requested(report)
        || !seen
        || !verified_wrapper(power)
        || power.policies_issue.is_some()
        || power.policies.is_empty()
        || !power
            .policies
            .iter()
            .all(|p| p.epp_available && p.driver == CpuDriver::IntelPstate)
    {
        return None;
    }
    let (governor, _) = governor(controllers, PowerKey::DesiredGovernor)?;
    (governor == Governor::Performance).then_some(governor)
}
pub fn facts(report: &AutomaticReport) -> Vec<String> {
    let Some(power) = report
        .inspection
        .controllers
        .as_ref()
        .and_then(|c| c.power.as_ref())
    else {
        return vec!["Power-policy configuration was not collected in this capture.".into()];
    };
    let mut facts = vec![format!(
        "game-performance requested: {}. {}",
        requested(report),
        if verified_wrapper(power) {
            "The standard-path wrapper matches the reviewed CachyOS script by full SHA-256 and size."
        } else {
            "The standard-path wrapper does not have a verified source match; this does not prove it is broken."
        }
    )];
    for config in &power.gamemode {
        for (key, value) in &config.values {
            facts.push(format!(
                "{}: {}={}",
                config.source.label(),
                key.name(),
                value.map_or("empty or unsupported literal", Governor::name)
            ));
        }
        if let Some(issue) = config.issue {
            facts.push(format!(
                "{}: {}",
                config.source.label(),
                gsa_core::reports::code(&issue)
            ));
        }
    }
    let drivers: BTreeSet<_> = power.policies.iter().map(|p| p.driver.name()).collect();
    facts.push(format!(
        "CPU scaling drivers: {}. {} policies read. Inventory issue: {}.",
        drivers.into_iter().collect::<Vec<_>>().join(", "),
        power.policies.len(),
        power
            .policies_issue
            .map_or_else(|| "none".into(), |i| gsa_core::reports::code(&i))
    ));
    facts.push("CPU scaling governors and power profiles are different controls. With an active P-state driver, powersave can allow hardware energy/performance preferences; that name alone does not mean the CPU is fixed at low speed or needs changing.".into());
    facts.push("The reviewed GameMode code sets/restores a governor. The reviewed game-performance script requests a performance-profile hold through powerprofilesctl, falling back to tlpctl. It bypasses the hold if performance is unavailable. A wrapper and its backend count as one request. PATH, container visibility, backend identity, enabled drivers, daemon overrides and successful activation remain unverified. No service was started or queried.".into());
    facts.push(SOURCES.into());
    facts
}
pub fn settings(report: &AutomaticReport) -> Vec<SavedSetting> {
    let Some(controllers) = &report.inspection.controllers else {
        return vec![];
    };
    let Some(power) = &controllers.power else {
        return vec![];
    };
    let mut rows = Vec::new();
    for key in [
        PowerKey::DesiredGovernor,
        PowerKey::DefaultGovernor,
        PowerKey::IgpuGovernor,
    ] {
        if !power.gamemode.iter().any(|c| c.values.contains_key(&key)) {
            continue;
        }
        let value = governor(controllers, key);
        rows.push(SavedSetting {
            id: format!("gamemode-{}", key.name()),
            title: "GameMode · CPU power policy",
            option: key.name(),
            value: value.map(|(v, _)| v.name().into()),
            source: value.map_or("GameMode configuration", |(_, s)| s.label()),
            description: match key {
                PowerKey::DesiredGovernor => "Requests this CPU frequency policy when GameMode starts.",
                PowerKey::DefaultGovernor => "Requests this CPU frequency policy when GameMode ends, instead of restoring the previous one.",
                PowerKey::IgpuGovernor => "Alternative CPU policy for GameMode's integrated-GPU power balancing, when that feature is active.",
            },
            note: "Saved configuration · daemon overrides unverified",
            facts: facts(report),
        });
    }
    let governors: BTreeSet<_> = power.policies.iter().filter_map(|p| p.governor).collect();
    if !power.policies.is_empty() {
        rows.push(SavedSetting {
            id: "cpu-scaling-governor".into(),
            title: "CPU · Current frequency policy",
            option: "scaling_governor",
            value: (power.policies_issue.is_none()
                && power.policies.iter().all(|p| p.governor.is_some()))
                .then(|| governors.into_iter().map(Governor::name).collect::<Vec<_>>().join(", ")),
            source: "CPU policy sysfs files",
            description: "Current system policy for CPU frequency selection. A P-state powersave policy is not a fixed low-speed setting.",
            note: "Current system configuration · not a game setting",
            facts: facts(report),
        });
    }
    rows
}
