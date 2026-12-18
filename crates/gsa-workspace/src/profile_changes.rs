//! Toolkit-independent transactional change sets, staged review context, and
//! undo snapshots for `gsa-run` launch profiles and opt-in launcher wiring.

use crate::{ProfileAction, ProfileItem, ProfileScopeAdvice};
use gsa_actions::launcher_setup::{
    LauncherSetupOutcome, LauncherTarget, LauncherWriteScope, enable_gsa_run,
    restore_launcher_backup,
};
use gsa_launch::{
    launch_profile::{
        ApplyOperation, GsaApplyOutcome, GsaApplyPlan, GsaLaunchProfile, GsaLookupEntry,
        GsaProfileStore, GsaWrapper, apply_plan_with_lookup,
    },
    tweak_catalog::StagedProfileDraft,
};

#[derive(Clone, Debug, Default)]
pub struct ApplyOutcome {
    pub profile: Option<GsaApplyOutcome>,
    pub launcher: Option<LauncherSetupOutcome>,
    pub launcher_reverted: bool,
    pub is_undo: bool,
}

/// Snapshot captured before any transactional profile/launcher write so `"Undo"` can cleanly
/// restore previous Global and per-game profiles (plus launcher backup).
#[derive(Clone, Debug)]
pub struct UndoSnapshot {
    pub store: GsaProfileStore,
    pub game_key: Option<String>,
    pub had_global_ops: bool,
    pub prev_global: Option<GsaLaunchProfile>,
    pub had_game_ops: bool,
    pub prev_game: Option<GsaLaunchProfile>,
    pub launcher_undo: Option<(LauncherTarget, LauncherWriteScope)>,
}

