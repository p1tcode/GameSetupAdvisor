use clap::{Arg, ArgAction, ArgMatches, Command, error::ErrorKind};
mod network;
mod profile;
mod remediate;
mod snapshots;
use gamesetupadvisor::{DISPLAY_NAME, TOOL_ID, VERSION};
use gamesetupadvisor::{
    collection, launch,
    model::*,
    privacy::PrivatePath,
    reports, rules,
    storage::Registry,
    versions::{Revision, VersionLabel},
};
use std::{
    fmt::Write as _,
    io::{self, Write},
    path::PathBuf,
};

const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\nLicense: MIT\n\n",
    "GameSetupAdvisor is an independent project. It is not affiliated with, ",
    "endorsed by or sponsored by Valve (Steam, Proton), the Wine project, ",
    "Lutris, Heroic Games Launcher, Faugus Launcher, GOverlay, Linus Torvalds ",
    "or the Linux Foundation. Product names are used only to describe what ",
    "the tool reads and supports and belong to their owners."
);

pub fn run() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(code) = gamesetupadvisor::inspection::dispatch_worker(&arguments) {
        std::process::exit(code);
    }
    let matches = match command().try_get_matches() {
        Ok(matches) => matches,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            error.exit()
        }
        Err(_) => {
            eprintln!("Invalid command or arguments. Use --help (or <command> --help).");
            std::process::exit(2);
        }
    };
    match execute(&matches) {
        Ok(code) => std::process::exit(code),
        Err((code, message)) => {
            eprintln!("{message}");
            std::process::exit(code);
        }
    }
}

fn session_log_argument() -> Arg {
    Arg::new("session-log").long("session-log").value_name("ABSOLUTE_PATH").help("Import one local Proton log (streamed with bounded memory) for this Steam game; historical evidence only")
}

fn target_fps_argument() -> Arg {
    Arg::new("target-fps")
        .long("target-fps")
        .value_name("1..1000")
        .value_parser(clap::value_parser!(u16).range(1..=1000))
        .conflicts_with("maximum-fps")
        .help(
            "Compare configured frame caps with your FPS goal; does not change advice or settings",
        )
}

fn maximum_fps_argument() -> Arg {
    Arg::new("maximum-fps")
        .long("maximum-fps")
        .action(ArgAction::SetTrue)
        .help(
            "Inspect configured caps against a maximum-FPS goal; does not recommend removing caps",
        )
}

fn analyze_game(
    game: &collection::Game,
    args: &ArgMatches,
) -> Result<collection::AutomaticReport, (i32, &'static str)> {
    let mut report = if let Some(path) = args.get_one::<String>("session-log") {
        let path = PrivatePath::new(PathBuf::from(path))
            .map_err(|_| usage("Session log path must be absolute and valid."))?;
        collection::analyze_with_log(game, &path, &mut |_| {})
    } else {
        collection::analyze(game)
    }
    .map_err(usage)?;
    report.target_fps = args.get_one::<u16>("target-fps").copied();
    report.maximum_fps = args.get_flag("maximum-fps");
    Ok(report)
}

