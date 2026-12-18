use super::{
    format::{CellTone, TableCell, render_table, should_use_color},
    get,
};
use clap::{Arg, ArgAction, ArgMatches, Command};
use gsa_actions::system_fix::{
    AdminApplyAvailability, ApplyTiming, FixBackend, HostSystemEnv, SystemFixKind,
    SystemFixOutcome, SystemFixPlan, build_plan, execute_plan,
};
use serde::Serialize;
use std::fmt::Write as _;

const ALL_FIXES: [(SystemFixKind, &str); 3] = [
    (SystemFixKind::VmMaxMapCount, "vm-max-map-count"),
    (SystemFixKind::SplitLockMitigate, "split-lock-mitigate"),
    (SystemFixKind::RlimitNofile, "rlimit-nofile"),
];

pub(super) fn command() -> Command {
    Command::new("system-fix")
        .about("Inspect or apply allowlisted OS-level sysctl/rlimit drop-in fixes")
        .after_help(concat!(
            "Opt-in only; never invoked automatically by discover or analyze.\n",
            "Without --apply (or with --dry-run), prints the exact drop-in plan and manual/undo commands.\n",
            "With --apply, writes only the allowlisted drop-in via pkexec.\n",
            "Exit 0: success; 1: elevation cancelled/failed; 2: unavailable/invalid usage."
        ))
        .arg(
            Arg::new("fix")
                .value_name("FIX")
                .value_parser(["vm-max-map-count", "split-lock-mitigate", "rlimit-nofile"])
                .required_unless_present("list")
                .conflicts_with("list")
                .help("System fix identifier"),
        )
        .arg(
            Arg::new("list")
                .long("list")
                .action(ArgAction::SetTrue)
                .conflicts_with_all(["fix", "dry-run", "apply"])
                .help("List available/applicable system fixes and admin-apply availability"),
        )
        .arg(
            Arg::new("dry-run")
                .long("dry-run")
                .action(ArgAction::SetTrue)
                .help("Preview the drop-in plan without elevating or modifying files"),
        )
        .arg(
            Arg::new("apply")
                .long("apply")
                .action(ArgAction::SetTrue)
                .help("Apply the allowlisted drop-in via pkexec (never automatic)"),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .action(ArgAction::SetTrue)
                .help("Emit language-neutral JSON"),
        )
}

fn parse_fix_kind(raw: &str) -> Result<(SystemFixKind, &'static str), (i32, String)> {
    ALL_FIXES
        .iter()
        .find(|(_, id)| *id == raw)
        .copied()
        .ok_or_else(|| {
            (
                2,
                format!(
                    "Unknown system fix '{raw}'. Expected vm-max-map-count, split-lock-mitigate, or rlimit-nofile."
                ),
            )
        })
}

const fn backend_label(backend: FixBackend) -> &'static str {
    match backend {
        FixBackend::Sysctl => "sysctl",
        FixBackend::SystemdNofile => "systemd-nofile",
        FixBackend::PamNofile => "pam-nofile",
        FixBackend::ManualOnly => "manual-only",
    }
}

const fn timing_label(timing: ApplyTiming) -> &'static str {
    match timing {
        ApplyTiming::Immediate => "immediate",
        ApplyTiming::RequiresReboot => "requires reboot",
        ApplyTiming::RequiresRelogin => "requires relogin",
    }
}

#[derive(Serialize)]
struct SystemFixPlanEntry {
    id: &'static str,
    #[serde(flatten)]
    plan: SystemFixPlan,
}

#[derive(Serialize)]
struct SystemFixListOutput {
    env: HostSystemEnv,
    fixes: Vec<SystemFixPlanEntry>,
}

#[derive(Serialize)]
struct SystemFixPlanOutput {
    id: &'static str,
    dry_run: bool,
    #[serde(flatten)]
    plan: SystemFixPlan,
}

#[derive(Serialize)]
struct SystemFixApplyOutput {
    id: &'static str,
    outcome: SystemFixOutcome,
}

pub(super) fn execute(args: &ArgMatches) -> Result<i32, (i32, String)> {
    let env = HostSystemEnv::detect();
    let mut stdout = std::io::stdout().lock();
    execute_with_env(args, &env, execute_plan, &mut stdout)
}

fn write_out(out: &mut dyn std::io::Write, text: &str) -> Result<(), (i32, String)> {
    out.write_all(text.as_bytes())
        .map_err(|_| (1, "Cannot write output.".to_owned()))
}

fn write_json(out: &mut dyn std::io::Write, value: &impl Serialize) -> Result<(), (i32, String)> {
    let text = serde_json::to_string_pretty(value)
        .map(|s| s + "\n")
        .map_err(|_| (1, "Cannot render system-fix output.".to_owned()))?;
    write_out(out, &text)
}