impl UndoSnapshot {
    pub fn restore(self) -> Result<(), String> {
        if self.had_global_ops {
            match self.prev_global {
                Some(ref prev) => {
                    self.store.save_global(prev)?;
                }
                None => {
                    let _ = self.store.delete_global()?;
                }
            }
        }
        if self.had_game_ops
            && let Some(ref key) = self.game_key
        {
            match self.prev_game {
                Some(ref prev) => {
                    self.store.save_game(key, prev)?;
                }
                None => {
                    let _ = self.store.delete_game(key)?;
                }
            }
        }
        if let Some((ref target, scope)) = self.launcher_undo {
            let _ = restore_launcher_backup(target, scope)?;
        }
        tracing::info!(
            had_global = self.had_global_ops,
            had_game = self.had_game_ops,
            had_launcher = self.launcher_undo.is_some(),
            "restored undo snapshot"
        );
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeSetMode {
    Recommendations,
    Staged,
}

#[derive(Clone, Debug)]
pub struct ChangeSetItem {
    pub op: ApplyOperation,
    pub title: String,
    pub subtitle: String,
    pub key_name: String,
    pub initial_global: bool,
    pub initial_included: bool,
    pub scope_movable: bool,
}

/// Context for the unified **Review & Apply** sheet driven by `StagedProfileDraft`.
#[derive(Clone, Debug)]
pub struct StagedReviewContext {
    pub launcher: String,
    pub game_title: Option<String>,
    pub game_key: Option<String>,
    pub lookup: Option<GsaLookupEntry>,
    pub launcher_target: Option<LauncherTarget>,
    pub gsa_wrapper_active: bool,
    pub setup_label: Option<String>,
    pub setup_command: Option<String>,
    pub setup_note: Option<String>,
}

/// Unified transactional change set covering all apply flows:
/// recommendation quick-apply, staged Tweaks/Gamescope catalog, 1-click inspector apply,
/// and direct sidebar toggles.
#[derive(Clone, Debug)]
pub struct ProfileChangeSet {
    pub mode: ChangeSetMode,
    pub launcher: String,
    pub game_title: Option<String>,
    pub game_key: Option<String>,
    pub lookup: Option<GsaLookupEntry>,
    pub launcher_target: Option<LauncherTarget>,
    pub gsa_wrapper_active: bool,
    pub setup_label: Option<String>,
    pub setup_command: Option<String>,
    pub setup_note: Option<String>,
    pub items: Vec<ChangeSetItem>,
}

impl ProfileChangeSet {
    #[allow(clippy::too_many_arguments)]
    pub fn from_recommendations(
        launcher: &str,
        game_title: &str,
        game_key: &str,
        lookup: Option<GsaLookupEntry>,
        launcher_target: Option<LauncherTarget>,
        gsa_wrapper_active: bool,
        setup_label: Option<&str>,
        setup_command: Option<&str>,
        setup_note: Option<&str>,
        items: &[ProfileItem],
    ) -> Self {
        let mapped = items
            .iter()
            .filter_map(|item| {
                let op = item.to_apply_operation()?;
                Some(ChangeSetItem {
                    op,
                    title: format_item_title(item),
                    subtitle: format_item_subtitle(item),
                    key_name: item.name.clone(),
                    initial_global: item.scope == ProfileScopeAdvice::GlobalDefault,
                    initial_included: true,
                    scope_movable: true,
                })
            })
            .collect();
        Self {
            mode: ChangeSetMode::Recommendations,
            launcher: launcher.to_owned(),
            game_title: Some(game_title.to_owned()),
            game_key: Some(game_key.to_owned()),
            lookup,
            launcher_target,
            gsa_wrapper_active,
            setup_label: setup_label.map(str::to_owned),
            setup_command: setup_command.map(str::to_owned),
            setup_note: setup_note.map(str::to_owned),
            items: mapped,
        }
    }

    pub fn from_staged_draft(ctx: &StagedReviewContext, draft: &StagedProfileDraft) -> Self {
        let has_game = ctx.game_key.is_some();
        let (global_ops, game_ops) = draft.to_apply_operations();
        let mut items = Vec::new();
        for (op, is_global) in global_ops
            .into_iter()
            .map(|op| (op, true))
            .chain(game_ops.into_iter().map(|op| (op, false)))
        {
            let movable = has_game
                && matches!(
                    op,
                    ApplyOperation::SetEnv { .. } | ApplyOperation::EnableWrapper { .. }
                );
            let (title, subtitle) = describe_op(&op);
            items.push(ChangeSetItem {
                op,
                title,
                subtitle: subtitle.to_owned(),
                key_name: String::new(),
                initial_global: is_global,
                initial_included: true,
                scope_movable: movable,
            });
        }
        Self {
            mode: ChangeSetMode::Staged,
            launcher: ctx.launcher.clone(),
            game_title: ctx.game_title.clone(),
            game_key: ctx.game_key.clone(),
            lookup: ctx.lookup.clone(),
            launcher_target: ctx.launcher_target.clone(),
            gsa_wrapper_active: ctx.gsa_wrapper_active,
            setup_label: ctx.setup_label.clone(),
            setup_command: ctx.setup_command.clone(),
            setup_note: ctx.setup_note.clone(),
            items,
        }
    }

    pub fn from_ops(
        ctx: &StagedReviewContext,
        global_ops: Vec<ApplyOperation>,
        per_game_ops: Vec<ApplyOperation>,
    ) -> Self {
        let items = global_ops
            .into_iter()
            .map(|op| (op, true))
            .chain(per_game_ops.into_iter().map(|op| (op, false)))
            .map(|(op, is_global)| {
                let (title, subtitle) = describe_op(&op);
                ChangeSetItem {
                    op,
                    title,
                    subtitle: subtitle.to_owned(),
                    key_name: String::new(),
                    initial_global: is_global,
                    initial_included: true,
                    scope_movable: false,
                }
            })
            .collect();
        Self {
            mode: ChangeSetMode::Staged,
            launcher: ctx.launcher.clone(),
            game_title: ctx.game_title.clone(),
            game_key: ctx.game_key.clone(),
            lookup: ctx.lookup.clone(),
            launcher_target: ctx.launcher_target.clone(),
            gsa_wrapper_active: ctx.gsa_wrapper_active,
            setup_label: ctx.setup_label.clone(),
            setup_command: ctx.setup_command.clone(),
            setup_note: ctx.setup_note.clone(),
            items,
        }
    }
}

pub enum ApplyStepResult {
    Done {
        outcome: ApplyOutcome,
        undo: Box<UndoSnapshot>,
    },
    ProfileFailed(String),
    LauncherFailedAfterProfile {
        profile: Option<GsaApplyOutcome>,
        error: String,
    },
}

pub fn execute_transactional_apply(
    store: GsaProfileStore,
    game_key: Option<String>,
    plan: Option<GsaApplyPlan>,
    lookup: Option<GsaLookupEntry>,
    launcher_action: Option<(LauncherTarget, LauncherWriteScope)>,
) -> ApplyStepResult {
    let had_global_ops = plan
        .as_ref()
        .is_some_and(|p| !p.global_changes.is_empty() || p.global_profile.is_some());
    let had_game_ops = plan
        .as_ref()
        .is_some_and(|p| !p.game_changes.is_empty() || p.game_profile.is_some() || p.game_delete);

    let prev_global = if had_global_ops {
        store.load_global().ok().flatten()
    } else {
        None
    };
    let prev_game = if had_game_ops && let Some(ref k) = game_key {
        store.load_game(k).ok().flatten()
    } else {
        None
    };

    let profile_outcome = if let Some(ref plan) = plan {
        match apply_plan_with_lookup(&store, plan, lookup.as_ref()) {
            Ok(outcome) => Some(outcome),
            Err(err) => {
                tracing::warn!("transactional profile apply failed");
                return ApplyStepResult::ProfileFailed(err);
            }
        }
    } else {
        None
    };

    let launcher_outcome = if let Some((ref target, scope)) = launcher_action {
        match enable_gsa_run(target, scope) {
            Ok(outcome) => Some(outcome),
            Err(error) => {
                tracing::warn!(
                    launcher = target.launcher_name(),
                    ?scope,
                    "transactional launcher setup failed after profile apply"
                );
                return ApplyStepResult::LauncherFailedAfterProfile {
                    profile: profile_outcome,
                    error,
                };
            }
        }
    } else {
        None
    };

    let launcher_undo = if launcher_outcome
        .as_ref()
        .is_some_and(|o| !o.already_enabled && o.backup_file.is_some())
    {
        launcher_action
    } else {
        None
    };

    tracing::info!(
        had_global_ops,
        had_game_ops,
        has_launcher = launcher_outcome.is_some(),
        "transactional apply completed"
    );

    ApplyStepResult::Done {
        outcome: ApplyOutcome {
            profile: profile_outcome,
            launcher: launcher_outcome,
            launcher_reverted: false,
            is_undo: false,
        },
        undo: Box::new(UndoSnapshot {
            store,
            game_key,
            had_global_ops,
            prev_global,
            had_game_ops,
            prev_game,
            launcher_undo,
        }),
    }
}

pub fn format_item_title(item: &ProfileItem) -> String {
    if GsaWrapper::from_name(&item.name).is_some() {
        return match item.action {
            ProfileAction::Disable => format!("Disable {} wrapper", item.name),
            ProfileAction::Enable => format!("Enable {} wrapper", item.name),
            ProfileAction::Keep => format!("Keep {} wrapper", item.name),
        };
    }
    match item.action {
        ProfileAction::Disable => match &item.value {
            Some(val) => format!("{}={val}", item.name),
            None => format!("Unset {}", item.name),
        },
        ProfileAction::Enable | ProfileAction::Keep => match &item.value {
            Some(val) => format!("{}={val}", item.name),
            None => item.name.clone(),
        },
    }
}

pub fn format_item_subtitle(item: &ProfileItem) -> String {
    if item.scope_reason.is_empty() {
        item.scope.label().to_owned()
    } else {
        format!("{} · {}", item.scope.label(), item.scope_reason)
    }
}

pub fn describe_op(op: &ApplyOperation) -> (String, &'static str) {
    match op {
        ApplyOperation::SetEnv { key, value } => {
            (format!("{key}={value}"), "Set environment variable")
        }
        ApplyOperation::RemoveEnv { key } => (
            format!("unset {key}"),
            "Explicitly unset (overrides Global / outer)",
        ),
        ApplyOperation::ClearEnv { key } => {
            (format!("clear {key}"), "Remove override (inherit Global)")
        }
        ApplyOperation::EnableWrapper { wrapper } => (
            format!("enable {}", wrapper.binary_name()),
            "Enable wrapper",
        ),
        ApplyOperation::DisableWrapper { wrapper } => (
            format!("disable {}", wrapper.binary_name()),
            "Disable inherited wrapper",
        ),
        ApplyOperation::ClearWrapper { wrapper } => (
            format!("clear {}", wrapper.binary_name()),
            "Remove wrapper override (inherit Global)",
        ),
        ApplyOperation::SetProfileEnabled { enabled } => (
            if *enabled {
                "Resume profile (enabled)".into()
            } else {
                "Pause profile (disabled)".into()
            },
            "Profile active switch",
        ),
        ApplyOperation::SetGamescope(cfg) => (
            match cfg.enabled {
                Some(true) => cfg.display_command(),
                Some(false) => "Disable Gamescope".into(),
                None => format!("Gamescope defaults ({})", cfg.display_command()),
            },
            "Update Gamescope configuration",
        ),
        ApplyOperation::ClearGamescope => (
            "Clear Gamescope overrides".into(),
            "Remove Gamescope settings (inherit Global)",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execute_transactional_apply_sets_launcher_undo_only_when_newly_enabled_with_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));
        let game_yaml = tmp.path().join("lutris/games/sample.yml");
        let system_yaml = tmp.path().join("lutris/system.yml");
        std::fs::create_dir_all(game_yaml.parent().unwrap()).unwrap();
        std::fs::write(&game_yaml, "game:\n  exe: /games/S/s.exe\n").unwrap();

        let target = LauncherTarget::Lutris {
            game_yaml: game_yaml.clone(),
            system_yaml,
        };

        // 1. Newly enabled -> already_enabled == false && backup_file.is_some() => launcher_undo is Some
        let res_new = execute_transactional_apply(
            store.clone(),
            None,
            None,
            None,
            Some((target.clone(), LauncherWriteScope::PerGame)),
        );
        match res_new {
            ApplyStepResult::Done { outcome, undo } => {
                let l_out = outcome.launcher.expect("launcher outcome");
                assert!(!l_out.already_enabled);
                assert!(l_out.backup_file.is_some());
                assert!(
                    undo.launcher_undo.is_some(),
                    "newly enabled launcher must populate launcher_undo"
                );
            }
            _ => panic!("expected Done"),
        }

        // 2. Already enabled -> already_enabled == true => launcher_undo must be None,
        //    and calling undo.restore() must leave the launcher config untouched.
        let res_existing = execute_transactional_apply(
            store,
            None,
            None,
            None,
            Some((target, LauncherWriteScope::PerGame)),
        );
        match res_existing {
            ApplyStepResult::Done { outcome, undo } => {
                let l_out = outcome.launcher.expect("launcher outcome");
                assert!(l_out.already_enabled);
                assert!(
                    undo.launcher_undo.is_none(),
                    "already-enabled launcher must NOT populate launcher_undo"
                );
                undo.restore().unwrap();
                assert!(
                    std::fs::read_to_string(&game_yaml)
                        .unwrap()
                        .contains("gsa-run"),
                    "undo when launcher was already enabled must not strip gsa-run"
                );
            }
            _ => panic!("expected Done"),
        }
    }
}
