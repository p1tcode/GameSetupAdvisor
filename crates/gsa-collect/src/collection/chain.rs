//! Literal launch-chain projection. No shell evaluation, PATH lookup or execution.
use super::{
    adapters::{self, Collector, Configuration},
    io::Host,
    model::*,
};
use gsa_core::{
    launch,
    model::{Diagnostic, SettingValue},
};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
enum GsaRunMode {
    Auto,
    GlobalOnly,
    Explicit(String),
}

enum Step {
    Environment(Vec<String>),
    Wrapper(Wrapper, Option<PathBuf>),
    StandardWrapper,
    UnknownWrapper,
    Gamescope(GamescopeInvocation, Option<PathBuf>),
    Goverlay(PathBuf, bool),
    Fgmod(PathBuf, bool, FgmodInvocation),
    GsaRun {
        path: Option<PathBuf>,
        explicit: bool,
        via_flatpak: bool,
        mode: GsaRunMode,
    },
}

const KNOWN_SYSTEM_BIN_PREFIXES: &[&str] = &[
    "/usr/bin/",
    "/usr/local/bin/",
    "/var/usrlocal/bin/",
    "/app/bin/",
    "/var/lib/flatpak/exports/bin/",
    "/snap/bin/",
    "/run/current-system/sw/bin/",
    "/home/linuxbrew/.linuxbrew/bin/",
];

const STANDARD_WRAPPERS: &[&str] = &[
    "prime-run",
    "switcherooctl",
    "obs-gamecapture",
    "taskset",
    "nice",
    "ionice",
    "chrt",
    "numactl",
    "umu-run",
    "lsfg-vk",
    "vkbasalt",
    "systemd-inhibit",
];

fn normalize_known_command(word: &str) -> &str {
    for prefix in KNOWN_SYSTEM_BIN_PREFIXES {
        if let Some(rest) = word.strip_prefix(prefix)
            && (matches!(
                rest,
                "env"
                    | "flatpak"
                    | "flatpak-spawn"
                    | "gamemoderun"
                    | "mangohud"
                    | "gamescope"
                    | "dlss-swapper"
                    | "game-performance"
            ) || STANDARD_WRAPPERS.contains(&rest))
        {
            return rest;
        }
    }
    if word.starts_with('/')
        && let Some(base) = Path::new(word).file_name().and_then(|n| n.to_str())
        && STANDARD_WRAPPERS.contains(&base)
    {
        return base;
    }
    word
}

fn consume_standard_wrapper_args(command: &str, words: &[launch::Token], at: &mut usize) {
    match command {
        "prime-run" | "obs-gamecapture" | "umu-run" | "lsfg-vk" | "vkbasalt" => {}
        "switcherooctl" => {
            if words
                .get(*at)
                .is_some_and(|t| t.plain && t.text == "launch")
            {
                *at += 1;
                while let Some(tok) = words.get(*at) {
                    if !tok.plain {
                        break;
                    }
                    if tok.text == "--" {
                        *at += 1;
                        break;
                    }
                    if matches!(tok.text.as_str(), "-g" | "--gpu") {
                        *at += 1;
                        if words.get(*at).is_some_and(|v| v.text != "%command%") {
                            *at += 1;
                        }
                    } else if tok.text.starts_with("--gpu=") {
                        *at += 1;
                    } else {
                        break;
                    }
                }
            }
        }
        "taskset" | "nice" | "ionice" | "chrt" | "numactl" | "systemd-inhibit" => {
            while let Some(tok) = words.get(*at) {
                if !tok.plain || tok.text == "%command%" {
                    break;
                }
                if tok.text == "--" {
                    *at += 1;
                    break;
                }
                let t = tok.text.as_str();
                if t.starts_with('-') {
                    *at += 1;
                    let takes_value = matches!(
                        (command, t),
                        ("taskset", "-c" | "--cpu-list")
                            | ("nice", "-n" | "--adjustment")
                            | ("ionice", "-c" | "--class" | "-n" | "--classdata")
                            | ("chrt", "-p" | "--pid")
                            | (
                                "numactl",
                                "-N" | "--cpunodebind"
                                    | "-C"
                                    | "--physcpubind"
                                    | "-m"
                                    | "--membind"
                                    | "-i"
                                    | "--interleave"
                                    | "-p"
                                    | "--preferred"
                            )
                            | ("systemd-inhibit", "--what" | "--who" | "--why" | "--mode")
                    );
                    if takes_value && words.get(*at).is_some_and(|v| v.text != "%command%") {
                        *at += 1;
                    }
                } else if command == "taskset"
                    && !t.contains('=')
                    && words
                        .get(*at + 1)
                        .is_some_and(|next| next.text != "%command%")
                    && t.bytes()
                        .all(|b| b.is_ascii_hexdigit() || b == b',' || b == b'-' || b == b'x')
                {
                    // Positional mask or CPU list before wrapped command
                    *at += 1;
                } else if command == "chrt"
                    && t.bytes().all(|b| b.is_ascii_digit())
                    && words
                        .get(*at + 1)
                        .is_some_and(|next| next.text != "%command%")
                {
                    // Positional priority before wrapped command
                    *at += 1;
                } else {
                    break;
                }
            }
        }
        _ => {}
    }
}

fn is_gsa_run_command(word: &str) -> Option<(Option<PathBuf>, bool)> {
    if word == "gsa-run" {
        return Some((None, false));
    }
    if word.starts_with('/') {
        let path = PathBuf::from(word);
        if gsa_storage::physical_syntax(&path)
            && path.file_name().and_then(|n| n.to_str()) == Some("gsa-run")
        {
            return Some((Some(path), true));
        }
    }
    None
}

fn consume_flatpak_spawn_args(words: &[launch::Token], at: &mut usize) -> bool {
    let mut cursor = *at;
    let mut host_seen = false;
    while let Some(tok) = words.get(cursor) {
        if !tok.plain || tok.text == "%command%" {
            break;
        }
        let text = tok.text.as_str();
        if text == "--" {
            cursor += 1;
            break;
        }
        if text == "--host" {
            host_seen = true;
            cursor += 1;
        } else if matches!(
            text,
            "--watch-bus" | "--sandbox" | "--no-network" | "--clear-env" | "--latest-version"
        ) || text.starts_with("--env=")
            || text.starts_with("--directory=")
            || text.starts_with("--forward-fd=")
            || text.starts_with("--sandbox-flag=")
        {
            cursor += 1;
        } else if matches!(text, "--env" | "--directory" | "--forward-fd") {
            if words
                .get(cursor + 1)
                .is_some_and(|v| v.plain && v.text != "%command%")
            {
                cursor += 2;
            } else {
                return false;
            }
        } else if text.starts_with('-') {
            return false;
        } else {
            break;
        }
    }
    if host_seen {
        *at = cursor;
        true
    } else {
        false
    }
}

fn is_safe_flatpak_run_flag_with_inline_value(text: &str) -> bool {
    text.starts_with("--branch=")
        || text.starts_with("--arch=")
        || text.starts_with("--commit=")
        || text.starts_with("--filesystem=")
        || text.starts_with("--nofilesystem=")
        || text.starts_with("--env=")
        || text.starts_with("--talk-name=")
        || text.starts_with("--own-name=")
        || text.starts_with("--share=")
        || text.starts_with("--unshare=")
        || text.starts_with("--socket=")
        || text.starts_with("--nosocket=")
        || text.starts_with("--device=")
        || text.starts_with("--nodevice=")
        || matches!(
            text,
            "--user" | "--system" | "--devel" | "--file-forwarding"
        )
}

fn is_safe_flatpak_run_two_arg_flag(text: &str) -> bool {
    matches!(
        text,
        "--branch" | "--arch" | "--commit" | "--filesystem" | "--env" | "--talk-name"
    )
}

