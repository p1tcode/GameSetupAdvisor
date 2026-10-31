use clap::{Arg, ArgAction, ArgMatches, Command, error::ErrorKind};
use gamesetupadvisor::{DISPLAY_NAME, TOOL_ID, VERSION};
use gamesetupadvisor::{
    launch,
    model::*,
    privacy::PrivatePath,
    reports, rules,
    storage::Registry,
    versions::{Revision, VersionLabel},
};
use std::{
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
    if arguments
        .first()
        .is_some_and(|arg| arg == gamesetupadvisor::inspection::worker::WORKER_FLAG)
    {
        let Some(arguments) = arguments[1..]
            .iter()
            .map(|arg| arg.to_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
        else {
            std::process::exit(1);
        };
        std::process::exit(gamesetupadvisor::inspection::worker::entry(&arguments));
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

fn command() -> Command {
    let json = || {
        Arg::new("json")
            .long("json")
            .action(ArgAction::SetTrue)
            .help("Emit language-neutral JSON")
    };
    let id = || {
        Arg::new("id")
            .required(true)
            .help("Non-sensitive ID: lowercase letters, digits, '-' and '_'")
    };
    let profile = || {
        Arg::new("profile")
            .long("profile")
            .default_value("default")
            .help("Named launch profile (same ID syntax)")
    };
    let option = |name: &'static str, help: &'static str| Arg::new(name).long(name).help(help);
    Command::new(TOOL_ID)
        .display_name(DISPLAY_NAME)
        .version(VERSION)
        .long_version(LONG_VERSION)
        .about("Read-only, per-game setup advice for Linux®")
        .after_help(concat!(
            "Evaluate stored facts or explicitly inspect selected PE files. Draft rules produce no recommendations.\n",
            "The short command alias is gsadvisor.\n\n",
            "Linux® is the registered trademark of Linus Torvalds ",
            "in the U.S. and other countries."
        ))
        .arg_required_else_help(true)
        .subcommand_required(true)
        .subcommand(Command::new("register").about("Store manual inputs in this tool's private XDG configuration")
            .arg(id()).arg(profile())
            .arg(option("path", "Absolute game path; registration stores it without inspection").required(true))
            .arg(option("launch-options", "Literal VAR=value prefixes followed by %command%; never executed"))
            .arg(option("env", "Inherited KEY=VALUE; repeatable; launch-option assignments take precedence").action(ArgAction::Append))
            .arg(option("runner-family", "valve_proton, cachyos_proton or unknown"))
            .arg(option("runner-version", "Version label; unknown formats remain unknown"))
            .arg(option("runner-revision", "Exact 40-character lowercase Git commit, if known"))
            .arg(option("vkd3d-revision", "Exact low-latency fork commit, if known"))
            .arg(option("graphics-api", "d3d11, d3d12, vulkan or unknown"))
            .arg(option("gpu-vendor", "nvidia, amd, intel, other or unknown; manual declaration only"))
            .arg(option("frame-generation", "disabled, dlss, fsr, external or unknown"))
            .arg(option("low-latency-component", "present, absent or unknown; declares included files, not use"))
            .arg(option("low-latency-integration", "present, absent or unknown; requires the fork's game-side API/marker contract")))
        .subcommand(Command::new("list").about("List manually registered game IDs").arg(json()))
        .subcommand(Command::new("check").about("Assess a registration using only its stored inputs").arg(id()).arg(profile()).arg(json()))
        .subcommand(Command::new("inspect").about("Statically inspect explicit PE files while the game is stopped")
            .arg(id()).arg(profile()).arg(json())
            .arg(option("file", "Relative DLL/EXE selection; repeatable, maximum 32; no symlinks").required(true).action(ArgAction::Append)))
        .subcommand(Command::new("schema").about("Print a report JSON Schema")
            .arg(Arg::new("inspection").long("inspection").action(ArgAction::SetTrue)))
}

fn execute(matches: &ArgMatches) -> Result<i32, (i32, &'static str)> {
    let (name, args) = matches.subcommand().expect("subcommand required");
    if name == "schema" {
        let schema = if args.get_flag("inspection") {
            gamesetupadvisor::inspection::schema()
        } else {
            reports::schema()
        };
        let text = serde_json::to_string_pretty(&schema)
            .map_err(|_| (1, "Cannot render report schema."))?;
        emit(&(text + "\n"))?;
        return Ok(0);
    }
    let registry = Registry::from_environment().map_err(usage)?;
    match name {
        "register" => {
            let registration = registration(args).map_err(usage)?;
            registry.register(&registration).map_err(usage)?;
            emit(&format!(
                "Registered {} (profile {}).\n",
                registration.id, registration.profile_id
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
        "cachyos_proton" => ComponentFamily::CachyosProton,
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