fn render_plan_text(id: &str, plan: &SystemFixPlan, dry_run: bool) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "System fix: {id} — {}", plan.title);
    let _ = writeln!(
        out,
        "Backend: {} | Timing: {}",
        backend_label(plan.backend),
        timing_label(plan.timing)
    );
    match &plan.admin_apply {
        AdminApplyAvailability::Available => {
            out.push_str("Admin apply (--apply via pkexec): available\n");
        }
        AdminApplyAvailability::Unavailable(reason) => {
            let _ = writeln!(
                out,
                "Admin apply (--apply via pkexec): unavailable ({reason})"
            );
        }
    }
    let _ = writeln!(out, "Why manual: {}", plan.why_manual);
    if plan.files.is_empty() {
        out.push_str("Drop-in files: none (declarative/manual configuration)\n");
    } else {
        out.push_str("Drop-in files:\n");
        for file in &plan.files {
            let _ = writeln!(out, "  Path: {}", file.path);
            for line in file.contents.lines() {
                let _ = writeln!(out, "    {line}");
            }
        }
    }
    let _ = writeln!(out, "{}: {}", plan.copy_label, plan.copy_command);
    let _ = writeln!(out, "Undo command: {}", plan.undo_command);
    if dry_run {
        out.push_str("(dry-run: no files modified; pass --apply to elevate via pkexec)\n");
    }
    out
}