fn consume_flatpak_gsa_run_bridge(words: &[launch::Token], at: &mut usize) -> bool {
    let Some(sub) = words.get(*at) else {
        return false;
    };
    if !sub.plain || sub.text != "run" {
        return false;
    }
    let mut cursor = *at + 1;
    let mut has_command = false;
    let mut app_id_seen = false;
    while let Some(tok) = words.get(cursor) {
        if !tok.plain || tok.text == "%command%" || tok.text == "--" {
            break;
        }
        let text = tok.text.as_str();
        if text == "--command=gsa-run" {
            has_command = true;
            cursor += 1;
        } else if text == "--command" {
            if words
                .get(cursor + 1)
                .is_some_and(|v| v.plain && v.text == "gsa-run")
            {
                has_command = true;
                cursor += 2;
            } else {
                return false;
            }
        } else if is_safe_flatpak_run_flag_with_inline_value(text) {
            cursor += 1;
        } else if is_safe_flatpak_run_two_arg_flag(text) {
            if words
                .get(cursor + 1)
                .is_some_and(|v| v.plain && v.text != "%command%" && v.text != "--")
            {
                cursor += 2;
            } else {
                return false;
            }
        } else if text.starts_with('-') {
            return false;
        } else if text.contains('.')
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        {
            app_id_seen = true;
            cursor += 1;
            break;
        } else {
            return false;
        }
    }
    if has_command && app_id_seen {
        *at = cursor;
        true
    } else {
        false
    }
}

fn parse_gsa_run_args(words: &[launch::Token], at: &mut usize) -> Option<GsaRunMode> {
    let mut profile_id: Option<String> = None;
    let mut global_only = false;
    while *at < words.len() {
        let token = &words[*at];
        let text = token.text.as_str();
        if !token.plain {
            return None;
        }
        match text {
            "--" => {
                *at += 1;
                break;
            }
            "--strict" => {
                *at += 1;
            }
            "--global-only" => {
                if global_only || profile_id.is_some() {
                    return None;
                }
                global_only = true;
                *at += 1;
            }
            "--game" => {
                if global_only || profile_id.is_some() {
                    return None;
                }
                let next = words.get(*at + 1)?;
                if gsa_launch::launch_profile::validate_profile_id(&next.text).is_err() {
                    return None;
                }
                profile_id = Some(next.text.clone());
                *at += 2;
            }
            other if other.starts_with("--game=") => {
                if global_only || profile_id.is_some() {
                    return None;
                }
                let value = &other["--game=".len()..];
                if gsa_launch::launch_profile::validate_profile_id(value).is_err() {
                    return None;
                }
                profile_id = Some(value.to_owned());
                *at += 1;
            }
            other if other.starts_with('-') => return None,
            _ => break,
        }
    }
    Some(match (profile_id, global_only) {
        (Some(id), false) => GsaRunMode::Explicit(id),
        (None, true) => GsaRunMode::GlobalOnly,
        (None, false) => GsaRunMode::Auto,
        (Some(_), true) => return None,
    })
}

struct ParsedChain {
    steps: Vec<Step>,
    trailing_args: Vec<String>,
    omitted_trailing_args: bool,
    umu_requested: bool,
}

impl SteamWrapperArgument {
    #[doc(hidden)]
    pub fn parse(text: &str) -> Option<Self> {
        // Match the whole saved field. Quotes, paths, game arguments and shell
        // syntax can change the meaning and must never be reconstructed for an edit.
        let words: Vec<_> = text
            .split([' ', '\t'])
            .filter(|w| !w.is_empty())
            .take(4)
            .collect();
        let (after_game_command, tool) = match words.as_slice() {
            ["%command%", tail @ ..] => (true, tail),
            other => (false, other),
        };
        let spelling = match tool {
            ["gamemoderun"] => SteamWrapperSpelling::Gamemoderun,
            ["mangohud"] => SteamWrapperSpelling::Mangohud,
            ["gamescope"] => SteamWrapperSpelling::Gamescope,
            ["gamescope", "--"] => SteamWrapperSpelling::GamescopeWithSeparator,
            _ => return None,
        };
        Some(Self {
            spelling,
            after_game_command,
        })
    }

    #[doc(hidden)]
    pub fn wrapper(self) -> Wrapper {
        match self.spelling {
            SteamWrapperSpelling::Gamemoderun => Wrapper::Gamemode,
            SteamWrapperSpelling::Mangohud => Wrapper::Mangohud,
            SteamWrapperSpelling::Gamescope | SteamWrapperSpelling::GamescopeWithSeparator => {
                Wrapper::Gamescope
            }
        }
    }

    #[doc(hidden)]
    pub fn saved_line(self) -> String {
        let tool = if self.spelling == SteamWrapperSpelling::GamescopeWithSeparator {
            "gamescope --"
        } else {
            super::wrappers::name(self.wrapper())
        };
        if self.after_game_command {
            format!("%command% {tool}")
        } else {
            tool.into()
        }
    }

    #[doc(hidden)]
    pub fn corrected_line(self) -> &'static str {
        match self.spelling {
            SteamWrapperSpelling::Gamemoderun => "gamemoderun %command%",
            SteamWrapperSpelling::Mangohud => "mangohud %command%",
            SteamWrapperSpelling::Gamescope | SteamWrapperSpelling::GamescopeWithSeparator => {
                "gamescope -- %command%"
            }
        }
    }
}
fn wrapper_file<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    wrapper: Wrapper,
    explicit: bool,
    path: &Path,
) {
    use super::wrappers::WrapperLocation;
    super::wrappers::collect(
        c,
        config,
        wrapper,
        if explicit {
            WrapperLocation::ExplicitPath
        } else {
            WrapperLocation::HostCandidate
        },
        path,
    );
}
fn custom_wrapper_file<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    wrapper: Wrapper,
    explicit: bool,
    path: &Path,
) {
    use super::wrappers::WrapperLocation;
    super::wrappers::collect(
        c,
        config,
        wrapper,
        if explicit {
            WrapperLocation::ExplicitPath
        } else {
            WrapperLocation::GameDirectoryCandidate
        },
        path,
    );
}
pub fn safe_trailing_arg(word: &str, plain: bool) -> bool {
    plain
        && !word.is_empty()
        && word.len() <= 64
        && !word
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || "/\\@$<>\"'`;|&*?~#()[]{}".contains(c))
}