fn command() -> Command {
    let json = || {
        Arg::new("json")
            .long("json")
            .action(ArgAction::SetTrue)
            .help("Emit language-neutral JSON")
    };
    let id = || {
        Arg::new("id")
            .value_name("GAME")
            .required(true)
            .help("Your saved game label, as shown by list (not a Steam App ID or a path)")
    };
    let profile = || {
        Arg::new("profile")
            .long("profile")
            .value_name("PROFILE")
            .default_value("default")
            .help("Saved GameSetupAdvisor input set; profiles are independent and default is used if omitted")
    };
    let option = |name: &'static str, help: &'static str| Arg::new(name).long(name).help(help);
    Command::new(TOOL_ID)
        .display_name(DISPLAY_NAME)
        .version(VERSION)
        .long_version(LONG_VERSION)
        .about("Read-only, per-game setup advice for Linux®")
        .after_help(concat!(
            "A profile is a saved set of manual inputs, not a launcher preset.\n",
            "register saves inputs; check assesses them; inspect reads explicitly selected DLL/EXE files.\n",
            "Normal workflow: discover, then analyze GAME for guarded automatic collection and assessment.\n",
            "Use list to find GAME and PROFILE names; use <command> --help for inputs and examples.\n",
            "Draft rules produce no recommendations. The short command alias is gsadvisor.\n\n",
            "Linux® is the registered trademark of Linus Torvalds ",
            "in the U.S. and other countries."
        ))
        .arg_required_else_help(true)
        .subcommand_required(true)
        .subcommand(snapshots::command())
        .subcommand(profile::command())
        .subcommand(remediate::command())
        .subcommand(network::command())
        .subcommand(Command::new("discover").about("Discover games from enabled launcher indexes and manual registrations")
            .after_help("Reads identity/index metadata only, including while games run. Settings and binary contents require analyze and a stopped game. Private paths and account IDs are omitted. Native and Flatpak installations are separate integrations.")
            .arg(json()))
        .subcommand(Command::new("analyze").about("Automatically collect and assess one discovered game")
            .arg(Arg::new("id").required(true).value_name("GAME").help("Exact game key printed by discover; not a path or Steam App ID"))
            .arg(session_log_argument())
            .arg(target_fps_argument())
            .arg(maximum_fps_argument())
            .arg(json())
            .arg(Arg::new("preview-advice").long("preview-advice").action(ArgAction::SetTrue)
                .help("Show unapproved advice candidates for source/applicability review; does not activate rules"))
            .after_help("Run discover first and copy a GAME key. No DLL/EXE selection or manual facts are required.\nConfiguration, system details, runner/prefix evidence and bounded automatic binary selection share one process guard. Stop the game first; detected startup aborts collection.\nIncluded libraries, configured declarations and runtime use remain distinct. Missing facts stay unknown; draft rules produce no recommendations.\nManual registrations supply paths only; use check for saved manual facts.\nExit 3: partial coverage; 4: blocked; 5: aborted."))
        .subcommand(Command::new("integrations").about("Show or set per-instance collection policies")
            .arg(Arg::new("instance").value_parser(collection::INSTANCE_IDS))
            .arg(Arg::new("policy").value_parser(["auto","enabled","disabled"]).requires("instance"))
            .arg(json())
            .after_help("Without arguments, show saved policies (default: auto). To change one:\n  gsadvisor integrations steam-flatpak disabled\nDisabled instances are never opened. Enabled reports missing instances; auto quietly skips absent instances. Policies are stored privately under $XDG_CONFIG_HOME/gamesetupadvisor (default ~/.config/gamesetupadvisor)."))
        .subcommand(Command::new("register").about("Save a new manual game/profile record")
            .after_help(concat!(
                "GAME is a label you choose, e.g. space-marine-2. GAME and PROFILE accept 1..64 lowercase\n",
                "letters, digits, '-' or '_', starting with a letter or digit. The profile defaults to default.\n\n",
                "--path is the full game directory, not its executable. --launch-options and --env are\n",
                "values you supply manually; neither Steam nor your shell's gaming environment is read.\n",
                "Recognized launch-option assignments override matching --env values.\n",
                "Runner, GPU, API and feature options are your declarations, not detected information.\n",
                "Omitted details stay unknown. Profiles do not inherit inputs from another profile.\n",
                "Existing game/profile records are never replaced; use a new --profile name for new inputs.\n\n",
                "Example (saves inputs only; does not apply them to the game):\n",
                "  gsadvisor register example --path /games/example --profile baseline \\\n",
                "    --launch-options 'PROTON_USE_WINED3D=0 %command%'\n",
                "  gsadvisor check example --profile baseline"
            ))
            .arg(id()).arg(profile())
            .arg(option("path", "Full game directory to save; inspect resolves --file paths inside it").value_name("GAME_DIRECTORY").required(true))
            .arg(option("launch-options", "Manually supplied VAR=value prefixes followed by %command%; parsed, never executed"))
            .arg(option("env", "Manually supply inherited KEY=VALUE; repeatable; launch-option assignments take precedence").action(ArgAction::Append))
            .arg(option("runner-family", "valve_proton, cachyos_proton or unknown"))
            .arg(option("runner-version", "Version label; unknown formats remain unknown"))
            .arg(option("runner-revision", "Exact 40-character lowercase Git commit, if known"))
            .arg(option("vkd3d-revision", "Exact low-latency fork commit, if known"))
            .arg(option("graphics-api", "d3d11, d3d12, vulkan or unknown"))
            .arg(option("gpu-vendor", "nvidia, amd, intel, other or unknown; manual declaration only"))
            .arg(option("frame-generation", "disabled, dlss, fsr, external or unknown"))
            .arg(option("low-latency-component", "present, absent or unknown; declares included files, not use"))
            .arg(option("low-latency-integration", "present, absent or unknown; requires the fork's game-side API/marker contract")))
        .subcommand(Command::new("list").about("List saved game labels and profile names").arg(json()))
        .subcommand(Command::new("check").about("Assess the selected profile's saved manual settings")
            .after_help(concat!(
                "Reads this tool's saved registration and built-in rules only. It does not read current\n",
                "launcher settings, game files, hardware or process state. The game may be running.\n",
                "A configured value means it was saved from your input, not verified in the launcher.\n",
                "Missing inputs remain unknown. Earlier inspect results are not merged into this profile.\n\n",
                "Examples:\n",
                "  gsadvisor check example                    # uses the default profile\n",
                "  gsadvisor check example --profile baseline # selects a separate saved input set\n\n",
                "Exit 3 means a partial report (expected with unknown inputs or draft rules)."
            ))
            .arg(id()).arg(profile()).arg(json()))
        .subcommand(Command::new("inspect").about("Statically inspect explicit PE files while the game is stopped")
            .after_help(concat!(
                "PE means the Windows DLL/EXE file format. The selected profile supplies the saved\n",
                "game directory; its launch settings, runner/GPU declarations and feature choices\n",
                "are not assessed by inspect. Use check to assess those saved inputs.\n\n",
                "--file is relative to the game directory saved with register --path, NOT your current\n",
                "terminal directory. Remove the saved game-directory prefix from the full file path.\n",
                "Example:\n",
                "  Saved --path: /games/example\n",
                "  Full file:    /games/example/bin/Game Retail.exe\n",
                "  Command:      gsadvisor inspect example --file 'bin/Game Retail.exe'\n",
                "  Other profile: add --profile baseline (otherwise default is selected).\n\n",
                "Quote paths containing spaces. Repeat --file for each selection (maximum 32).\n",
                "Absolute paths, '.', '..', symlinks and files over 1 GiB are unsupported.\n",
                "Large files use streaming hashes and a bounded 64 MiB PE-data cache; complex layouts can hit parser/time limits.\n",
                "Only selected files are inspected; imported DLLs are not followed automatically.\n\n",
                "Collection reads selected file contents/metadata and same-user process metadata\n",
                "for startup detection. It reports file references, numeric versions and hashes.\n",
                "It does not establish actual in-game use, read launcher settings or update profiles.\n",
                "File labels such as $GAME/<file-1> hide paths; the number is the --file argument order.\n",
                "Exit 3: partial coverage; 4: guard blocked collection; 5: guard aborted collection."
            ))
            .arg(id()).arg(profile()).arg(json())
            .arg(option("file", "DLL/EXE path inside the selected profile's saved --path; see the example below").value_name("RELATIVE_FILE").required(true).action(ArgAction::Append)))
        .subcommand(Command::new("schema").about("Print a report JSON Schema")
            .arg(Arg::new("inspection").long("inspection").action(ArgAction::SetTrue).conflicts_with_all(["automatic","discovery"]))
            .arg(Arg::new("automatic").long("automatic").action(ArgAction::SetTrue).conflicts_with("discovery"))
            .arg(Arg::new("discovery").long("discovery").action(ArgAction::SetTrue))
            .arg(Arg::new("snapshot").long("snapshot").action(ArgAction::SetTrue))
            .arg(Arg::new("comparison").long("comparison").action(ArgAction::SetTrue))
            .arg(Arg::new("reassessment").long("reassessment").action(ArgAction::SetTrue))
            .group(clap::ArgGroup::new("schema-kind").args(["inspection","automatic","discovery","snapshot","comparison","reassessment"]).multiple(false)))
}

