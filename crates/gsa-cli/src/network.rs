use super::{emit, get, usage};
use clap::{Arg, ArgAction, ArgMatches, Command};
use gsa_collect::{
    collection,
    network::{
        CurlTransport, NetworkPreferences, ProtonDbResult, UpstreamProtonfixResult,
        load_preferences, lookup_online, save_preferences,
    },
};
use gsa_workspace::links::{WorkspaceLinks, build_links};
use serde::Serialize;
use std::fmt::Write;

pub(super) fn command() -> Command {
    let json = || {
        Arg::new("json")
            .long("json")
            .action(ArgAction::SetTrue)
            .help("Emit JSON")
    };
    Command::new("network")
        .about("Manage opt-in network preferences and look up ProtonDB / upstream umu-protonfixes")
        .after_help(concat!(
            "Network lookups are strictly opt-in and off by default.\n",
            "Preferences are stored in $XDG_CONFIG_HOME/gamesetupadvisor/network.json.\n",
            "When disabled, zero network requests or curl calls are executed unless --online is passed."
        ))
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(Command::new("status").about("Show current opt-in network preference").arg(json()))
        .subcommand(Command::new("enable").about("Enable opt-in online lookups in network.json").arg(json()))
        .subcommand(Command::new("disable").about("Disable opt-in online lookups in network.json").arg(json()))
        .subcommand(
            Command::new("lookup")
                .about("Look up ProtonDB summary and upstream umu-protonfixes for a discovered game")
                .arg(
                    Arg::new("id")
                        .required(true)
                        .value_name("GAME_KEY")
                        .help("Exact game key printed by discover"),
                )
                .arg(
                    Arg::new("online")
                        .long("online")
                        .action(ArgAction::SetTrue)
                        .help("Explicit one-shot opt-in for this lookup even when network.json is disabled"),
                )
                .arg(json()),
        )
}

#[derive(Serialize)]
struct LookupLinksJson {
    protondb_url: String,
    pcgamingwiki_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    upstream_protonfixes_url: Option<String>,
}

#[derive(Serialize)]
struct NetworkLookupJson {
    game_key: String,
    opted_in: bool,
    #[serde(flatten)]
    lookup: gsa_collect::network::OnlineLookupResult,
    links: LookupLinksJson,
}

fn format_prefs_text(prefs: &NetworkPreferences) -> String {
    format!(
        "Online lookups: {} (schema v{})\n",
        if prefs.enabled { "enabled" } else { "disabled" },
        prefs.schema_version
    )
}

fn format_lookup_text(
    game_key: &str,
    links: &WorkspaceLinks,
    res: &gsa_collect::network::OnlineLookupResult,
) -> String {
    let mut out = format!("Online lookup — {game_key}\n");
    if let Some(app_id) = res.app_id {
        let _ = writeln!(out, "  Steam AppID: {app_id}");
    }
    if let Some(note) = &res.note {
        let _ = writeln!(out, "  Note: {note}");
    }
    if let Some(pdb) = &res.protondb {
        match pdb {
            ProtonDbResult::Found(summary) => {
                let _ = write!(out, "  ProtonDB tier: {}", summary.tier);
                if let Some(score) = summary.score {
                    let _ = write!(out, " | score: {score:.2}");
                }
                if let Some(total) = summary.total {
                    let _ = write!(out, " | reports: {total}");
                }
                if let Some(conf) = &summary.confidence {
                    let _ = write!(out, " | confidence: {conf}");
                }
                if let Some(trend) = &summary.trending_tier {
                    let _ = write!(out, " | trending: {trend}");
                }
                if let Some(best) = &summary.best_reported_tier {
                    let _ = write!(out, " | best: {best}");
                }
                out.push('\n');
            }
            ProtonDbResult::NotFound => {
                out.push_str("  ProtonDB: no summary found (404)\n");
            }
            ProtonDbResult::Error(err) => {
                let _ = writeln!(out, "  ProtonDB: lookup error ({err})");
            }
        }
    }
    if let Some(fix) = &res.upstream_protonfix {
        match fix {
            UpstreamProtonfixResult::Found(summary) => {
                let mut parts = Vec::new();
                if !summary.vkd3d_config_tokens.is_empty() {
                    parts.push(format!(
                        "VKD3D_CONFIG=[{}]",
                        summary.vkd3d_config_tokens.join(",")
                    ));
                }
                if !summary.env_vars.is_empty() {
                    let vars = summary
                        .env_vars
                        .iter()
                        .map(|e| format!("{}={}", e.key, e.value))
                        .collect::<Vec<_>>()
                        .join(", ");
                    parts.push(format!("env: {vars}"));
                }
                if !summary.protontricks.is_empty() {
                    parts.push(format!("protontricks: {}", summary.protontricks.join(", ")));
                }
                if !summary.winedll_overrides.is_empty() {
                    parts.push(format!("winedll: {}", summary.winedll_overrides.join(", ")));
                }
                if !summary.flags.is_empty() {
                    parts.push(format!("flags: {}", summary.flags.join(", ")));
                }
                if parts.is_empty() {
                    parts.push(if summary.has_fix {
                        "gamefix script present".into()
                    } else {
                        "no recognized workarounds".into()
                    });
                }
                let _ = writeln!(out, "  Upstream umu-protonfixes: {}", parts.join(" | "));
            }
            UpstreamProtonfixResult::NotFound => {
                out.push_str("  Upstream umu-protonfixes: none found (404)\n");
            }
            UpstreamProtonfixResult::Error(err) => {
                let _ = writeln!(out, "  Upstream umu-protonfixes: lookup error ({err})");
            }
        }
    }
    let _ = writeln!(out, "  {}: {}", links.protondb_label, links.protondb_url);
    let _ = writeln!(
        out,
        "  {}: {}",
        links.pcgamingwiki_label, links.pcgamingwiki_url
    );
    if let Some(url) = &links.upstream_protonfixes_url {
        let _ = writeln!(out, "  Upstream umu-protonfixes: {url}");
    }
    out
}