fn parse(text: &str, game_root: &Path) -> Option<ParsedChain> {
    if text.len() > launch::MAX_INPUT {
        return None;
    }
    if text.trim().is_empty() {
        return Some(ParsedChain {
            steps: Vec::new(),
            trailing_args: Vec::new(),
            omitted_trailing_args: false,
            umu_requested: false,
        });
    }
    let words = launch::tokens_detail(text)?;
    // Steam appends options without %command% as game arguments. Even text
    // shaped like an assignment is not an environment override in that form.
    if !text.contains("%command%") {
        return Some(ParsedChain {
            steps: Vec::new(),
            trailing_args: Vec::new(),
            omitted_trailing_args: false,
            umu_requested: false,
        });
    }
    parse_words(&words, game_root)
}
fn parse_words(words: &[launch::Token], game_root: &Path) -> Option<ParsedChain> {
    if words.iter().filter(|t| t.text == "%command%").count() != 1 {
        return None;
    }
    let mut at = 0;
    let mut steps = Vec::new();
    let mut assignments_allowed = true;
    let mut umu_requested = false;
    while at < words.len() {
        if steps.len() > 64 {
            return None;
        }
        let token = &words[at];
        let word = &token.text;
        if word == "%command%" {
            if !token.plain {
                return None;
            }
            // Remaining tokens are literal game arguments, not shell assignments.
            let mut trailing_args = Vec::new();
            let mut omitted_trailing_args = false;
            for arg in &words[at + 1..] {
                if trailing_args.len() >= 32 || !safe_trailing_arg(&arg.text, arg.plain) {
                    omitted_trailing_args = true;
                } else {
                    trailing_args.push(arg.text.clone());
                }
            }
            return Some(ParsedChain {
                steps,
                trailing_args,
                omitted_trailing_args,
                umu_requested,
            });
        }
        if token.unquoted_name && word.contains('=') {
            let (key, _) = word.split_once('=')?;
            let valid_ident = !key.is_empty()
                && !key.as_bytes()[0].is_ascii_digit()
                && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
            if !valid_ident {
                return None;
            }
            if assignments_allowed {
                steps.push(Step::Environment(vec![word.clone()]));
                at += 1;
                continue;
            }
            return None;
        }
        let command = normalize_known_command(word.as_str());
        assignments_allowed = false;
        let explicit = word.starts_with('/');
        let explicit_path = explicit.then(|| PathBuf::from(word));
        at += 1;
        match command {
            "env" => {
                steps.push(Step::Wrapper(Wrapper::Env, explicit_path));
                assignments_allowed = true;
                if words.get(at).is_some_and(|t| t.plain && t.text == "--") {
                    at += 1;
                }
            }
            "gamemoderun" => steps.push(Step::Wrapper(Wrapper::Gamemode, explicit_path)),
            "dlss-swapper" => steps.push(Step::Wrapper(Wrapper::DlssSwapper, explicit_path)),
            "game-performance" => {
                steps.push(Step::Wrapper(Wrapper::GamePerformance, explicit_path))
            }
            "mangohud" => {
                steps.push(Step::Wrapper(Wrapper::Mangohud, explicit_path));
                if words
                    .get(at)
                    .is_some_and(|t| t.plain && t.text == "--dlsym")
                {
                    at += 1;
                }
            }
            cmd if STANDARD_WRAPPERS.contains(&cmd) => {
                if cmd == "umu-run" {
                    umu_requested = true;
                }
                consume_standard_wrapper_args(cmd, words, &mut at);
                steps.push(Step::StandardWrapper);
            }
            "gamescope" => {
                steps.push(Step::Gamescope(
                    super::gamescope::parse(words, &mut at)?,
                    explicit_path,
                ));
            }
            "flatpak-spawn" if consume_flatpak_spawn_args(words, &mut at) => {
                steps.push(Step::StandardWrapper);
            }
            "flatpak" if consume_flatpak_gsa_run_bridge(words, &mut at) => {
                let mode = parse_gsa_run_args(words, &mut at)?;
                steps.push(Step::GsaRun {
                    path: None,
                    explicit: false,
                    via_flatpak: true,
                    mode,
                });
            }
            _ if is_gsa_run_command(word).is_some() => {
                let (path, explicit) = is_gsa_run_command(word)?;
                let mode = parse_gsa_run_args(words, &mut at)?;
                steps.push(Step::GsaRun {
                    path,
                    explicit,
                    via_flatpak: false,
                    mode,
                });
            }
            _ => {
                let invocation_kind = if explicit {
                    FgmodInvocation::ExplicitPathRedacted
                } else if word.starts_with("./") {
                    FgmodInvocation::LocalRelative
                } else {
                    FgmodInvocation::Bare
                };
                let path = if let Some(relative) = word.strip_prefix("./") {
                    game_root.join(relative)
                } else {
                    PathBuf::from(word)
                };
                if gsa_storage::physical_syntax(&path)
                    && matches!(
                        path.file_name().and_then(|n| n.to_str()),
                        Some("bgmod" | "fgmod")
                    )
                {
                    let step = match path.file_name()?.to_str()? {
                        "bgmod" => Step::Goverlay(path, explicit),
                        "fgmod" => Step::Fgmod(path, explicit, invocation_kind),
                        _ => unreachable!(),
                    };
                    steps.push(step);
                    if words.get(at).is_some_and(|t| t.plain && t.text == "--") {
                        at += 1;
                    }
                } else if token.plain {
                    steps.push(Step::UnknownWrapper);
                } else {
                    return None;
                }
            }
        }
        if steps.len() > 64 {
            return None;
        }
    }
    None
}

// Diagnose one misplaced group only when the rest of the literal chain is known.
// The candidate is never used as a resolved environment or executed.
fn misplaced_environment_words(
    words: &[launch::Token],
    root: &Path,
) -> Option<(Vec<String>, Vec<Step>)> {
    let end = words
        .iter()
        .position(|t| t.text == "%command%" && t.plain)?;
    for index in 1..end {
        if !words[index].unquoted_name || !words[index].text.contains('=') {
            continue;
        }
        let mut repaired = words.to_vec();
        repaired.insert(
            index,
            launch::Token {
                text: "env".into(),
                unquoted_name: true,
                plain: true,
            },
        );
        if let Some(parsed) = parse_words(&repaired, root)
            && !parsed
                .steps
                .iter()
                .any(|s| matches!(s, Step::UnknownWrapper))
        {
            return Some((
                words[index..end]
                    .iter()
                    .take_while(|t| t.unquoted_name && t.text.contains('='))
                    .map(|t| t.text.clone())
                    .collect(),
                parsed.steps,
            ));
        }
    }
    None
}

pub(crate) fn misplaced_key(key: gsa_core::model::EnvironmentKey) -> &'static str {
    use gsa_core::model::EnvironmentKey::*;
    match key {
        UseWined3d => "launch.misplaced.PROTON_USE_WINED3D",
        Vkd3dLowLatency => "launch.misplaced.PROTON_VKD3D_LOWLATENCY",
        LowLatencyOffset => "launch.misplaced.VKD3D_LOW_LATENCY_OFFSET",
        CompatConfig => "launch.misplaced.STEAM_COMPAT_CONFIG",
    }
}

#[doc(hidden)]
pub const ASSIGNMENT_ISSUE: &str = "launch.assignment_after_wrapper";
pub const ASSIGNMENT_REASON: &str = "The assignment appears after a wrapper. GSA cannot resolve this command. Steam accepts environment assignments before the command or first wrapper; env is not required for that form.";
pub const ASSIGNMENT_FIX: &str = "For a Steam launch-option assignment, use NAME=value wrapper %command%, keeping your actual variable, value, wrapper path and other options. If GOverlay already saves this setting, use its generated launch line and remove the duplicate assignment instead. GOverlay's saved values can override assignments placed before bgmod; reassess to check the collected value.";

/// Recognized declarations in invalid syntax, never an effective environment.
pub fn launch_assignment_issue(report: &AutomaticReport) -> Option<Vec<String>> {
    if report.launch.chain.status != ChainStatus::Unsupported
        || !report
            .launch
            .facts
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax)
        || !report.evidence.coverage.iter().any(|gap| {
            gap.source == ASSIGNMENT_ISSUE && gap.issue == CollectionIssue::UnsupportedChain
        })
    {
        return None;
    }
    use gsa_core::model::EnvironmentKey;
    let mut assignments: std::collections::BTreeSet<String> = [
        EnvironmentKey::UseWined3d,
        EnvironmentKey::Vkd3dLowLatency,
        EnvironmentKey::LowLatencyOffset,
        EnvironmentKey::CompatConfig,
    ]
    .into_iter()
    .filter_map(|key| {
        let value = report.configuration.tools.get(misplaced_key(key))?;
        let name = misplaced_key(key).strip_prefix("launch.misplaced.")?;
        let literal = match (key, value) {
            (
                EnvironmentKey::UseWined3d | EnvironmentKey::Vkd3dLowLatency,
                SettingValue::Boolean(on),
            ) => u8::from(*on).to_string(),
            (EnvironmentKey::LowLatencyOffset, SettingValue::Integer(offset)) => offset.to_string(),
            // Unrecognized and compound values are not copied into a command.
            _ => return Some(format!("{name} (value not resolved)")),
        };
        Some(format!("{name}={literal}"))
    })
    .collect();
    for declaration in &report.configuration.proton {
        if declaration.origin == Some(super::pacing::Origin::SteamLaunchOptions)
            && declaration.selection == super::pacing::Selection::Candidate
        {
            assignments.insert(
                declaration
                    .value
                    .as_deref()
                    .and_then(super::proton_config::literal)
                    .map_or_else(
                        || format!("{} (value not resolved)", declaration.key.name()),
                        |value| format!("{}={value}", declaration.key.name()),
                    ),
            );
        }
    }
    for declaration in &report.configuration.graphics {
        if declaration.origin == Some(super::pacing::Origin::SteamLaunchOptions)
            && declaration.selection == super::pacing::Selection::Candidate
        {
            let value = declaration
                .value
                .as_deref()
                .and_then(|value| super::graphics_config::literal(declaration.key, value));
            let shown = value
                .as_deref()
                .filter(|value| !value.starts_with("<private"));
            assignments.insert(shown.map_or_else(
                || format!("{} (value not resolved or private)", declaration.key.name()),
                |value| {
                    if value.contains(['*', '?', '!']) {
                        format!("{}='{value}'", declaration.key.name())
                    } else {
                        format!("{}={value}", declaration.key.name())
                    }
                },
            ));
        }
    }
    Some(assignments.into_iter().collect())
}