fn execute(matches: &ArgMatches) -> Result<i32, (i32, String)> {
    let (name, args) = matches.subcommand().expect("subcommand required");
    if name == "profile" {
        return profile::execute(args);
    }
    if name == "remediate" {
        return remediate::execute(args);
    }
    if name == "network" {
        return network::execute(args);
    }
    if name == "schema" {
        let schema = if args.get_flag("inspection") {
            gamesetupadvisor::inspection::schema()
        } else if args.get_flag("automatic") {
            collection::schema()
        } else if args.get_flag("discovery") {
            collection::discovery_schema()
        } else if args.get_flag("snapshot") {
            gamesetupadvisor::snapshots::schema()
        } else if args.get_flag("comparison") {
            gamesetupadvisor::snapshots::comparison_schema()
        } else if args.get_flag("reassessment") {
            gamesetupadvisor::snapshots::reassessment_schema()
        } else {
            reports::schema()
        };
        let text = serde_json::to_string_pretty(&schema)
            .map_err(|_| (1, "Cannot render report schema.".to_owned()))?;
        emit(&(text + "\n")).map_err(|(c, m)| (c, m.to_owned()))?;
        return Ok(0);
    }
    if name == "snapshot" {
        return snapshots::execute(args).map_err(|(c, m)| (c, m.to_owned()));
    }
    execute_legacy(name, args).map_err(|(c, m)| (c, m.to_owned()))
}