fn render_list_text(env: &HostSystemEnv, fixes: &[SystemFixPlanEntry]) -> String {
    let rows: Vec<Vec<TableCell>> = fixes
        .iter()
        .map(|entry| {
            let (apply_label, tone) = match entry.plan.admin_apply {
                AdminApplyAvailability::Available => ("available", CellTone::Positive),
                AdminApplyAvailability::Unavailable(_) => ("unavailable", CellTone::Warning),
            };
            let targets = if entry.plan.files.is_empty() {
                "manual".to_owned()
            } else {
                entry
                    .plan
                    .files
                    .iter()
                    .map(|f| f.path)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            vec![
                TableCell::plain(entry.id),
                TableCell::plain(backend_label(entry.plan.backend)),
                TableCell::plain(timing_label(entry.plan.timing)),
                TableCell::styled(apply_label, tone),
                TableCell::plain(targets),
            ]
        })
        .collect();
    let mut out = render_table(
        &["FIX", "BACKEND", "TIMING", "ADMIN APPLY", "DROP-IN PATHS"],
        &rows,
        should_use_color(),
    );
    let _ = writeln!(
        out,
        "\nHost environment: systemd={} | limits.d={} | sysctl={} | pkexec={} | flatpak={} | steamos={} | nixos={} | ostree={}",
        env.has_systemd,
        env.has_limits_d,
        env.has_sysctl,
        env.pkexec_path.is_some(),
        env.is_flatpak,
        env.is_steamos,
        env.is_nixos,
        env.is_ostree
    );
    for entry in fixes {
        out.push('\n');
        let _ = writeln!(out, "[{}]", entry.id);
        let _ = writeln!(
            out,
            "  {}: {}",
            entry.plan.copy_label, entry.plan.copy_command
        );
        let _ = writeln!(out, "  Undo: {}", entry.plan.undo_command);
        if let AdminApplyAvailability::Unavailable(reason) = entry.plan.admin_apply {
            let _ = writeln!(out, "  Admin apply note: {reason}");
        }
    }
    out
}

fn execute_with_env(
    args: &ArgMatches,
    env: &HostSystemEnv,
    apply_fn: impl FnOnce(&SystemFixPlan) -> SystemFixOutcome,
    out: &mut dyn std::io::Write,
) -> Result<i32, (i32, String)> {
    let json = args.get_flag("json");
    if args.get_flag("list") {
        let fixes: Vec<SystemFixPlanEntry> = ALL_FIXES
            .iter()
            .map(|&(kind, id)| SystemFixPlanEntry {
                id,
                plan: build_plan(kind, env),
            })
            .collect();
        tracing::debug!(count = fixes.len(), "listed system-fix plans");
        if json {
            let payload = SystemFixListOutput {
                env: env.clone(),
                fixes,
            };
            write_json(out, &payload)?;
        } else {
            write_out(out, &render_list_text(env, &fixes))?;
        }
        return Ok(0);
    }

    let raw_fix = get(args, "fix");
    let (kind, id) = parse_fix_kind(raw_fix)?;
    let plan = build_plan(kind, env);
    let apply = args.get_flag("apply");
    let dry_run = args.get_flag("dry-run") || !apply;

    if dry_run {
        tracing::debug!(fix = id, "previewed system-fix plan");
        if json {
            let payload = SystemFixPlanOutput {
                id,
                dry_run: true,
                plan,
            };
            write_json(out, &payload)?;
        } else {
            write_out(out, &render_plan_text(id, &plan, true))?;
        }
        return Ok(0);
    }

    if let AdminApplyAvailability::Unavailable(reason) = plan.admin_apply {
        tracing::warn!(fix = id, "system-fix apply rejected: unavailable");
        return Err((2, reason.to_owned()));
    }

    tracing::info!(fix = id, "applying system-fix via pkexec");
    let outcome = apply_fn(&plan);
    match outcome {
        SystemFixOutcome::Applied { ref message } => {
            if json {
                write_json(
                    out,
                    &SystemFixApplyOutput {
                        id,
                        outcome: outcome.clone(),
                    },
                )?;
            } else {
                write_out(out, &format!("{message}\n"))?;
            }
            Ok(0)
        }
        SystemFixOutcome::Cancelled => {
            if json {
                write_json(out, &SystemFixApplyOutput { id, outcome })?;
                Ok(1)
            } else {
                Err((1, "Administrator authentication was cancelled.".to_owned()))
            }
        }
        SystemFixOutcome::AuthFailed { ref detail } => {
            if json {
                let msg_outcome = SystemFixApplyOutput {
                    id,
                    outcome: outcome.clone(),
                };
                write_json(out, &msg_outcome)?;
                Ok(1)
            } else {
                Err((1, detail.clone()))
            }
        }
        SystemFixOutcome::Failed {
            step,
            ref detail,
            rolled_back,
        } => {
            let code = if step == "Pre-flight check" { 2 } else { 1 };
            if json {
                write_json(
                    out,
                    &SystemFixApplyOutput {
                        id,
                        outcome: outcome.clone(),
                    },
                )?;
                Ok(code)
            } else {
                Err((
                    code,
                    format!(
                        "{step} failed: {detail}{}",
                        if rolled_back { " (rolled back)" } else { "" }
                    ),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mock_env(available: bool) -> HostSystemEnv {
        HostSystemEnv {
            is_flatpak: false,
            is_nixos: false,
            is_steamos: false,
            is_ostree: false,
            has_systemd: true,
            has_limits_d: true,
            pkexec_path: available.then(|| PathBuf::from("/usr/bin/pkexec")),
            has_sysctl: true,
            has_vm_max_map_count_knob: true,
            has_split_lock_knob: true,
        }
    }

    #[test]
    fn list_and_dry_run_preview_without_invoking_apply() {
        let env = mock_env(false);
        let list_matches = command()
            .try_get_matches_from(["system-fix", "--list", "--json"])
            .unwrap();
        let mut buf = Vec::new();
        assert_eq!(
            execute_with_env(
                &list_matches,
                &env,
                |_| panic!("must not apply on --list"),
                &mut buf
            )
            .unwrap(),
            0
        );
        let list_json: serde_json::Value = serde_json::from_slice(&buf).unwrap();
        assert_eq!(list_json["fixes"].as_array().unwrap().len(), 3);

        for fix in ["vm-max-map-count", "split-lock-mitigate", "rlimit-nofile"] {
            let dry_matches = command()
                .try_get_matches_from(["system-fix", fix, "--dry-run", "--json"])
                .unwrap();
            let mut dbuf = Vec::new();
            assert_eq!(
                execute_with_env(
                    &dry_matches,
                    &env,
                    |_| panic!("must not apply on --dry-run"),
                    &mut dbuf
                )
                .unwrap(),
                0
            );
            let plan_json: serde_json::Value = serde_json::from_slice(&dbuf).unwrap();
            assert_eq!(plan_json["id"], fix);
            assert_eq!(plan_json["dry_run"], true);

            let default_matches = command().try_get_matches_from(["system-fix", fix]).unwrap();
            let mut tbuf = Vec::new();
            assert_eq!(
                execute_with_env(
                    &default_matches,
                    &env,
                    |_| panic!("must not apply without --apply"),
                    &mut tbuf
                )
                .unwrap(),
                0
            );
            assert!(String::from_utf8(tbuf).unwrap().contains("dry-run"));
        }
    }

    #[test]
    fn apply_fails_closed_with_exit_2_when_unavailable_or_pkexec_missing() {
        let unavailable_env = mock_env(false);
        let matches = command()
            .try_get_matches_from(["system-fix", "vm-max-map-count", "--apply"])
            .unwrap();
        let mut buf = Vec::new();
        let err = execute_with_env(
            &matches,
            &unavailable_env,
            |_| panic!("unavailable plan must fail before execute_plan"),
            &mut buf,
        )
        .unwrap_err();
        assert_eq!(err.0, 2);
        assert!(err.1.contains("pkexec"));

        let available_env = mock_env(true);
        let cancelled = execute_with_env(
            &matches,
            &available_env,
            |_| SystemFixOutcome::Cancelled,
            &mut buf,
        )
        .unwrap_err();
        assert_eq!(cancelled.0, 1);

        let applied = execute_with_env(
            &matches,
            &available_env,
            |_| SystemFixOutcome::Applied {
                message: "ok".into(),
            },
            &mut buf,
        )
        .unwrap();
        assert_eq!(applied, 0);
        assert_eq!(String::from_utf8(buf).unwrap(), "ok\n");
    }
}