pub fn unresolved_launch_setting(
    report: &AutomaticReport,
    setting: &gsa_core::model::SettingReport,
) -> bool {
    setting.configured.origin == gsa_core::model::Origin::Unavailable
        && (report
            .launch
            .facts
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax)
            || report
                .launch
                .facts
                .diagnostics
                .contains(&Diagnostic::InputTooLarge))
}
pub fn collect<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    text: &str,
    root: &Path,
    source: &str,
) {
    let parsed = parse(text, root);
    let raw_words = (text.len() <= launch::MAX_INPUT)
        .then(|| launch::tokens_detail(text))
        .flatten();
    apply_parsed(
        c,
        config,
        parsed,
        raw_words.as_deref(),
        Some(text),
        root,
        source,
    );
}

/// Faugus `launch_arguments` supports Steam-style `%command%` chains as well as
/// leading `KEY=VAL` assignments, allowlisted wrappers, and trailing game flags
/// without an explicit `%command%` separator. Keeps `ChainStatus::NotCollected`
/// when valid so saved-layer order stays distinct from Steam chain verification.
pub(crate) fn collect_faugus_arguments<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    text: &str,
    root: &Path,
    source: &str,
) {
    if text.len() > launch::MAX_INPUT {
        config.chain.status = ChainStatus::Unsupported;
        config.profile.diagnostics.insert(Diagnostic::InputTooLarge);
        config
            .profile
            .diagnostics
            .insert(Diagnostic::UnsupportedLaunchSyntax);
        gap(
            &mut c.gaps,
            Area::Launcher,
            "launch.literal_syntax",
            CollectionIssue::UnsupportedChain,
        );
        return;
    }
    if text.trim().is_empty() {
        return;
    }
    if text.contains("%command%") {
        collect(c, config, text, root, source);
        if config.chain.status == ChainStatus::Supported {
            config.chain.status = ChainStatus::NotCollected;
        }
        return;
    }
    let Some(words) = launch::tokens_detail(text) else {
        config.chain.status = ChainStatus::Unsupported;
        config
            .profile
            .diagnostics
            .insert(Diagnostic::UnsupportedLaunchSyntax);
        gap(
            &mut c.gaps,
            Area::Launcher,
            "launch.literal_syntax",
            CollectionIssue::UnsupportedChain,
        );
        return;
    };
    let mut at = 0;
    let mut assignments_allowed = true;
    while at < words.len() {
        let token = &words[at];
        let word = token.text.as_str();
        let is_env_assignment = token.unquoted_name
            && word.split_once('=').is_some_and(|(k, _)| {
                !k.is_empty()
                    && !k.as_bytes()[0].is_ascii_digit()
                    && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            });
        if is_env_assignment {
            if assignments_allowed {
                at += 1;
                continue;
            }
            // Misplaced assignment after a wrapper without `env`; let `parse_words` reject it.
            at = words.len();
            break;
        }
        let command = normalize_known_command(word);
        match command {
            "env" => {
                assignments_allowed = true;
                at += 1;
                if words.get(at).is_some_and(|t| t.plain && t.text == "--") {
                    at += 1;
                }
            }
            "gamemoderun" | "dlss-swapper" | "game-performance" => {
                assignments_allowed = false;
                at += 1;
            }
            "mangohud" => {
                assignments_allowed = false;
                at += 1;
                if words
                    .get(at)
                    .is_some_and(|t| t.plain && t.text == "--dlsym")
                {
                    at += 1;
                }
            }
            cmd if STANDARD_WRAPPERS.contains(&cmd) => {
                assignments_allowed = false;
                at += 1;
                consume_standard_wrapper_args(cmd, &words, &mut at);
            }
            "gamescope" => {
                assignments_allowed = false;
                let mut gs_at = at + 1;
                if super::gamescope::parse(&words, &mut gs_at).is_some() {
                    at = gs_at;
                } else {
                    at = words.len();
                    break;
                }
            }
            "flatpak" => {
                let mut gsa_at = at + 1;
                if consume_flatpak_gsa_run_bridge(&words, &mut gsa_at) {
                    assignments_allowed = false;
                    if parse_gsa_run_args(&words, &mut gsa_at).is_some() {
                        at = gsa_at;
                    } else {
                        at = words.len();
                        break;
                    }
                } else {
                    break;
                }
            }
            _ if is_gsa_run_command(word).is_some() => {
                assignments_allowed = false;
                let mut gsa_at = at + 1;
                if parse_gsa_run_args(&words, &mut gsa_at).is_some() {
                    at = gsa_at;
                } else {
                    at = words.len();
                    break;
                }
            }
            _ => {
                let path = if let Some(relative) = word.strip_prefix("./") {
                    root.join(relative)
                } else {
                    PathBuf::from(word)
                };
                if gsa_storage::physical_syntax(&path)
                    && matches!(
                        path.file_name().and_then(|n| n.to_str()),
                        Some("bgmod" | "fgmod")
                    )
                {
                    assignments_allowed = false;
                    at += 1;
                    if words.get(at).is_some_and(|t| t.plain && t.text == "--") {
                        at += 1;
                    }
                } else {
                    break;
                }
            }
        }
    }
    let mut words_with_cmd = Vec::with_capacity(words.len() + 1);
    words_with_cmd.extend_from_slice(&words[..at]);
    words_with_cmd.push(launch::Token {
        text: "%command%".into(),
        unquoted_name: true,
        plain: true,
    });
    words_with_cmd.extend_from_slice(&words[at..]);
    let parsed = parse_words(&words_with_cmd, root);
    apply_parsed(c, config, parsed, Some(&words_with_cmd), None, root, source);
    if config.chain.status == ChainStatus::Supported {
        config.chain.status = ChainStatus::NotCollected;
    }
}

/// Strictly parse launcher prefix wrapper commands (Lutris `system.prefix_command`
/// or Heroic `wrapperOptions`). Returns `true` only when every token is an
/// allowlisted wrapper (or `env KEY=VAL` prefix) with valid syntax; returns `false`
/// without mutating `config` when any unrecognized executable or syntax is present.
#[doc(hidden)]
pub fn collect_prefix_wrappers<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    words: &[launch::Token],
    root: &Path,
    source: &str,
) -> bool {
    if words.is_empty() {
        return true;
    }
    let mut at = 0;
    let mut assignments_allowed = false;
    while at < words.len() {
        let token = &words[at];
        let word = token.text.as_str();
        let is_env_assignment = token.unquoted_name
            && word.split_once('=').is_some_and(|(k, _)| {
                !k.is_empty()
                    && !k.as_bytes()[0].is_ascii_digit()
                    && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            });
        if is_env_assignment {
            if assignments_allowed {
                at += 1;
                continue;
            }
            return false;
        }
        let command = normalize_known_command(word);
        match command {
            "env" => {
                assignments_allowed = true;
                at += 1;
                if words.get(at).is_some_and(|t| t.plain && t.text == "--") {
                    at += 1;
                }
            }
            "gamemoderun" | "dlss-swapper" | "game-performance" => {
                assignments_allowed = false;
                at += 1;
            }
            "mangohud" => {
                assignments_allowed = false;
                at += 1;
                if words
                    .get(at)
                    .is_some_and(|t| t.plain && t.text == "--dlsym")
                {
                    at += 1;
                }
            }
            cmd if STANDARD_WRAPPERS.contains(&cmd) => {
                assignments_allowed = false;
                at += 1;
                consume_standard_wrapper_args(cmd, words, &mut at);
            }
            "gamescope" => {
                assignments_allowed = false;
                let mut gs_at = at + 1;
                if super::gamescope::parse(words, &mut gs_at).is_some() {
                    at = gs_at;
                } else {
                    return false;
                }
            }
            "flatpak" => {
                let mut gsa_at = at + 1;
                if consume_flatpak_gsa_run_bridge(words, &mut gsa_at) {
                    assignments_allowed = false;
                    if parse_gsa_run_args(words, &mut gsa_at).is_some() {
                        at = gsa_at;
                    } else {
                        return false;
                    }
                } else {
                    return false;
                }
            }
            _ if is_gsa_run_command(word).is_some() => {
                assignments_allowed = false;
                let mut gsa_at = at + 1;
                if parse_gsa_run_args(words, &mut gsa_at).is_some() {
                    at = gsa_at;
                } else {
                    return false;
                }
            }
            _ => return false,
        }
    }
    let mut words_with_cmd = Vec::with_capacity(words.len() + 1);
    words_with_cmd.extend_from_slice(words);
    words_with_cmd.push(launch::Token {
        text: "%command%".into(),
        unquoted_name: true,
        plain: true,
    });
    let Some(parsed) = parse_words(&words_with_cmd, root) else {
        return false;
    };
    let prev_status = config.chain.status;
    apply_parsed(
        c,
        config,
        Some(parsed),
        Some(&words_with_cmd),
        None,
        root,
        source,
    );
    if config.chain.status == ChainStatus::Supported {
        config.chain.status = prev_status;
    }
    true
}