fn execute_legacy(name: &str, args: &ArgMatches) -> Result<i32, (i32, &'static str)> {
    let registry = Registry::from_environment().map_err(usage)?;
    match name {
        "discover" => {
            let (_, report) = collection::discover().map_err(usage)?;
            emit(&if args.get_flag("json") {
                serde_json::to_string_pretty(&report)
                    .map_err(|_| (1, "Cannot render discovery."))?
                    + "\n"
            } else {
                collection::discovery_text(&report)
            })?;
            Ok(0)
        }
        "analyze" => {
            let (games, _) = collection::discover().map_err(usage)?;
            let game = games
                .iter()
                .find(|game| game.key == get(args, "id"))
                .ok_or((
                    2,
                    "Game key not found. Run discover and copy an exact GAME key.",
                ))?;
            let mut report = analyze_game(game, args)?;
            if args.get_flag("preview-advice") {
                report.advice =
                    Some(gamesetupadvisor::advice::assess(&report, true).map_err(usage)?);
            }
            emit(&if args.get_flag("json") {
                serde_json::to_string_pretty(&report)
                    .map_err(|_| (1, "Cannot render automatic assessment."))?
                    + "\n"
            } else {
                let mut text = collection::text(&report);
                if let Some(quick_apply) = quick_apply_text(&report) {
                    text.push_str(&quick_apply);
                }
                text
            })?;
            Ok(match report.status {
                AnalysisStatus::Completed => 0,
                AnalysisStatus::Partial => 3,
                AnalysisStatus::Blocked => 4,
                AnalysisStatus::Aborted => 5,
                AnalysisStatus::Failed => 1,
            })
        }
        "integrations" => {
            if let Some(instance) = args.get_one::<String>("instance") {
                let policy = match get(args, "policy") {
                    "auto" => collection::IntegrationPolicy::Auto,
                    "enabled" => collection::IntegrationPolicy::Enabled,
                    "disabled" => collection::IntegrationPolicy::Disabled,
                    _ => {
                        return Err(usage(
                            "Supply auto, enabled or disabled after the instance.",
                        ));
                    }
                };
                collection::policy::set(instance, policy).map_err(usage)?;
            }
            let mut policies = collection::policy::load().map_err(usage)?;
            for id in collection::INSTANCE_IDS {
                policies
                    .entry(id.into())
                    .or_insert(collection::IntegrationPolicy::Auto);
            }
            emit(&if args.get_flag("json") {
                serde_json::to_string_pretty(&policies)
                    .map_err(|_| (1, "Cannot render policies."))?
                    + "\n"
            } else {
                policies
                    .iter()
                    .map(|(id, policy)| format!("{id}: {policy:?}\n"))
                    .collect()
            })?;
            Ok(0)
        }
        "register" => {
            let registration = registration(args).map_err(usage)?;
            registry.register(&registration).map_err(usage)?;
            emit(&format!(
                "Registered {} (profile {}).\nSaved manual inputs only; launcher and game settings were not changed.\nReview them with: gsadvisor check {} --profile {}\n",
                registration.id, registration.profile_id, registration.id, registration.profile_id
            ))?;
            Ok(0)
        }
        "list" => {
            let ids = registry.list().map_err(usage)?;
            let text = if args.get_flag("json") {
                serde_json::to_string_pretty(&ids).map_err(|_| (1, "Cannot render game list."))?
                    + "\n"
            } else if ids.is_empty() {
                "No registered games. Use register --help.\n".to_owned()
            } else {
                ids.iter()
                    .map(|key| format!("{} (profile {})\n", key.game_id, key.profile_id))
                    .collect()
            };
            emit(&text)?;
            Ok(0)
        }
        "inspect" => {
            let id = GameId::try_from(get(args, "id").to_owned()).map_err(usage)?;
            let profile = GameId::try_from(get(args, "profile").to_owned()).map_err(usage)?;
            let registration = registry.load(&id, &profile).map_err(usage)?;
            let paths = args
                .get_many::<String>("file")
                .expect("required")
                .map(PathBuf::from)
                .collect::<Vec<_>>();
            let report =
                gamesetupadvisor::inspection::inspect(&registration, &paths).map_err(usage)?;
            let text = if args.get_flag("json") {
                serde_json::to_string_pretty(&report)
                    .map_err(|_| (1, "Cannot render inspection."))?
                    + "\n"
            } else {
                gamesetupadvisor::inspection::text(&report)
            };
            emit(&text)?;
            Ok(match report.status {
                AnalysisStatus::Completed => 0,
                AnalysisStatus::Partial => 3,
                AnalysisStatus::Blocked => 4,
                AnalysisStatus::Aborted => 5,
                AnalysisStatus::Failed => 1,
            })
        }
        "check" => {
            let id = GameId::try_from(get(args, "id").to_owned()).map_err(usage)?;
            let profile_id = GameId::try_from(get(args, "profile").to_owned()).map_err(usage)?;
            let registration = registry.load(&id, &profile_id).map_err(usage)?;
            let report = rules::assess(&registration).map_err(|e| (1, e))?;
            let text = if args.get_flag("json") {
                reports::json(&report).map_err(|_| (1, "Cannot render report."))?
            } else {
                reports::text(&report)
            };
            emit(&text)?;
            Ok(match report.status {
                AnalysisStatus::Completed => 0,
                AnalysisStatus::Partial => 3,
                AnalysisStatus::Blocked => 4,
                AnalysisStatus::Aborted => 5,
                AnalysisStatus::Failed => 1,
            })
        }
        _ => unreachable!("clap command set"),
    }
}