pub(super) fn execute(args: &ArgMatches) -> Result<i32, (i32, String)> {
    let (sub, sub_args) = args
        .subcommand()
        .ok_or_else(|| (2, "Missing network subcommand.".to_owned()))?;
    let json_flag = sub_args.get_flag("json");
    match sub {
        "status" => {
            let prefs = load_preferences().map_err(|e| (1, e.to_string()))?;
            let out = if json_flag {
                serde_json::to_string_pretty(&prefs)
                    .map(|s| s + "\n")
                    .map_err(|_| (1, "Cannot render network preferences.".to_owned()))?
            } else {
                format_prefs_text(&prefs)
            };
            emit(&out).map_err(|(c, m)| (c, m.to_owned()))?;
            Ok(0)
        }
        "enable" | "disable" => {
            let prefs = NetworkPreferences {
                schema_version: 1,
                enabled: sub == "enable",
            };
            save_preferences(&prefs).map_err(|e| (1, e.to_string()))?;
            let out = if json_flag {
                serde_json::to_string_pretty(&prefs)
                    .map(|s| s + "\n")
                    .map_err(|_| (1, "Cannot render network preferences.".to_owned()))?
            } else {
                format_prefs_text(&prefs)
            };
            emit(&out).map_err(|(c, m)| (c, m.to_owned()))?;
            Ok(0)
        }
        "lookup" => {
            let prefs = load_preferences().map_err(|e| (1, e.to_string()))?;
            let opted_in = prefs.enabled || sub_args.get_flag("online");
            if !opted_in {
                return Err((
                    2,
                    "Online lookups are disabled. Run 'gsadvisor network enable' or pass '--online' to opt in for this lookup.".to_owned(),
                ));
            }
            let game_key = get(sub_args, "id");
            let (games, _) = collection::discover().map_err(|e| {
                let (c, m) = usage(e);
                (c, m.to_owned())
            })?;
            let game = games.iter().find(|g| g.key == game_key).ok_or((
                2,
                "Game key not found. Run discover and copy an exact GAME key.".to_owned(),
            ))?;
            let app_id = game.steam_app_id();
            let links = build_links(app_id, &game.title);
            let res = lookup_online(&CurlTransport::new(), opted_in, app_id)
                .map_err(|e| (1, e.to_string()))?;
            let out = if json_flag {
                let payload = NetworkLookupJson {
                    game_key: game.key.clone(),
                    opted_in,
                    lookup: res,
                    links: LookupLinksJson {
                        protondb_url: links.protondb_url,
                        pcgamingwiki_url: links.pcgamingwiki_url,
                        upstream_protonfixes_url: links.upstream_protonfixes_url,
                    },
                };
                serde_json::to_string_pretty(&payload)
                    .map(|s| s + "\n")
                    .map_err(|_| (1, "Cannot render online lookup result.".to_owned()))?
            } else {
                format_lookup_text(&game.key, &links, &res)
            };
            emit(&out).map_err(|(c, m)| (c, m.to_owned()))?;
            Ok(0)
        }
        _ => unreachable!("clap network subcommand"),
    }
}