fn apply_parsed<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    parsed: Option<ParsedChain>,
    words: Option<&[launch::Token]>,
    steam_text: Option<&str>,
    root: &Path,
    source: &str,
) {
    let Some(parsed) = parsed else {
        config.chain.status = ChainStatus::Unsupported;
        config
            .profile
            .diagnostics
            .insert(Diagnostic::UnsupportedLaunchSyntax);
        if let Some((assignments, candidates)) =
            words.and_then(|w| misplaced_environment_words(w, root))
        {
            let declarations = launch::parse("", &assignments);
            for (key, fact) in declarations.environment {
                if let Some(value) = fact.value {
                    config.tools.insert(misplaced_key(key).into(), value);
                }
            }
            // Save declarations from explicit, recognizable sources even though
            // precedence is unresolved. Read only bgmod's bounded sidecar; all
            // derived paths, exports and wrapper requests stay in a scratch config.
            for candidate in candidates {
                match candidate {
                    Step::Environment(values) => {
                        super::environment::record(&mut config.environment_layers, &values, source);
                        for value in values {
                            if let Some((key, value)) = value.split_once('=') {
                                super::proton_config::record(
                                    &mut config.proton_configuration,
                                    key,
                                    value,
                                    source,
                                    super::pacing::Selection::Candidate,
                                );
                                super::graphics_config::record(
                                    &mut config.graphics_configuration,
                                    key,
                                    value,
                                    source,
                                    super::pacing::Selection::Candidate,
                                );
                                super::pacing::record(
                                    &mut config.pacing_environment,
                                    key,
                                    value,
                                    source,
                                    super::pacing::Selection::Candidate,
                                );
                            }
                        }
                    }
                    Step::Goverlay(path, _) => {
                        let mut declared = Configuration::default();
                        match goverlay(c, &mut declared, &path) {
                            Ok(()) => {
                                config
                                    .environment_layers
                                    .extend(declared.environment_layers);
                                config
                                    .pacing_environment
                                    .extend(declared.pacing_environment);
                                config.graphics_configuration.extend(
                                    declared.graphics_configuration.into_iter().map(|mut d| {
                                        if d.selection == super::pacing::Selection::Configured {
                                            d.selection = super::pacing::Selection::Candidate;
                                        }
                                        d
                                    }),
                                );
                                config.proton_configuration.extend(
                                    declared.proton_configuration.into_iter().map(|mut d| {
                                        if d.selection == super::pacing::Selection::Configured {
                                            d.selection = super::pacing::Selection::Candidate;
                                        }
                                        d
                                    }),
                                );
                                if config.proton_configuration.len() > 128 {
                                    config.proton_configuration.truncate(128);
                                    for d in &mut config.proton_configuration {
                                        d.issue = Some(CollectionIssue::Limit);
                                    }
                                }
                                if config.graphics_configuration.len() > 128 {
                                    config.graphics_configuration.truncate(128);
                                    for d in &mut config.graphics_configuration {
                                        d.issue = Some(CollectionIssue::Limit);
                                    }
                                }
                            }
                            Err(issue) => {
                                gap(&mut c.gaps, Area::Tools, "goverlay.selected_config", issue)
                            }
                        }
                    }
                    _ => {}
                }
            }
            gap(
                &mut c.gaps,
                Area::Launcher,
                ASSIGNMENT_ISSUE,
                CollectionIssue::UnsupportedChain,
            );
        }
        gap(
            &mut c.gaps,
            Area::Launcher,
            if words.is_some_and(|words| {
                words
                    .iter()
                    .filter(|t| t.text == "%command%" && t.plain)
                    .count()
                    == 1
            }) {
                "launch.unsupported_wrapper_or_arguments"
            } else {
                "launch.literal_syntax"
            },
            CollectionIssue::UnsupportedChain,
        );
        return;
    };
    let has_unknown_wrapper = parsed
        .steps
        .iter()
        .any(|step| matches!(step, Step::UnknownWrapper));
    config.chain.status = if has_unknown_wrapper {
        config
            .profile
            .diagnostics
            .insert(Diagnostic::UnsupportedLaunchSyntax);
        gap(
            &mut c.gaps,
            Area::Launcher,
            "launch.unsupported_wrapper_or_arguments",
            CollectionIssue::UnsupportedChain,
        );
        ChainStatus::Unsupported
    } else {
        ChainStatus::Supported
    };
    if !has_unknown_wrapper
        && matches!(
            source,
            "steam.launch_options" | "steam.shortcuts_launch_options"
        )
        && let Some(text) = steam_text
    {
        config.chain.steam_wrapper_argument = SteamWrapperArgument::parse(text);
    }
    config.chain.trailing_args = parsed.trailing_args;
    config.chain.omitted_trailing_args = parsed.omitted_trailing_args;
    config.chain.umu_requested |= parsed.umu_requested;
    for step in parsed.steps {
        match step {
            Step::Environment(values) => adapters::env(config, &values, source),
            Step::StandardWrapper => {
                config
                    .profile
                    .diagnostics
                    .insert(Diagnostic::WrapperEffectsUnverified);
            }
            Step::UnknownWrapper => {}
            Step::Gamescope(mut invocation, explicit_path) => {
                if has_unknown_wrapper {
                    continue;
                }
                let explicit = explicit_path.is_some();
                let path = explicit_path.unwrap_or_else(|| PathBuf::from("/usr/bin/gamescope"));
                wrapper_file(c, config, Wrapper::Gamescope, explicit, &path);
                invocation.wrapper_index = config.chain.wrappers.len();
                invocation.source = source.into();
                config.chain.wrappers.push(Wrapper::Gamescope);
                config.chain.gamescope.push(invocation);
                gap(
                    &mut c.gaps,
                    Area::Tools,
                    "gamescope.version_and_runtime_limits",
                    CollectionIssue::NotCollected,
                );
            }
            Step::Wrapper(wrapper, explicit_path) => {
                if has_unknown_wrapper {
                    continue;
                }
                let explicit = explicit_path.is_some();
                let path = explicit_path.unwrap_or_else(|| {
                    PathBuf::from(format!("/usr/bin/{}", super::wrappers::name(wrapper)))
                });
                wrapper_file(c, config, wrapper, explicit, &path);
                config.chain.wrappers.push(wrapper);
                if matches!(wrapper, Wrapper::DlssSwapper | Wrapper::GamePerformance) {
                    config
                        .profile
                        .diagnostics
                        .insert(Diagnostic::WrapperEffectsUnverified);
                    gap(
                        &mut c.gaps,
                        Area::Tools,
                        if wrapper == Wrapper::DlssSwapper {
                            "dlss_swapper.command_resolution_and_effects"
                        } else {
                            "game_performance.command_resolution_and_effects"
                        },
                        CollectionIssue::NotCollected,
                    );
                }
            }
            Step::Fgmod(path, explicit, invocation_kind) => {
                if has_unknown_wrapper {
                    continue;
                }
                custom_wrapper_file(c, config, Wrapper::GoverlayFgmod, explicit, &path);
                config.chain.wrappers.push(Wrapper::GoverlayFgmod);
                config.chain.fgmod_invocation = Some(invocation_kind);
                // Literal exports are declarations in a script, not an evaluated
                // environment. Preserve this distinction even when parsing succeeds.
                config
                    .profile
                    .diagnostics
                    .insert(Diagnostic::WrapperEffectsUnverified);
                if let Err(issue) = super::fgmod::collect(c, config, &path) {
                    gap(&mut c.gaps, Area::Tools, "goverlay.fgmod.script", issue);
                }
                gap(
                    &mut c.gaps,
                    Area::Tools,
                    "goverlay.fgmod.control_flow_and_runtime_effects",
                    CollectionIssue::NotCollected,
                );
            }
            Step::Goverlay(path, explicit) => {
                if has_unknown_wrapper {
                    continue;
                }
                custom_wrapper_file(c, config, Wrapper::Goverlay, explicit, &path);
                config.chain.wrappers.push(Wrapper::Goverlay);
                if let Err(issue) = goverlay(c, config, &path) {
                    config.chain.status = ChainStatus::Unsupported;
                    gap(&mut c.gaps, Area::Tools, "goverlay.selected_config", issue);
                    config
                        .profile
                        .diagnostics
                        .insert(Diagnostic::UnsupportedLaunchSyntax);
                }
            }
            Step::GsaRun {
                path,
                explicit,
                via_flatpak,
                mode,
            } => {
                if has_unknown_wrapper {
                    continue;
                }
                if !via_flatpak {
                    let binary_path = path.unwrap_or_else(|| {
                        c.home_dir
                            .as_ref()
                            .map(|h| h.join(".local/bin/gsa-run"))
                            .unwrap_or_else(|| PathBuf::from("/usr/bin/gsa-run"))
                    });
                    wrapper_file(c, config, Wrapper::GsaRun, explicit, &binary_path);
                }
                config.chain.wrappers.push(Wrapper::GsaRun);
                let effective_id = match mode {
                    GsaRunMode::Explicit(id) => Some(id),
                    GsaRunMode::GlobalOnly => None,
                    GsaRunMode::Auto => c
                        .game_key
                        .clone()
                        .filter(|k| gsa_launch::launch_profile::validate_profile_id(k).is_ok()),
                };
                config.chain.gsa_profile_id = effective_id.clone();
                if let Err(issue) = gsa_run_profile(c, config, effective_id.as_deref()) {
                    config.chain.status = ChainStatus::Unsupported;
                    gap(&mut c.gaps, Area::Tools, "gsa.launch_profile", issue);
                    config
                        .profile
                        .diagnostics
                        .insert(Diagnostic::UnsupportedLaunchSyntax);
                }
            }
        }
    }
    for (wrapper, name) in [
        (Wrapper::Gamemode, "gamemode.launcher_requested"),
        (Wrapper::Mangohud, "mangohud.launcher_requested"),
        (Wrapper::Gamescope, "gamescope.launcher_requested"),
        (Wrapper::GoverlayFgmod, "goverlay.fgmod.launcher_requested"),
        (Wrapper::DlssSwapper, "dlss_swapper.launcher_requested"),
        (
            Wrapper::GamePerformance,
            "game_performance.launcher_requested",
        ),
    ] {
        if config.chain.wrappers.contains(&wrapper) {
            config
                .tools
                .insert(name.into(), SettingValue::Boolean(true));
        }
    }
}
fn goverlay<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    executable: &Path,
) -> Result<(), CollectionIssue> {
    use super::environment::{GoverlayProfile, GoverlayScope};
    let directory = executable.parent().ok_or(CollectionIssue::UnsafePath)?;
    let directory = if directory
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("bgmod"))
    {
        directory
            .parent()
            .ok_or(CollectionIssue::UnsafePath)?
            .join("gameconfig/global")
    } else {
        directory.to_owned()
    };
    let scope = if directory
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|s| s.eq_ignore_ascii_case("gameconfig"))
    {
        if directory
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("global"))
        {
            GoverlayScope::Global
        } else {
            GoverlayScope::PerGame
        }
    } else {
        GoverlayScope::BesideWrapper
    };
    // Keep lookup semantics tied to the selected wrapper's literal layout.
    // Resolve each configuration directory through the guarded host separately.
    let global = (scope == GoverlayScope::PerGame)
        .then(|| directory.parent().map(|parent| parent.join("global")))
        .flatten();
    let directory = c.host.resolve_root(&directory)?;
    let bytes = c.bytes(
        &directory.join("bgmod.conf"),
        Area::Tools,
        "goverlay.selected_config",
    )?;
    let values = goverlay_values(&bytes)?;
    let mut tweaks = false;
    for ((section, key), value) in &values {
        let key = key.to_ascii_uppercase();
        if section.eq_ignore_ascii_case("Config")
            && [
                "GOVERLAY_TWEAKS",
                "GOVERLAY_MANGOHUD",
                "GOVERLAY_OPTISCALER",
                "GOVERLAY_RESHADE",
                "GOVERLAY_LOSSLESS",
            ]
            .contains(&key.as_str())
        {
            config.tools.insert(
                format!("goverlay.{key}"),
                SettingValue::Boolean(value == "1"),
            );
            if key == "GOVERLAY_TWEAKS" {
                tweaks = value == "1";
            }
        }
    }
    let assignments: Vec<_> = values
        .iter()
        .filter(|((section, key), _)| {
            section.eq_ignore_ascii_case("Env")
                && (tweaks || key == "MANGOHUD_CONFIGFILE" || key == "DXIL_SPIRV_CONFIG")
        })
        // bgmod also stores wrapper controls in [Env]. Project only our literal
        // environment allowlist; unrelated controls are not shell assignments.
        .filter(|((_, key), _)| {
            matches!(
                key.as_str(),
                "PROTON_USE_WINED3D"
                    | "PROTON_VKD3D_LOWLATENCY"
                    | "VKD3D_LOW_LATENCY_OFFSET"
                    | "STEAM_COMPAT_CONFIG"
                    | "MANGOHUD_CONFIG"
                    | "MANGOHUD_CONFIGFILE"
                    | "MANGOHUD_FPS_LIMIT"
                    | "MANGOHUD_PRESETSFILE"
                    | "DXVK_CONFIG"
                    | "DXVK_CONFIG_FILE"
                    | "WINEPREFIX"
                    | "PROTONPATH"
            ) || super::nvapi::is_key(key)
                || gsa_core::advice_model::is_advice_key(key)
                || super::graphics_config::Key::from_name(key).is_some()
                || super::proton_config::Key::from_name(key).is_some()
        })
        .map(|((_, key), value)| format!("{key}={value}"))
        .collect();
    if !tweaks {
        for ((section, key), value) in &values {
            if section.eq_ignore_ascii_case("Env") {
                super::proton_config::record(
                    &mut config.proton_configuration,
                    key,
                    value,
                    "goverlay.selected_config",
                    super::pacing::Selection::Disabled,
                );
                super::graphics_config::record(
                    &mut config.graphics_configuration,
                    key,
                    value,
                    "goverlay.selected_config",
                    super::pacing::Selection::Disabled,
                );
                super::pacing::record(
                    &mut config.pacing_environment,
                    key,
                    value,
                    "goverlay.selected_config",
                    super::pacing::Selection::Disabled,
                );
            }
        }
    }
    adapters::env(config, &assignments, "goverlay.selected_config");
    let unselected_global = global.and_then(|path| {
        let result = c.host.resolve_root(&path).and_then(|root| {
            c.optional_bytes(
                &root.join("bgmod.conf"),
                Area::Tools,
                "goverlay.global_comparison",
            )
            .and_then(|bytes| bytes.map(|bytes| goverlay_values(&bytes)).transpose())
        });
        match result {
            Ok(Some(values)) => Some(goverlay_saved(&values)),
            Ok(None) | Err(CollectionIssue::Missing) => None,
            Err(issue) => {
                gap(
                    &mut c.gaps,
                    Area::Tools,
                    "goverlay.global_comparison",
                    issue,
                );
                None
            }
        }
    });
    config.goverlay_profiles.push(GoverlayProfile {
        scope,
        selected: goverlay_saved(&values),
        unselected_global,
    });
    config
        .tool_paths
        .insert("GSA_BGMOD_CONFIG".into(), directory.join("bgmod.conf"));
    gap(
        &mut c.gaps,
        Area::Tools,
        "goverlay.wrapper_build_and_runtime_rewrites",
        CollectionIssue::UnknownVersion,
    );
    Ok(())
}