fn registration(args: &ArgMatches) -> Result<Registration, &'static str> {
    let id = GameId::try_from(get(args, "id").to_owned())?;
    let profile_id = GameId::try_from(get(args, "profile").to_owned())?;
    let installation = PrivatePath::new(PathBuf::from(get(args, "path")))?;
    let environment: Vec<_> = args
        .get_many::<String>("env")
        .map(|v| v.cloned().collect())
        .unwrap_or_default();
    let mut profile = launch::parse(get(args, "launch-options"), &environment);
    let family = match get(args, "runner-family") {
        "" | "unknown" => ComponentFamily::Unknown,
        "valve_proton" => ComponentFamily::ValveProton,
        "proton_experimental" => ComponentFamily::ProtonExperimental,
        "cachyos_proton" => ComponentFamily::CachyosProton,
        "ge_proton" => ComponentFamily::GeProton,
        _ => return Err("runner family must be valve_proton, cachyos_proton or unknown"),
    };
    profile.runner = ComponentIdentity {
        family,
        version: VersionLabel::new(get(args, "runner-version"))?,
        revision: revision(get(args, "runner-revision"))?,
        origin: Origin::Manual,
    };
    if let Some(revision) = revision(get(args, "vkd3d-revision"))? {
        profile.vkd3d = ComponentIdentity {
            family: ComponentFamily::Vkd3dLowLatency,
            revision: Some(revision),
            origin: Origin::Manual,
            ..Default::default()
        };
    }
    profile.features.graphics_api = Fact::manual(
        match get(args, "graphics-api") {
            "" | "unknown" => None,
            "d3d11" => Some(GraphicsApi::D3d11),
            "d3d12" => Some(GraphicsApi::D3d12),
            "vulkan" => Some(GraphicsApi::Vulkan),
            _ => return Err("graphics API must be d3d11, d3d12, vulkan or unknown"),
        },
        FactKind::Configured,
    );
    profile.features.frame_generation = Fact::manual(
        match get(args, "frame-generation") {
            "" | "unknown" => None,
            "disabled" => Some(FrameGeneration::Disabled),
            "dlss" => Some(FrameGeneration::Dlss),
            "fsr" => Some(FrameGeneration::Fsr),
            "external" => Some(FrameGeneration::External),
            _ => return Err("frame generation must be disabled, dlss, fsr, external or unknown"),
        },
        FactKind::Configured,
    );
    profile.features.low_latency_component = Fact::manual(
        presence(get(args, "low-latency-component"))?,
        FactKind::Included,
    );
    profile.features.low_latency_integration = Fact::manual(
        presence(get(args, "low-latency-integration"))?,
        FactKind::Included,
    );
    profile.system.gpu_vendor = Fact::manual(
        match get(args, "gpu-vendor") {
            "" | "unknown" => None,
            "nvidia" => Some(GpuVendor::Nvidia),
            "amd" => Some(GpuVendor::Amd),
            "intel" => Some(GpuVendor::Intel),
            "other" => Some(GpuVendor::Other),
            _ => return Err("GPU vendor must be nvidia, amd, intel, other or unknown"),
        },
        FactKind::Included,
    );
    Ok(Registration {
        id,
        profile_id,
        installation,
        profile,
    })
}