type GoverlayValues = std::collections::BTreeMap<(String, String), String>;

fn goverlay_values(bytes: &[u8]) -> Result<GoverlayValues, CollectionIssue> {
    let values = super::tools::goverlay_ini(bytes)?;
    let mut seen = std::collections::BTreeSet::new();
    for ((section, key), value) in &values {
        if !seen.insert((section.to_ascii_lowercase(), key.to_ascii_lowercase())) {
            return Err(CollectionIssue::Ambiguous);
        }
        if section.eq_ignore_ascii_case("Config")
            && key.to_ascii_uppercase().starts_with("GOVERLAY_")
            && value != "0"
            && value != "1"
        {
            return Err(CollectionIssue::UnsupportedFormat);
        }
    }
    Ok(values)
}

fn goverlay_saved(values: &GoverlayValues) -> super::environment::GoverlaySaved {
    let tweaks_enabled = values.iter().any(|((section, key), value)| {
        section.eq_ignore_ascii_case("Config")
            && key.eq_ignore_ascii_case("GOVERLAY_TWEAKS")
            && value == "1"
    });
    // A malformed/oversize saved value stays unknown, including when the
    // Tweaks gate is off. It must never look absent or expose arbitrary text.
    let saved = [
        gsa_core::model::EnvironmentKey::UseWined3d,
        gsa_core::model::EnvironmentKey::Vkd3dLowLatency,
        gsa_core::model::EnvironmentKey::LowLatencyOffset,
        gsa_core::model::EnvironmentKey::CompatConfig,
    ]
    .into_iter()
    .filter_map(|key| {
        let name = super::environment::name(key);
        let value = values
            .iter()
            .find(|((section, k), _)| section.eq_ignore_ascii_case("Env") && k == name)?
            .1;
        let parsed = launch::parse("", &[format!("{name}={value}")]);
        Some((
            key,
            parsed
                .environment
                .get(&key)
                .and_then(|fact| fact.value.clone())
                .unwrap_or(SettingValue::Unknown),
        ))
    })
    .collect();
    super::environment::GoverlaySaved {
        tweaks_enabled,
        values: saved,
        gamemode: Some({
            use super::environment::GoverlayGamemode;
            match values
                .iter()
                .find(|((section, key), _)| {
                    section.eq_ignore_ascii_case("Config") && key.eq_ignore_ascii_case("gamemode")
                })
                .map(|(_, value)| value.as_str())
            {
                None => GoverlayGamemode::NotSet,
                Some("1") => GoverlayGamemode::On,
                Some("0") => GoverlayGamemode::Off,
                Some(_) => GoverlayGamemode::OtherValue,
            }
        }),
        game_performance: Some({
            use super::environment::GoverlayPerformance;
            let from_env = values
                .iter()
                .find(|((section, key), _)| {
                    section.eq_ignore_ascii_case("Env")
                        && key.eq_ignore_ascii_case("game-performance")
                })
                .map(|(_, value)| value.as_str());
            let from_wrappers = values
                .iter()
                .find(|((section, key), _)| {
                    section.eq_ignore_ascii_case("Wrappers")
                        && key.eq_ignore_ascii_case("game-performance")
                })
                .map(|(_, value)| value.as_str());
            match from_env.or(from_wrappers) {
                None => GoverlayPerformance::NotSet,
                Some("1") => GoverlayPerformance::FlagOrOne,
                Some("0") => GoverlayPerformance::Zero,
                Some(_) => GoverlayPerformance::OtherValue,
            }
        }),
    }
}