fn presence(value: &str) -> Result<Option<bool>, &'static str> {
    match value {
        "" | "unknown" => Ok(None),
        "present" => Ok(Some(true)),
        "absent" => Ok(Some(false)),
        _ => Err("presence must be present, absent or unknown"),
    }
}

fn revision(value: &str) -> Result<Option<Revision>, &'static str> {
    if value.is_empty() {
        Ok(None)
    } else {
        Revision::try_from(value.to_owned()).map(Some)
    }
}

fn get<'a>(args: &'a ArgMatches, name: &str) -> &'a str {
    args.get_one::<String>(name)
        .map(String::as_str)
        .unwrap_or("")
}
fn usage(message: &'static str) -> (i32, &'static str) {
    (2, message)
}
fn emit(text: &str) -> Result<(), (i32, &'static str)> {
    io::stdout()
        .lock()
        .write_all(text.as_bytes())
        .map_err(|_| (1, "Cannot write output."))
}

fn shell_quote_assignment(key: &str, value: &str) -> String {
    let is_plain = !value.is_empty()
        && value.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'/' | b',' | b'-')
        });
    if is_plain {
        format!("{key}={value}")
    } else {
        format!("{key}='{}'", value.replace('\'', "'\\''"))
    }
}

fn quick_apply_text(report: &collection::AutomaticReport) -> Option<String> {
    use gamesetupadvisor::{
        launch_profile::GsaWrapper,
        workspace::{ProfileAction, ProfileScopeAdvice, launch_builder},
    };
    let launch = launch_builder::build(report)?;
    if launch.profile_items.is_empty()
        && launch.gsa_setup_command.is_none()
        && !launch.gsa_wrapper_active
    {
        return None;
    }

    let mut out = String::from("\nSuggested Quick-Apply (gsa-run):\n");
    if launch.gsa_wrapper_active {
        out.push_str("  gsa-run status: active in launch chain\n");
    } else {
        out.push_str("  gsa-run status: not detected in launch chain\n");
        if matches!(
            report.integration.launcher,
            collection::Launcher::Lutris
                | collection::Launcher::Heroic
                | collection::Launcher::Faugus
        ) && report.integration.installation == collection::InstallationKind::Native
        {
            let _ = writeln!(
                out,
                "  Enable launcher wrapper: gsadvisor profile enable-launcher {}",
                report.game.key
            );
        }
        if let Some(cmd) = &launch.gsa_setup_command {
            let label = launch
                .gsa_setup_label
                .as_deref()
                .unwrap_or("One-time launcher setup");
            let _ = writeln!(out, "  Setup ({label}): {cmd}");
        }
        if let Some(note) = &launch.gsa_setup_note {
            let _ = writeln!(out, "  Note: {note}");
        }
    }

    let mut global_flags = Vec::new();
    let mut game_flags = Vec::new();
    let mut baseline_items = Vec::new();
    for item in &launch.profile_items {
        if item.action == ProfileAction::Keep {
            let label = match &item.value {
                Some(val) => format!("{}={val}", item.name),
                None => item.name.clone(),
            };
            baseline_items.push(label);
            continue;
        }
        let target = match item.scope {
            ProfileScopeAdvice::GlobalDefault => &mut global_flags,
            ProfileScopeAdvice::PerGameOnly => &mut game_flags,
        };
        if GsaWrapper::from_name(&item.name).is_some() {
            match item.action {
                ProfileAction::Enable => target.push(format!("--wrapper {}", item.name)),
                ProfileAction::Disable => target.push(format!("--disable-wrapper {}", item.name)),
                ProfileAction::Keep => {}
            }
        } else {
            match (item.action, &item.value) {
                (ProfileAction::Enable | ProfileAction::Disable, Some(val)) => {
                    target.push(format!("--env {}", shell_quote_assignment(&item.name, val)));
                }
                (ProfileAction::Disable, None) => {
                    target.push(format!("--unset {}", item.name));
                }
                _ => {}
            }
        }
    }

    if !global_flags.is_empty() {
        let _ = writeln!(
            out,
            "  Global defaults: gsadvisor profile set --global {}",
            global_flags.join(" ")
        );
    }
    if !game_flags.is_empty() {
        let _ = writeln!(
            out,
            "  Per-game overrides: gsadvisor profile set {} {}",
            report.game.key,
            game_flags.join(" ")
        );
    }
    if global_flags.is_empty() && game_flags.is_empty() && !baseline_items.is_empty() {
        let _ = writeln!(
            out,
            "  Verified baseline (no changes needed): {}",
            baseline_items.join(", ")
        );
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamesetupadvisor::{
        advice,
        collection::{
            ChainStatus, HostCapabilities, InstallationKind, Instance, IntegrationPolicy, Launcher,
            Method, Observation, Wrapper, graphics_config, pacing::Selection,
        },
        guard::GuardState,
        model::{AnalysisStatus, FactKind, GpuVendor},
    };

    fn sample_actionable_report(
        launcher: Launcher,
        gsa_active: bool,
    ) -> collection::AutomaticReport {
        let key = match launcher {
            Launcher::Steam => "steam-native-999999-0123456789ab",
            Launcher::Lutris => "lutris-native-0123456789ab",
            Launcher::Heroic => "heroic-native-0123456789ab",
            Launcher::Faugus => "faugus-native-0123456789ab",
            Launcher::Manual => "manual-0123456789ab",
        };
        let instance_id = match launcher {
            Launcher::Steam => "steam-native",
            Launcher::Lutris => "lutris-native",
            Launcher::Heroic => "heroic-native",
            Launcher::Faugus => "faugus-native",
            Launcher::Manual => "manual",
        };
        let source_name = match launcher {
            Launcher::Lutris => "lutris.game",
            _ => "steam.launch_options",
        };
        let mut observations = vec![Observation {
            source: source_name.into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        }];
        if launcher == Launcher::Lutris {
            observations.push(Observation {
                source: "lutris.library_index".into(),
                method: Method::Index,
                kind: FactKind::Configured,
                sha256: Some("1".repeat(64)),
            });
        }
        let execution_source = match launcher {
            Launcher::Lutris => "lutris.library.runner",
            _ => "steam.compatibility",
        };
        let launcher_configuration = (launcher == Launcher::Lutris).then(|| {
            collection::launcher_config::LauncherConfiguration {
                environment_order: collection::launcher_config::EnvironmentOrder::LutrisCascade,
                wine: None,
                complete: true,
                launch_unresolved: false,
                controls: vec![],
            }
        });
        let mut r = collection::AutomaticReport {
            schema_version: collection::AutomaticSchemaVersion::V2,
            envelope: collection::AutomaticEnvelope::AutomaticAssessment,
            tool: Tool::Gamesetupadvisor,
            tool_version: VERSION.into(),
            status: AnalysisStatus::Partial,
            game: collection::GameSummary {
                key: key.into(),
                title: "Demo".into(),
                instance: instance_id.into(),
                build: None,
            },
            integration: Instance {
                id: instance_id.into(),
                launcher,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Auto,
                detected: true,
                format: "fixture".into(),
            },
            level1_while_running: RunningPolicy::Block,
            guard: gamesetupadvisor::guard::GuardSummary {
                state: GuardState::Completed,
                reason: None,
                transitions: vec![],
                partial_insight_processes: 0,
                poll_ms: 100,
                stale_ms: 250,
                maximum_scan_ms: 1,
                insight: None,
            },
            facts: LaunchProfile::default(),
            launch_chain: collection::LaunchChain {
                status: ChainStatus::Supported,
                wrappers: if gsa_active {
                    vec![Wrapper::GsaRun]
                } else {
                    vec![]
                },
                ..Default::default()
            },
            runner_selection: None,
            execution: Some(collection::Execution {
                platform: collection::LaunchPlatform::Windows,
                compatibility: collection::CompatibilityKind::WindowsCompatibility,
                source: Some(execution_source.into()),
                steam_runtime: None,
            }),
            setting_sources: Default::default(),
            environment_layers: vec![],
            goverlay_profiles: vec![],
            system: collection::System {
                gpus: vec![collection::Gpu {
                    vendor: GpuVendor::Amd,
                    pci_device: "744c".into(),
                    name: None,
                    driver: Some("amdgpu".into()),
                    driver_version: None,
                }],
                host_capabilities: Some(HostCapabilities {
                    ntsync_device: true,
                    ..Default::default()
                }),
                ..Default::default()
            },
            pacing: vec![],
            graphics_configuration: vec![],
            proton_configuration: vec![],
            launcher_configuration,
            wrapper_files: vec![],
            session_log: None,
            controllers: None,
            target_fps: None,
            maximum_fps: false,
            configured_tools: Default::default(),
            cyberpunk: None,
            game_declarations: Default::default(),
            observations,
            binaries: vec![],
            nvapi: collection::NvapiReport {
                catalog_version: "0.2.1".into(),
                catalog_sha256: "0".repeat(64),
                reference_release: "0.7.1".into(),
                copies: vec![],
                declarations: Default::default(),
                features: vec![],
                effective_copy: gamesetupadvisor::inspection::Unknown::Unknown,
                runtime_use: gamesetupadvisor::inspection::Unknown::Unknown,
                recommendation: Recommendation::InsufficientBasis,
            },
            coverage: vec![],
            settings: vec![],
            sources: vec![],
            knowledge_version: "0.4.0".into(),
            knowledge_sha256: String::new(),
            advice_context: Some(advice::Context {
                steam_app_id: Some(999_999),
                environment: Default::default(),
                proton_options_checked: true,
            }),
            advice: None,
            runner_components: vec![],
            runner_app_defaults: None,
            local_protonfixes: vec![],
            runner_capabilities: Some(collection::RunnerCapabilities {
                script_scanned: true,
                supported_vars: vec!["PROTON_USE_NTSYNC".into()],
            }),
            anti_cheat_hints: vec![],
            mod_hygiene: None,
            d3d12_crash_evidence: None,
        };
        let origin = match launcher {
            Launcher::Lutris => gamesetupadvisor::collection::pacing::Origin::LutrisGame,
            _ => gamesetupadvisor::collection::pacing::Origin::SteamLaunchOptions,
        };
        r.graphics_configuration.push(graphics_config::Declaration {
            key: graphics_config::Key::from_name("MESA_SHADER_CACHE_DISABLE").unwrap(),
            value: Some("true".into()),
            origin: Some(origin),
            selection: Selection::Configured,
            issue: None,
        });
        r.advice = Some(advice::assess(&r, false).unwrap());
        r
    }

    #[test]
    fn quick_apply_text_emits_steam_and_lutris_commands() {
        let steam_inactive = sample_actionable_report(Launcher::Steam, false);
        let text = quick_apply_text(&steam_inactive).expect("expected quick-apply section");
        assert!(text.contains("Suggested Quick-Apply (gsa-run):"));
        assert!(text.contains("not detected in launch chain"));
        assert!(text.contains("%command%"));
        assert!(text.contains("gsadvisor profile set --global"));
        assert!(text.contains("PROTON_USE_NTSYNC=1"));
        assert!(text.contains("gsadvisor profile set steam-native-999999-0123456789ab"));
        assert!(text.contains("MESA_SHADER_CACHE_DISABLE=false"));

        let lutris_inactive = sample_actionable_report(Launcher::Lutris, false);
        let ltext = quick_apply_text(&lutris_inactive).expect("expected quick-apply section");
        assert!(ltext.contains("gsadvisor profile enable-launcher lutris-native-0123456789ab"));

        let steam_active = sample_actionable_report(Launcher::Steam, true);
        let atext = quick_apply_text(&steam_active).expect("expected quick-apply section");
        assert!(atext.contains("active in launch chain"));
        assert!(!atext.contains("Setup ("));
    }

    #[test]
    fn quick_apply_text_returns_none_without_advice() {
        let mut r = sample_actionable_report(Launcher::Steam, false);
        r.advice = None;
        assert!(quick_apply_text(&r).is_none());
    }
}