fn gsa_run_profile<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    profile_id: Option<&str>,
) -> Result<(), CollectionIssue> {
    use gsa_launch::launch_profile::{GsaWrapper, ProfileScope, parse_profile_bytes, resolve};

    let Some(raw_config_dir) = c.config_dir.clone() else {
        return Ok(());
    };
    let config_dir = c
        .host
        .resolve_root(&raw_config_dir)
        .unwrap_or(raw_config_dir);
    let launch_dir = config_dir.join(gsa_core::TOOL_ID).join("launch");

    let global = match c.optional_bytes(
        &launch_dir.join("global.json"),
        Area::Tools,
        "gsa.global_profile",
    )? {
        Some(bytes) => {
            Some(parse_profile_bytes(&bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?)
        }
        None => None,
    };

    let per_game = match profile_id {
        Some(id) => match c.optional_bytes(
            &launch_dir.join("games").join(format!("{id}.json")),
            Area::Tools,
            "gsa.game_profile",
        )? {
            Some(bytes) => {
                Some(parse_profile_bytes(&bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?)
            }
            None => None,
        },
        None => None,
    };

    let eff = resolve(global.as_ref(), per_game.as_ref());

    for key in &eff.unset {
        unset_env_key(config, key);
    }

    let mut global_assignments = Vec::new();
    let mut game_assignments = Vec::new();
    for (key, entry) in &eff.env {
        let pair = format!("{key}={}", entry.value);
        match entry.scope {
            ProfileScope::Global => global_assignments.push(pair),
            ProfileScope::PerGame => game_assignments.push(pair),
        }
    }
    if !global_assignments.is_empty() {
        adapters::env(config, &global_assignments, "gsa.global");
    }
    if !game_assignments.is_empty() {
        adapters::env(config, &game_assignments, "gsa.game");
    }

    for resolved in &eff.wrappers {
        let wrapper = match resolved.wrapper {
            GsaWrapper::GamePerformance => Wrapper::GamePerformance,
            GsaWrapper::Gamemode => Wrapper::Gamemode,
        };
        wrapper_file(
            c,
            config,
            wrapper,
            false,
            Path::new(resolved.wrapper.host_path()),
        );
        if !config.chain.wrappers.contains(&wrapper) {
            config.chain.wrappers.push(wrapper);
        }
    }

    if let Some(gs) = &eff.gamescope
        && !config.chain.wrappers.contains(&Wrapper::Gamescope)
    {
        wrapper_file(
            c,
            config,
            Wrapper::Gamescope,
            false,
            Path::new("/usr/bin/gamescope"),
        );
        let idx = config.chain.wrappers.len();
        config.chain.wrappers.push(Wrapper::Gamescope);
        config.chain.gamescope.push(gs.to_invocation(idx));
        gap(
            &mut c.gaps,
            Area::Tools,
            "gamescope.version_and_runtime_limits",
            CollectionIssue::NotCollected,
        );
    }

    Ok(())
}

fn unset_env_key(config: &mut Configuration, key: &str) {
    use gsa_core::model::EnvironmentKey;

    let env_key = match key {
        "PROTON_USE_WINED3D" => Some(EnvironmentKey::UseWined3d),
        "PROTON_VKD3D_LOWLATENCY" => Some(EnvironmentKey::Vkd3dLowLatency),
        "VKD3D_LOW_LATENCY_OFFSET" => Some(EnvironmentKey::LowLatencyOffset),
        "STEAM_COMPAT_CONFIG" => Some(EnvironmentKey::CompatConfig),
        _ => None,
    };
    if let Some(env_key) = env_key {
        config.profile.environment.remove(&env_key);
        config.sources.remove(&env_key);
        for layer in &mut config.environment_layers {
            layer.values.remove(&env_key);
        }
        config.environment_layers.retain(|l| !l.values.is_empty());
    }
    if let Some(pkey) = super::proton_config::Key::from_name(key) {
        config.proton_configuration.retain(|d| d.key != pkey);
    }
    if let Some(gkey) = super::graphics_config::Key::from_name(key) {
        config.graphics_configuration.retain(|d| d.key != gkey);
    }
    if key == "DXVK_FRAME_RATE" {
        config
            .pacing_environment
            .retain(|l| l.source != super::pacing::Source::DxvkFpsEnvironment);
    } else if key == "VKD3D_FRAME_RATE" {
        config
            .pacing_environment
            .retain(|l| l.source != super::pacing::Source::Vkd3dFpsEnvironment);
    }
    config.tuning_declarations.remove(key);
    config.nvapi_declarations.remove(key);
    config.tool_environment.remove(key);
    config.tool_environment_sources.remove(key);
    if matches!(key, "MANGOHUD" | "MANGOHUD_DLSYM" | "ENABLE_VKBASALT") {
        config.game_declarations.remove(&format!("env.{key}"));
    }
    if key == "GAMEID" {
        config.umu_game_id = None;
        config.tools.remove("umu.gameid_declared");
    } else if key == "STORE" {
        config.tools.remove("umu.store_declared");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::io::{Data, Entry, FileInfo};
    use std::cell::RefCell;

    #[derive(Default)]
    struct StubHost {
        inspected: RefCell<Vec<PathBuf>>,
    }

    impl Host for StubHost {
        fn file_info(&self, path: &Path) -> Result<FileInfo, CollectionIssue> {
            self.inspected.borrow_mut().push(path.to_path_buf());
            Ok(FileInfo {
                bytes: 64,
                executable_bits: true,
            })
        }
        fn read(&self, _path: &Path, _limit: u64) -> Result<Data, CollectionIssue> {
            Err(CollectionIssue::Missing)
        }
        fn list(&self, _path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            Err(CollectionIssue::Missing)
        }
        fn resolve_root(&self, _path: &Path) -> Result<PathBuf, CollectionIssue> {
            Err(CollectionIssue::Missing)
        }
    }

    #[test]
    fn strips_fhs_nixos_and_linuxbrew_prefixes_deterministically() {
        for prefix in [
            "/usr/bin/",
            "/usr/local/bin/",
            "/run/current-system/sw/bin/",
            "/home/linuxbrew/.linuxbrew/bin/",
        ] {
            let host = StubHost::default();
            let mut c = Collector::new(&host);
            let mut config = Configuration::default();
            collect(
                &mut c,
                &mut config,
                &format!(
                    "{prefix}env PROTON_USE_NTSYNC=1 {prefix}game-performance {prefix}gamemoderun {prefix}mangohud {prefix}gamescope -W 1920 -H 1080 -- %command%"
                ),
                Path::new("/fixture/game"),
                "steam.launch_options",
            );
            assert_eq!(config.chain.status, ChainStatus::Supported, "{prefix}");
            assert_eq!(
                config.chain.wrappers,
                vec![
                    Wrapper::Env,
                    Wrapper::GamePerformance,
                    Wrapper::Gamemode,
                    Wrapper::Mangohud,
                    Wrapper::Gamescope,
                ]
            );
            assert_eq!(
                *host.inspected.borrow(),
                vec![
                    PathBuf::from(format!("{prefix}env")),
                    PathBuf::from(format!("{prefix}game-performance")),
                    PathBuf::from(format!("{prefix}gamemoderun")),
                    PathBuf::from(format!("{prefix}mangohud")),
                    PathBuf::from(format!("{prefix}gamescope")),
                ]
            );
        }
    }

    #[test]
    fn resolves_gsa_run_across_bare_and_non_fhs_explicit_paths() {
        for (cmd, expected_inspected) in [
            ("gsa-run %command%", "/usr/bin/gsa-run"),
            (
                "/run/current-system/sw/bin/gsa-run --global-only %command%",
                "/run/current-system/sw/bin/gsa-run",
            ),
            (
                "/home/linuxbrew/.linuxbrew/bin/gsa-run --game steam-native-123-abcd %command%",
                "/home/linuxbrew/.linuxbrew/bin/gsa-run",
            ),
            (
                "/fixture/repo/target/debug/gsa-run %command%",
                "/fixture/repo/target/debug/gsa-run",
            ),
        ] {
            let host = StubHost::default();
            let mut c = Collector::new(&host);
            let mut config = Configuration::default();
            collect(
                &mut c,
                &mut config,
                cmd,
                Path::new("/fixture/game"),
                "steam.launch_options",
            );
            assert_eq!(config.chain.status, ChainStatus::Supported, "{cmd}");
            assert_eq!(config.chain.wrappers, vec![Wrapper::GsaRun]);
            assert_eq!(
                *host.inspected.borrow(),
                vec![PathBuf::from(expected_inspected)]
            );
        }
    }

    #[test]
    fn parses_flatpak_spawn_flatpak_bridge_flags_and_container_bin_prefixes() {
        // 1. flatpak-spawn --host gamemoderun %command%
        let host = StubHost::default();
        let mut c = Collector::new(&host);
        let mut config = Configuration::default();
        collect(
            &mut c,
            &mut config,
            "flatpak-spawn --host --env=FOO=1 gamemoderun %command%",
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Supported);
        assert_eq!(config.chain.wrappers, vec![Wrapper::Gamemode]);

        // 2. flatpak run --branch=stable --command=gsa-run <app_id> %command%
        //    must parse cleanly and NOT probe host ~/.local/bin/gsa-run
        let host_fp = StubHost::default();
        let mut c_fp = Collector::new(&host_fp);
        let mut config_fp = Configuration::default();
        collect(
            &mut c_fp,
            &mut config_fp,
            "flatpak run --branch=stable --filesystem=home --command=gsa-run io.github.p1tcode.GameSetupAdvisor %command%",
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config_fp.chain.status, ChainStatus::Supported);
        assert_eq!(config_fp.chain.wrappers, vec![Wrapper::GsaRun]);
        assert!(
            host_fp.inspected.borrow().is_empty(),
            "Flatpak gsa-run bridge must not probe host ~/.local/bin/gsa-run: {:?}",
            host_fp.inspected.borrow()
        );

        // 3. Container/ostree prefixes (/app/bin/, /var/usrlocal/bin/, /snap/bin/)
        for prefix in [
            "/app/bin/",
            "/var/usrlocal/bin/",
            "/var/lib/flatpak/exports/bin/",
            "/snap/bin/",
        ] {
            let host_p = StubHost::default();
            let mut c_p = Collector::new(&host_p);
            let mut cfg_p = Configuration::default();
            let cmd = format!("{prefix}gamemoderun %command%");
            collect(
                &mut c_p,
                &mut cfg_p,
                &cmd,
                Path::new("/fixture/game"),
                "steam.launch_options",
            );
            assert_eq!(cfg_p.chain.status, ChainStatus::Supported, "{cmd}");
            assert_eq!(cfg_p.chain.wrappers, vec![Wrapper::Gamemode], "{cmd}");
        }
    }

    #[test]
    fn records_umu_requested_and_gameid_store_declarations() {
        let host = StubHost::default();
        let mut c = Collector::new(&host);
        let mut config = Configuration::default();
        collect(
            &mut c,
            &mut config,
            "GAMEID=umu-271590 STORE=egs umu-run %command%",
            Path::new("/fixture/game"),
            "steam.shortcuts_launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Supported);
        assert!(config.chain.umu_requested);
        assert_eq!(
            config.tools.get("umu.gameid_declared"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(
            config.tools.get("umu.store_declared"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(config.umu_game_id.as_deref(), Some("umu-271590"));
    }
}
