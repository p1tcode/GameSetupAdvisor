//! Visual 4-Tab Unified Workspace (Advice, Tweaks, Gamescope, Diagnostics & Evidence).
use super::{
    apply_profile_dialog::ApplyDialogOutcome,
    clear,
    detail_view::DetailContent,
    label, preferences_group, show_toast,
    tweaks_view::{CatalogFilter, TweaksContext, TweaksView},
};
use adw::prelude::*;
use gsa_actions::launcher_setup::LauncherTarget;
use gsa_launch::{
    launch_profile::{GsaLookupEntry, resolve_gsa_run_command},
    tweak_catalog::RelevanceContext,
};
use gsa_workspace::ignored_rules::IgnoredRules;
use gsa_workspace::*;
use gtk::{accessible::Property, glib};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
};
mod overview;
mod workspace_view;

#[cfg(test)]
use workspace_view::suggested_launch_card;

type Filters = Rc<RefCell<BTreeMap<String, ViewFilters>>>;
type PendingChangedSlot = Rc<RefCell<Option<Rc<dyn Fn(usize)>>>>;
type ProfileSavedCallback = Rc<dyn Fn(Option<String>, Option<bool>)>;
type ProfileSavedSlot = Rc<RefCell<Option<ProfileSavedCallback>>>;
type IgnoredChangedSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
type OpenDetail = Rc<dyn Fn(DetailContent)>;
pub(super) type RecheckAction = Rc<dyn Fn(AttemptToken, String)>;
pub(super) type RemediateCallback =
    Box<dyn FnOnce(Result<gsa_actions::remediation::RemediationOutcome, String>)>;
pub(super) type RemediateAction =
    Rc<dyn Fn(gsa_actions::remediation::RemediationAction, Vec<String>, RemediateCallback)>;

#[derive(Clone, Debug)]
pub(super) enum CleanFpsConflictResult {
    Preview(Vec<gsa_actions::pacing_cleanup::PacingCleanupPreview>),
    Applied {
        modified_files: usize,
        removed_entries: Vec<String>,
    },
}
pub(super) type CleanFpsConflictCallback =
    Box<dyn FnOnce(Result<CleanFpsConflictResult, String>) + 'static>;
pub(super) type CleanFpsConflictAction = Rc<dyn Fn(bool, CleanFpsConflictCallback)>;
pub(super) type CleanFpsConflictHandler = Rc<dyn Fn(String, bool, CleanFpsConflictCallback)>;
type CleanFpsConflictSlot = Rc<RefCell<Option<CleanFpsConflictHandler>>>;

#[derive(Clone, Default)]
struct ViewFilters {
    area: u32,
    state: u32,
    priority: Option<FindingPriority>,
    preview: bool,
    query: String,
}

impl ViewFilters {
    fn matches_context(&self, setting: &SettingView) -> bool {
        (self.area == 0 || self.area == setting.area as u32 + 1)
            && setting.matches_search(&self.query, self.preview)
            && match self.state {
                1 => setting.state.actionable(),
                2 => setting.state == FindingState::Draft,
                3 => matches!(
                    setting.state,
                    FindingState::Unknown
                        | FindingState::ImportFailed
                        | FindingState::Conflict
                        | FindingState::LaunchUnresolved
                        | FindingState::Overlap
                        | FindingState::Withheld
                ),
                4 => matches!(
                    setting.state,
                    FindingState::Observed | FindingState::Historical
                ),
                _ => true,
            }
    }
}

// FlowBox's automatically inserted wrappers are focusable even with selection
// disabled. Only the actual controls should be Tab stops, not layout cells.
pub(super) fn flow_item(flow: &gtk::FlowBox, widget: &impl IsA<gtk::Widget>) {
    let child = gtk::FlowBoxChild::builder()
        .focusable(false)
        .child(widget)
        .build();
    flow.insert(&child, -1);
}

pub(super) fn discard_pending_bar(pending_bar: &gtk::Box) {
    let mut child = pending_bar.first_child();
    while let Some(w) = child {
        if w.widget_name() == "gsa-pending-discard"
            && let Ok(btn) = w.clone().downcast::<gtk::Button>()
        {
            btn.emit_clicked();
            return;
        }
        child = w.next_sibling();
    }
}

/// Build and export a sanitized JSON diagnostics bundle into `dest_dir`.
pub(super) fn export_diagnostics_to_dir(
    dest_dir: &Path,
    notes: &[String],
) -> Result<PathBuf, String> {
    let bundle = gsa_core::logging::build_diagnostics_bundle(notes);
    gsa_core::logging::export_diagnostics_bundle(dest_dir, "gsa-diagnostics.json", &bundle)
        .map_err(|err| format!("{err}"))
}

fn set_diagnostics_columns(root: &impl IsA<gtk::Widget>, cols: u32) {
    let mut child = root.as_ref().first_child();
    while let Some(widget) = child {
        if widget.has_css_class("gsa-diag-row")
            && let Ok(row) = widget.clone().downcast::<gtk::Box>()
        {
            row.set_orientation(if cols == 1 {
                gtk::Orientation::Vertical
            } else {
                gtk::Orientation::Horizontal
            });
            row.set_homogeneous(cols > 1);
        }
        set_diagnostics_columns(&widget, cols);
        child = widget.next_sibling();
    }
}

pub(super) type QuickApplyModes = Rc<RefCell<BTreeMap<String, bool>>>;

#[derive(Clone)]
pub(super) struct UnassessedContext {
    pub installation: InstallationView,
    pub lookup: Option<GsaLookupEntry>,
    pub launcher_target: Option<LauncherTarget>,
    pub on_assess: Option<Rc<dyn Fn()>>,
    pub on_detail: Option<OpenDetail>,
    pub on_saved: Option<Rc<dyn Fn(ApplyDialogOutcome)>>,
}

pub(super) struct SettingsView {
    pub root: gtk::Box,
    pub stack: adw::ViewStack,
    pub diag_stack_page: adw::ViewStackPage,
    advice_page: gtk::Box,
    tweaks_page: gtk::Box,
    gamescope_page: gtk::Box,
    diagnostics_content: gtk::Box,
    pending_bar_slot: adw::Bin,
    filters: Filters,
    quick_apply_modes: QuickApplyModes,
    advice_view: Rc<RefCell<Option<workspace_view::WorkspaceAdvice>>>,
    active_tweaks: Rc<RefCell<Option<TweaksView>>>,
    on_pending_changed: PendingChangedSlot,
    on_profile_saved: ProfileSavedSlot,
    on_clean_fps_conflict: CleanFpsConflictSlot,
    ignored_rules: RefCell<Rc<RefCell<IgnoredRules>>>,
    on_ignored_changed: IgnoredChangedSlot,
    default_tweaks_filter: Rc<Cell<CatalogFilter>>,
    diagnostics_notes: Rc<RefCell<Vec<String>>>,
    narrow_diagnostics: Rc<Cell<bool>>,
    wide_tweaks: Rc<Cell<bool>>,
    online: Rc<super::online_panel::OnlineController>,
    host_env_cache: workspace_view::HostEnvCache,
}
impl SettingsView {
    pub fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_vexpand(true);
        root.set_hexpand(true);

        let stack = adw::ViewStack::builder()
            .hhomogeneous(false)
            .vhomogeneous(false)
            .vexpand(true)
            .hexpand(true)
            .build();
        stack.set_widget_name("workspace-tabs");

        let advice_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        advice_page.set_vexpand(true);
        advice_page.set_hexpand(true);

        let tweaks_host = gtk::Box::new(gtk::Orientation::Vertical, 12);
        tweaks_host.set_margin_top(16);
        tweaks_host.set_margin_bottom(24);
        tweaks_host.set_margin_start(16);
        tweaks_host.set_margin_end(16);
        let tweaks_scroll = super::scroll(&super::clamp(&tweaks_host));
        tweaks_scroll.set_min_content_height(80);
        tweaks_scroll.set_vexpand(true);

        let gamescope_host = gtk::Box::new(gtk::Orientation::Vertical, 12);
        gamescope_host.set_margin_top(16);
        gamescope_host.set_margin_bottom(24);
        gamescope_host.set_margin_start(16);
        gamescope_host.set_margin_end(16);
        let gamescope_scroll = super::scroll(&super::clamp(&gamescope_host));
        gamescope_scroll.set_min_content_height(80);
        gamescope_scroll.set_vexpand(true);

        let diagnostics_content = gtk::Box::new(gtk::Orientation::Vertical, 16);
        diagnostics_content.set_margin_top(16);
        diagnostics_content.set_margin_bottom(24);
        diagnostics_content.set_margin_start(16);
        diagnostics_content.set_margin_end(16);
        let diagnostics_scroll = super::scroll(&super::clamp(&diagnostics_content));
        diagnostics_scroll.set_min_content_height(80);
        diagnostics_scroll.set_vexpand(true);

        let diagnostics_bin = adw::BreakpointBin::builder()
            .width_request(280)
            .height_request(120)
            .hexpand(true)
            .vexpand(true)
            .child(&diagnostics_scroll)
            .build();
        let narrow_grid = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            720.0,
            adw::LengthUnit::Sp,
        ));
        diagnostics_bin.add_breakpoint(narrow_grid);

        stack.add_titled_with_icon(
            &advice_page,
            Some("advice"),
            "Advice",
            "dialog-information-symbolic",
        );

        stack.add_titled_with_icon(
            &tweaks_scroll,
            Some("tweaks"),
            "Tweaks",
            "preferences-system-symbolic",
        );

        stack.add_titled_with_icon(
            &gamescope_scroll,
            Some("gamescope"),
            "Gamescope",
            "video-display-symbolic",
        );

        let diag_stack_page = stack.add_titled_with_icon(
            &diagnostics_bin,
            Some("diagnostics"),
            "Diagnostics & Evidence",
            "document-properties-symbolic",
        );
        stack.set_visible_child_name("advice");

        let narrow_diagnostics = Rc::new(Cell::new(false));
        let weak_diag_content = diagnostics_content.downgrade();
        let narrow_flag = narrow_diagnostics.clone();
        diagnostics_bin.connect_current_breakpoint_notify(move |bin| {
            let narrow = bin.current_breakpoint().is_some();
            narrow_flag.set(narrow);
            if let Some(page) = weak_diag_content.upgrade() {
                set_diagnostics_columns(&page, if narrow { 1 } else { 2 });
            }
        });

        let pending_bar_slot = adw::Bin::new();
        pending_bar_slot.set_hexpand(true);

        root.append(&stack);
        root.append(&pending_bar_slot);

        let wide_tweaks = Rc::new(Cell::new(false));
        let active_tweaks: Rc<RefCell<Option<TweaksView>>> = Rc::default();
        {
            let active_tw = active_tweaks.clone();
            let wide_tw = wide_tweaks.clone();
            root.connect_map(move |w| {
                if let Some(win) = w.root().and_then(|r| r.downcast::<gtk::Window>().ok()) {
                    let is_wide = win.width() >= 1160;
                    wide_tw.set(is_wide);
                    let tw = active_tw.borrow().clone();
                    if let Some(tw) = tw {
                        tw.set_two_columns(is_wide);
                    }
                }
            });
        }

        let view = Self {
            root,
            stack,
            diag_stack_page,
            advice_page,
            tweaks_page: tweaks_host,
            gamescope_page: gamescope_host,
            diagnostics_content,
            pending_bar_slot,
            filters: Rc::default(),
            quick_apply_modes: Rc::default(),
            advice_view: Rc::default(),
            active_tweaks,
            on_pending_changed: Rc::default(),
            on_profile_saved: Rc::default(),
            on_clean_fps_conflict: Rc::default(),
            ignored_rules: RefCell::new(Rc::default()),
            on_ignored_changed: Rc::default(),
            default_tweaks_filter: Rc::new(Cell::new(CatalogFilter::RecommendedAndActive)),
            diagnostics_notes: Rc::default(),
            narrow_diagnostics,
            wide_tweaks,
            online: super::online_panel::OnlineController::new(),
            host_env_cache: workspace_view::HostEnvCache::default(),
        };
        view.clear_report();
        view
    }

    pub fn switch_tab(&self, tab: &str) {
        self.stack.set_visible_child_name(tab);
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn visible_tab(&self) -> Option<String> {
        self.stack.visible_child_name().map(|s| s.to_string())
    }

    pub fn focus_active_search(&self) -> bool {
        if let Some(tw) = self.active_tweaks.borrow().as_ref()
            && tw.focus_search()
        {
            return true;
        }
        false
    }

    pub fn set_wide_tweaks(&self, wide: bool) {
        if self.wide_tweaks.replace(wide) != wide {
            let tw = self.active_tweaks.borrow().clone();
            if let Some(tw) = tw {
                tw.set_two_columns(wide);
            }
        }
    }

    pub fn selected_advice_item(&self) -> Option<String> {
        self.advice_view
            .borrow()
            .as_ref()
            .and_then(workspace_view::WorkspaceAdvice::selected_id)
    }

    pub fn select_advice_item(&self, id: &str) -> bool {
        self.advice_view
            .borrow()
            .as_ref()
            .is_some_and(|view| view.select_id(id))
    }

    pub fn has_unsaved_edits(&self) -> bool {
        self.pending_bar_slot
            .child()
            .is_some_and(|w| w.get_visible())
    }

    pub fn discard_unsaved_edits(&self) {
        if let Some(bar) = self
            .pending_bar_slot
            .child()
            .and_then(|w| w.downcast::<gtk::Box>().ok())
        {
            discard_pending_bar(&bar);
        }
    }

    pub fn staged_draft_snapshot(&self) -> Option<gsa_launch::tweak_catalog::StagedProfileDraft> {
        self.active_tweaks
            .borrow()
            .as_ref()
            .map(|tw| tw.draft_snapshot())
            .filter(|d| !d.is_empty())
    }

    pub fn restore_staged_draft(&self, draft: gsa_launch::tweak_catalog::StagedProfileDraft) {
        let tw = self.active_tweaks.borrow().clone();
        if let Some(tw) = tw {
            tw.restore_draft(draft);
        }
    }

    pub fn clear_online_active(&self) {
        self.online.set_active_game(None);
    }

    pub fn reload_active_tweaks(&self) {
        let tw = self.active_tweaks.borrow().clone();
        if let Some(tw) = tw {
            tw.reload_from_store();
        }
    }

    pub fn reload_active_tweaks_after_gamescope(&self) {
        let tw = self.active_tweaks.borrow().clone();
        if let Some(tw) = tw {
            tw.reload_after_external_gamescope();
        }
    }

    pub fn set_default_tweaks_filter(&self, filter: CatalogFilter) {
        self.default_tweaks_filter.set(filter);
    }

    pub fn online_opted_in(&self) -> bool {
        self.online.is_opted_in()
    }

    pub fn set_online_opted_in(&self, enabled: bool, host: Option<&gtk::Widget>) {
        self.online.set_opted_in(enabled, host);
    }

    pub fn flush_pending_online_save(&self) {
        self.online.flush_pending_save();
    }

    pub fn set_on_profile_saved(&self, cb: impl Fn(Option<String>, Option<bool>) + 'static) {
        *self.on_profile_saved.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn set_on_clean_fps_conflict(
        &self,
        cb: impl Fn(String, bool, CleanFpsConflictCallback) + 'static,
    ) {
        *self.on_clean_fps_conflict.borrow_mut() = Some(Rc::new(cb));
    }

    #[cfg(test)]
    pub(in crate::desktop) fn on_profile_saved_for_test(&self) -> Option<ProfileSavedCallback> {
        self.on_profile_saved.borrow().clone()
    }

    #[cfg(test)]
    pub(in crate::desktop) fn on_reassess_for_test(&self) -> Option<Rc<dyn Fn()>> {
        self.advice_view
            .borrow()
            .as_ref()
            .and_then(|a| a.on_reassess.clone())
    }

    pub fn set_ignored_rules(
        &self,
        rules: Rc<RefCell<IgnoredRules>>,
        on_changed: impl Fn() + 'static,
    ) {
        self.ignored_rules.replace(rules);
        *self.on_ignored_changed.borrow_mut() = Some(Rc::new(on_changed));
    }

    pub fn set_on_pending_changed(&self, cb: impl Fn(usize) + 'static) {
        let cb: Rc<dyn Fn(usize)> = Rc::new(cb);
        *self.on_pending_changed.borrow_mut() = Some(cb.clone());
        let tw = self.active_tweaks.borrow().clone();
        if let Some(tw) = tw {
            tw.set_on_pending_changed(move |n| cb(n));
        }
    }

    fn bind_pending_callback(&self, tweaks: &TweaksView) {
        if let Some(cb) = self.on_pending_changed.borrow().clone() {
            tweaks.set_on_pending_changed(move |n| cb(n));
        }
    }

    fn notify_pending_zero(&self) {
        let cb = self.on_pending_changed.borrow().clone();
        if let Some(cb) = cb {
            cb(0);
        }
    }

    pub fn actionable_count(&self) -> usize {
        self.advice_view
            .borrow()
            .as_ref()
            .map_or(0, |v| v.actionable_count)
    }

    pub fn wrapper_active(&self) -> Option<bool> {
        self.advice_view
            .borrow()
            .as_ref()
            .and_then(|v| v.wrapper_active)
    }

    fn build_diagnostics_export_card(&self) -> adw::PreferencesGroup {
        let group = preferences_group(
            "Diagnostics Bundle",
            Some(
                "Export sanitized app logs, environment metadata, and assessment notes to a JSON file.",
            ),
        );
        let row = super::action_row(
            "Export Diagnostics Bundle…",
            Some("Contains no personal paths, Steam secrets, or private tokens."),
        );
        let export_btn = gtk::Button::with_label("Export Diagnostics Bundle…");
        export_btn.set_widget_name("export-diagnostics-bundle");
        export_btn.set_valign(gtk::Align::Center);
        export_btn.update_property(&[Property::Label("Export Diagnostics Bundle")]);
        let notes_rc = self.diagnostics_notes.clone();
        export_btn.connect_clicked(move |btn| {
            let notes = notes_rc.borrow().clone();
            let host = btn.clone();
            let window_opt = btn.root().and_then(|r| r.downcast::<gtk::Window>().ok());
            let chooser = gtk::FileDialog::builder()
                .title("Select Folder for Diagnostics Bundle")
                .modal(true)
                .build();
            chooser.select_folder(
                window_opt.as_ref(),
                gtk::gio::Cancellable::NONE,
                move |res| {
                    let Ok(folder) = res else {
                        return;
                    };
                    let Some(dest_dir) = folder.path() else {
                        show_toast(&host, "Selected folder has no local path");
                        return;
                    };
                    let anchor = host.clone();
                    let notes_bg = notes.clone();
                    glib::MainContext::default().spawn_local(async move {
                        let out = gtk::gio::spawn_blocking(move || {
                            export_diagnostics_to_dir(&dest_dir, &notes_bg)
                        })
                        .await
                        .unwrap_or_else(|_| {
                            Err("Diagnostics export failed in background task.".to_owned())
                        });
                        match out {
                            Ok(path) => {
                                let name = path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("gsa-diagnostics.json");
                                show_toast(&anchor, &format!("Exported {name}"));
                            }
                            Err(err) => {
                                show_toast(
                                    &anchor,
                                    &format!("Could not export diagnostics: {err}"),
                                );
                            }
                        }
                    });
                },
            );
        });
        row.add_suffix(&export_btn);
        group.add(&row);
        group
    }

    pub fn clear_report(&self) {
        self.online.set_active_game(None);
        clear(&self.advice_page);
        clear(&self.tweaks_page);
        clear(&self.gamescope_page);
        clear(&self.diagnostics_content);
        self.pending_bar_slot.set_child(gtk::Widget::NONE);
        self.advice_view.borrow_mut().take();
        if let Some(prev) = self.active_tweaks.borrow_mut().take() {
            prev.teardown();
        }
        self.notify_pending_zero();
        *self.diagnostics_notes.borrow_mut() = vec!["workspace=unassessed".to_owned()];

        self.advice_page.append(&super::empty_state(
            "emblem-default-symbolic",
            "Ready to assess",
            "Run an assessment to review setup advice and copy-ready launch options.",
            gtk::Widget::NONE,
        ));
        self.tweaks_page.append(&super::empty_state(
            "applications-system-symbolic",
            "Select a game to edit Tweaks",
            "Choose any game from your library to configure allowlisted launch profile tweaks.",
            gtk::Widget::NONE,
        ));
        self.gamescope_page.append(&super::empty_state(
            "video-display-symbolic",
            "Select a game to configure Gamescope",
            "Choose any game from your library to configure Gamescope compositor defaults.",
            gtk::Widget::NONE,
        ));
        self.diagnostics_content
            .append(&self.build_diagnostics_export_card());
        self.diagnostics_content.append(&super::empty_state(
            "document-properties-symbolic",
            "Diagnostics, settings & evidence unavailable until assessed",
            "Run Assess Setup to inspect game binaries, runner capabilities, collected settings, and technical evidence.",
            gtk::Widget::NONE,
        ));
        self.stack.set_visible_child_name("advice");
    }

    pub fn clear_report_with_context(&self, ctx: UnassessedContext) {
        self.online.set_active_game(None);
        clear(&self.advice_page);
        clear(&self.tweaks_page);
        clear(&self.gamescope_page);
        clear(&self.diagnostics_content);
        self.pending_bar_slot.set_child(gtk::Widget::NONE);
        self.advice_view.borrow_mut().take();
        if let Some(prev) = self.active_tweaks.borrow_mut().take() {
            prev.teardown();
        }
        self.notify_pending_zero();

        let installation = &ctx.installation;
        *self.diagnostics_notes.borrow_mut() = vec![
            format!("game={}", installation.title),
            format!("launcher={}", installation.launcher),
            "status=unassessed".to_owned(),
        ];

        let links = installation.links();

        let advice_col = gtk::Box::new(gtk::Orientation::Vertical, 16);
        advice_col.set_margin_top(18);
        advice_col.set_margin_bottom(28);
        advice_col.set_margin_start(14);
        advice_col.set_margin_end(14);
        advice_col.set_widget_name("gsa-advice-column");

        let page_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        page_header.add_css_class("gsa-advice-header-row");
        let page_title = super::heading("Advice", "title-2", 1);
        page_title.set_hexpand(true);
        page_title.set_valign(gtk::Align::Center);
        page_header.append(&page_title);
        let compact_comm = super::online_panel::build_compact_bar(
            &self.online,
            &installation.key,
            installation.steam_app_id(),
            &links,
            &[],
            true,
        );
        compact_comm.set_halign(gtk::Align::End);
        page_header.append(&compact_comm);
        advice_col.append(&page_header);

        // Build prominent "Assess Setup" pill CTA inside the clean single-column empty state
        let assess_cta = if let Some(on_assess) = &ctx.on_assess {
            let btn = gtk::Button::with_label("Assess Setup");
            btn.set_widget_name("empty-state-assess");
            btn.add_css_class("suggested-action");
            btn.add_css_class("pill");
            btn.set_halign(gtk::Align::Center);
            let cb = on_assess.clone();
            btn.connect_clicked(move |_| cb());
            Some(btn)
        } else {
            None
        };

        let empty = super::empty_state(
            "emblem-default-symbolic",
            "Ready to assess",
            "Check setup, anti-cheat conflicts, and hardware recommendations without modifying game files — or toggle Gamescope in the left rail and edit Tweaks immediately.",
            assess_cta.as_ref(),
        );
        empty.set_vexpand(true);
        advice_col.append(&empty);

        let advice_clamp = adw::Clamp::builder()
            .maximum_size(980)
            .tightening_threshold(780)
            .child(&advice_col)
            .build();
        let advice_scroll = super::scroll(&advice_clamp);
        advice_scroll.set_min_content_height(80);
        advice_scroll.set_vexpand(true);
        advice_scroll.set_hexpand(true);
        self.advice_page.append(&advice_scroll);

        // Unlock Tweaks & Gamescope tabs immediately before Assessment!
        let is_flatpak = installation.kind.to_ascii_lowercase().contains("flatpak");
        let is_manual = installation.launcher == "Manual"
            || installation.kind.to_ascii_lowercase().contains("manual");
        let editable_native = !is_flatpak && !is_manual;
        let is_steam = installation.launcher == "Steam";
        let setup_command = if is_steam {
            "gsa-run %command%".to_owned()
        } else {
            "gsa-run".to_owned()
        };
        let setup_label =
            is_steam.then(|| "Steam → Properties → General → Launch Options".to_owned());
        let setup_note = is_steam.then(|| {
            "Paste this once into Steam Launch Options so GSA profiles apply automatically."
                .to_owned()
        });

        let tweaks_ctx = TweaksContext {
            is_global_page: false,
            initial_filter: match self.default_tweaks_filter.get() {
                CatalogFilter::RecommendedAndActive => CatalogFilter::Compatible,
                other => other,
            },
            launcher: installation.launcher.to_owned(),
            game_title: Some(installation.title.clone()),
            game_key: Some(installation.key.clone()),
            lookup: ctx.lookup,
            launcher_target: ctx.launcher_target,
            gsa_wrapper_active: false,
            setup_label,
            setup_command: Some(setup_command),
            setup_note,
            host_wrappers: None,
            relevance: RelevanceContext::default(),
            gpus: Vec::new(),
            advice_by_id: BTreeMap::new(),
            external_by_id: BTreeMap::new(),
            external_gamescope: None,
            read_only_mode: !editable_native,
        };
        let on_detail = ctx.on_detail;
        let on_saved = ctx.on_saved;
        let tweaks = TweaksView::new_with_profiles(
            None,
            tweaks_ctx,
            Some((None, None)),
            move |content| {
                if let Some(cb) = &on_detail {
                    cb(content);
                }
            },
            move |outcome| {
                if let Some(cb) = &on_saved {
                    cb(outcome);
                }
            },
        );
        {
            let tw_w = tweaks.downgrade();
            super::run_bg_result(
                move || Ok(resolve_gsa_run_command()),
                move |res| {
                    if let (Ok(base), Some(tw)) = (res, tw_w.upgrade()) {
                        let full = if is_steam {
                            format!("{base} %command%")
                        } else {
                            base
                        };
                        tw.set_setup_command(full);
                    }
                },
            );
        }
        {
            let tw_w = tweaks.downgrade();
            let tw_token = tweaks.begin_external_load();
            let key_bg = installation.key.clone();
            glib::MainContext::default().spawn_local(async move {
                let loaded = gtk::gio::spawn_blocking(move || {
                    let store =
                        gsa_launch::launch_profile::GsaProfileStore::from_environment().ok()?;
                    let g = store.load_global().ok().flatten();
                    let p = store.load_game(&key_bg).ok().flatten();
                    Some((g, p))
                })
                .await
                .ok()
                .flatten();
                if let Some(tw) = tw_w.upgrade()
                    && let Some((g, p)) = loaded
                {
                    tw.apply_loaded_profiles_if_current(tw_token, g, p);
                }
            });
        }
        tweaks.set_two_columns(self.wide_tweaks.get());
        self.bind_pending_callback(&tweaks);
        self.notify_pending_zero();
        self.tweaks_page
            .append(&super::heading("Tweaks", "title-2", 1));
        self.tweaks_page.append(&tweaks.root);
        self.gamescope_page
            .append(&super::heading("Gamescope", "title-2", 1));
        self.gamescope_page.append(&tweaks.gamescope_root);
        if editable_native {
            self.pending_bar_slot.set_child(Some(&tweaks.pending_bar));
        }
        *self.active_tweaks.borrow_mut() = Some(tweaks);

        // Diagnostics & Evidence tab stays cleanly informative & keeps bundle export active
        self.diagnostics_content
            .append(&self.build_diagnostics_export_card());
        self.diagnostics_content.append(&super::empty_state(
            "document-properties-symbolic",
            "Assessment required for detailed diagnostics",
            "Click Assess in the left rail or Advice tab to populate system diagnostics, collected settings, and technical evidence.",
            gtk::Widget::NONE,
        ));
        self.stack.set_visible_child_name("advice");
    }

    pub fn render(&self, view: &ReportView, open: impl Fn(DetailContent) + 'static) {
        self.render_with_recheck(view, open, None, None, None, None, None);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_recheck(
        &self,
        view: &ReportView,
        open: impl Fn(DetailContent) + 'static,
        recheck: Option<(RecheckAction, &gtk::Button)>,
        on_reassess: Option<Rc<dyn Fn()>>,
        lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
        launcher_target: Option<LauncherTarget>,
        on_remediate: Option<RemediateAction>,
    ) {
        self.render_with_recheck_and_inventory(
            view,
            open,
            recheck,
            on_reassess,
            lookup,
            launcher_target,
            on_remediate,
            None,
        );
    }
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_recheck_and_inventory(
        &self,
        view: &ReportView,
        open: impl Fn(DetailContent) + 'static,
        recheck: Option<(RecheckAction, &gtk::Button)>,
        on_reassess: Option<Rc<dyn Fn()>>,
        lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
        launcher_target: Option<LauncherTarget>,
        on_remediate: Option<RemediateAction>,
        remediation_inventory: Option<gsa_actions::remediation::RemediationInventory>,
    ) {
        self.render_with_full_context(
            view,
            open,
            recheck,
            on_reassess,
            lookup,
            launcher_target,
            on_remediate,
            remediation_inventory,
            BTreeMap::new(),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_with_full_context(
        &self,
        view: &ReportView,
        open: impl Fn(DetailContent) + 'static,
        recheck: Option<(RecheckAction, &gtk::Button)>,
        on_reassess: Option<Rc<dyn Fn()>>,
        lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
        launcher_target: Option<LauncherTarget>,
        on_remediate: Option<RemediateAction>,
        remediation_inventory: Option<gsa_actions::remediation::RemediationInventory>,
        discovered_titles: BTreeMap<String, String>,
    ) {
        clear(&self.advice_page);
        clear(&self.tweaks_page);
        clear(&self.gamescope_page);
        clear(&self.diagnostics_content);
        self.pending_bar_slot.set_child(gtk::Widget::NONE);
        *self.diagnostics_notes.borrow_mut() = vec![
            format!("game={}", view.installation.title),
            format!("launcher={}", view.installation.launcher),
            format!("finalizable={}", view.finalizable()),
            format!("settings_count={}", view.settings.len()),
        ];

        let open: OpenDetail = Rc::new(open);
        let weak_stack = self.stack.downgrade();
        let on_switch_tab: Rc<dyn Fn(&'static str)> = Rc::new(move |tab: &'static str| {
            if let Some(st) = weak_stack.upgrade() {
                st.set_visible_child_name(tab);
            }
        });
        let bound_clean_fps: Option<CleanFpsConflictAction> =
            self.on_clean_fps_conflict.borrow().clone().map(|handler| {
                let key = view.installation.key.clone();
                Rc::new(move |dry_run: bool, on_done: CleanFpsConflictCallback| {
                    handler(key.clone(), dry_run, on_done);
                }) as CleanFpsConflictAction
            });
        let advice = workspace_view::build(
            view,
            open.clone(),
            recheck,
            on_switch_tab,
            on_reassess,
            self.on_profile_saved.borrow().clone(),
            bound_clean_fps,
            self.default_tweaks_filter.get(),
            lookup,
            launcher_target,
            self.quick_apply_modes.clone(),
            discovered_titles,
            on_remediate,
            remediation_inventory,
            &self.online,
            self.ignored_rules.borrow().clone(),
            self.on_ignored_changed.borrow().clone(),
            self.host_env_cache.clone(),
        );
        self.advice_page.append(&advice.root);
        self.tweaks_page.append(&advice.tweaks_tab_body);
        self.gamescope_page.append(&advice.gamescope_tab_body);
        advice.tweaks.set_two_columns(self.wide_tweaks.get());
        self.bind_pending_callback(&advice.tweaks);
        self.notify_pending_zero();
        self.pending_bar_slot.set_child(Some(&advice.pending_bar));
        if let Some(prev) = self
            .active_tweaks
            .borrow_mut()
            .replace(advice.tweaks.clone())
        {
            prev.teardown();
        }
        *self.advice_view.borrow_mut() = Some(advice);
        self.stack.set_visible_child_name("advice");

        self.diagnostics_content
            .append(&self.build_diagnostics_export_card());
        self.diagnostics_content
            .append(&overview::diagnostics_panel(view));
        if self.narrow_diagnostics.get() {
            set_diagnostics_columns(&self.diagnostics_content, 1);
        }

        let inventory = &self.diagnostics_content;
        let evidence = &self.diagnostics_content;
        let key = format!("{}:{}", view.installation.key, view.token.0);
        let saved = self.filters.borrow().get(&key).cloned().unwrap_or_default();
        let heading = super::heading("Collected settings", "title-2", 2);
        heading.set_hexpand(true);
        let reset = gtk::Button::with_label("Reset filters");
        reset.set_widget_name("reset-filters");
        reset.set_valign(gtk::Align::Center);
        reset.set_tooltip_text(Some(
            "Clear search and show every category, status and priority. Keep your draft preview preference.",
        ));
        let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        title_row.append(&heading);
        title_row.append(&reset);
        let guide = gtk::Box::new(gtk::Orientation::Vertical, 8);
        guide.append(&title_row);
        let priorities = gtk::FlowBox::builder()
            .focusable(false)
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(true)
            .min_children_per_line(1)
            .max_children_per_line(4)
            .column_spacing(8)
            .row_spacing(8)
            .build();
        priorities.set_tooltip_text(Some("Filter by review priority. Counts follow search, category and status. High priority requires an established problem. Unresolved advice, launch syntax and missing evidence stay unranked; priority does not predict FPS gains."));
        let mut priority_buttons: Vec<(_, gtk::ToggleButton, _)> = Vec::new();
        for (priority, caption, hint, class) in [
            (
                None,
                "All settings",
                "Includes unverified values",
                "gsa-neutral",
            ),
            (
                Some(FindingPriority::High),
                "High priority",
                "Established problems",
                "gsa-high",
            ),
            (
                Some(FindingPriority::Medium),
                "Medium priority",
                "Consider changes",
                "gsa-medium",
            ),
            (
                Some(FindingPriority::Low),
                "Low priority",
                "Optional cleanup",
                "gsa-low",
            ),
        ] {
            let button = gtk::ToggleButton::new();
            button.add_css_class("gsa-priority-filter");
            button.add_css_class(class);
            button.update_property(&[Property::Label(caption)]);
            if let Some((_, first, _)) = priority_buttons.first() {
                button.set_group(Some(first));
            }
            button.set_active(priority == saved.priority);
            let body = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let count = label("0", "gsa-filter-count");
            body.append(&count);
            let captions = gtk::Box::new(gtk::Orientation::Vertical, 2);
            captions.append(&label(caption, "gsa-priority-label"));
            button.set_tooltip_text(Some(hint));
            body.append(&captions);
            button.set_child(Some(&body));
            flow_item(&priorities, &button);
            priority_buttons.push((priority, button, count));
        }
        guide.append(&priorities);
        inventory.append(&guide);
        let controls = gtk::FlowBox::builder()
            .focusable(false)
            .selection_mode(gtk::SelectionMode::None)
            .min_children_per_line(1)
            .max_children_per_line(2)
            .column_spacing(8)
            .row_spacing(8)
            .build();
        let mut categories = vec!["All categories"];
        categories.extend(SetupArea::ALL.map(SetupArea::title));
        let category = gtk::DropDown::from_strings(&categories);
        category.set_widget_name("category-filter");
        let status = gtk::DropDown::from_strings(&[
            "All statuses",
            "Suggestions",
            "Not assessed yet",
            "Needs attention",
            "Collected settings",
        ]);
        status.set_widget_name("status-filter");
        category.set_selected(saved.area);
        status.set_selected(saved.state);
        for (name, control) in [("Category", &category), ("Finding status", &status)] {
            let field = gtk::Box::new(gtk::Orientation::Vertical, 6);
            let caption = label(name, "metadata");
            caption.set_mnemonic_widget(Some(control));
            field.append(&caption);
            control.set_hexpand(true);
            field.append(control);
            flow_item(&controls, &field);
        }
        inventory.append(&controls);
        let search = gtk::SearchEntry::builder()
            .placeholder_text("Search settings, variables or sources")
            .hexpand(true)
            .build();
        search.set_widget_name("settings-search");
        search.update_property(&[Property::Label("Search settings"), Property::Description("Find exact variables, values, explanations or configuration sources. All search words must match. Reset filters clears the search.")]);
        search.set_text(&saved.query);
        inventory.append(&search);
        let preview = gtk::CheckButton::with_label("Preview draft suggestions");
        preview.set_widget_name("draft-preview");
        preview.set_tooltip_text(Some(
            "Show proposed values for review. Drafts are not approved recommendations.",
        ));
        preview.set_active(saved.preview);
        preview.set_visible(view.settings.iter().any(|s| s.preview.is_some()));
        let count = label("", "dim-label");
        let options = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        preview.set_hexpand(true);
        count.set_hexpand(true);
        count.set_xalign(1.0);
        options.append(&preview);
        options.append(&count);
        inventory.append(&options);
        let preview_notice = label(
            "Draft preview · Check the conditions and sources in each card before considering a change.",
            "metadata",
        );
        inventory.append(&preview_notice);
        let empty = label(
            "No settings match these filters. Reset filters to see all findings.",
            "dim-label",
        );
        empty.set_widget_name("settings-no-matches");
        inventory.append(&empty);
        let cards = gtk::FlowBox::builder()
            .focusable(false)
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(true)
            .min_children_per_line(1)
            .max_children_per_line(2)
            .column_spacing(12)
            .row_spacing(12)
            .build();
        let mut entries = Vec::new();
        for setting in view.settings.iter().filter(|s| !s.is_diagnostic()) {
            let child = gtk::FlowBoxChild::new();
            child.set_focusable(false);
            cards.insert(&child, -1);
            entries.push((setting.clone(), child));
        }
        inventory.append(&cards);
        inventory.append(&label(
            "Saved settings · Change suggestions are applied manually.",
            "metadata",
        ));
        if !view.components.is_empty() {
            evidence.append(&overview::components_panel(view, open.clone()));
        }
        if let Some(coverage) = &view.session_coverage {
            let mut coverage = coverage.clone();
            for row in view
                .settings
                .iter()
                .filter(|s| s.state == FindingState::Historical)
            {
                coverage.detail.facts.push(row.title.clone());
                coverage.detail.facts.extend(row.detail.facts.clone());
            }
            evidence.append(&overview::session_panel(&coverage, open.clone()));
        }
        let evidence_title = super::heading("Evidence & coverage", "title-2", 2);
        evidence.append(&evidence_title);

        for group in &view.groups {
            let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
            section.set_widget_name(&format!("setup-{:?}", group.area));
            section.add_css_class("card");
            section.add_css_class("gsa-evidence-card");
            let expander = super::expander(group.title);
            expander.add_css_class("gsa-evidence");
            let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
            body.set_margin_top(12);
            body.append(&label(
                &format!(
                    "{} evidence items · {} gaps",
                    group.evidence.len(),
                    group.gaps.len()
                ),
                "metadata",
            ));
            if group.findings.is_empty() {
                body.append(&label(EMPTY_FINDINGS, "dim-label"));
            }
            if group.evidence.is_empty() {
                body.append(&label(EMPTY_EVIDENCE, "dim-label"));
            }
            if group.gaps.is_empty() {
                body.append(&label(EMPTY_GAPS, "dim-label"));
            }
            for row in view.settings.iter().filter(|s| {
                s.is_diagnostic() && s.area == group.area && s.state != FindingState::Historical
            }) {
                body.append(&evidence_button(&row.detail, open.clone()));
            }
            for row in &group.evidence {
                body.append(&evidence_button(row, open.clone()));
            }
            for gap in &group.gaps {
                body.append(&evidence_button(
                    &gap.row(&view.installation, view.token),
                    open.clone(),
                ));
            }
            expander.set_child(Some(&body));
            section.append(&expander);
            evidence.append(&section);
        }
        let limits_card = gtk::Box::new(gtk::Orientation::Vertical, 8);
        limits_card.add_css_class("card");
        limits_card.add_css_class("gsa-evidence-card");
        let limits = super::expander("Report-wide limits");
        limits.add_css_class("gsa-evidence");
        let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
        body.set_margin_top(12);
        body.append(&label(GAP_LIMIT, "metadata"));
        if view.report_wide.is_empty() {
            body.append(&label(EMPTY_GAPS, "dim-label"));
        }
        for gap in &view.report_wide {
            body.append(&evidence_button(
                &gap.row(&view.installation, view.token),
                open.clone(),
            ));
        }
        limits.set_child(Some(&body));
        limits_card.append(&limits);
        evidence.append(&limits_card);

        let filters = self.filters.clone();
        let weak_category = category.downgrade();
        let weak_status = status.downgrade();
        let weak_preview = preview.downgrade();
        let weak_reset = reset.downgrade();
        let weak_search = search.downgrade();
        let weak_priorities: Vec<_> = priority_buttons
            .iter()
            .map(|(priority, button, count)| (*priority, button.downgrade(), count.downgrade()))
            .collect();
        let last_preview: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
        let suppress_filter_apply: Rc<Cell<bool>> = Rc::new(Cell::new(false));
        let apply: Rc<dyn Fn()> = {
            let last_preview = last_preview.clone();
            let suppress_filter_apply = suppress_filter_apply.clone();
            Rc::new(move || {
                if suppress_filter_apply.get() {
                    return;
                }
                let (Some(category), Some(status), Some(preview), Some(search)) = (
                    weak_category.upgrade(),
                    weak_status.upgrade(),
                    weak_preview.upgrade(),
                    weak_search.upgrade(),
                ) else {
                    return;
                };
                let area = category.selected();
                let state = status.selected();
                let show_preview = preview.is_visible() && preview.is_active();
                let priority = weak_priorities
                    .iter()
                    .find_map(|(priority, button, _)| {
                        button
                            .upgrade()
                            .filter(|b| b.is_active())
                            .map(|_| *priority)
                    })
                    .flatten();
                let selected = ViewFilters {
                    area,
                    state,
                    priority,
                    preview: show_preview,
                    query: search.text().chars().take(256).collect(),
                };
                preview_notice.set_visible(show_preview);
                filters.borrow_mut().insert(key.clone(), selected.clone());
                if let Some(reset) = weak_reset.upgrade() {
                    reset.set_sensitive(
                        area != 0 || state != 0 || priority.is_some() || !selected.query.is_empty(),
                    );
                }
                for (priority, button, count) in &weak_priorities {
                    if let (Some(button), Some(count)) = (button.upgrade(), count.upgrade()) {
                        let total = entries
                            .iter()
                            .filter(|(setting, _)| {
                                selected.matches_context(setting)
                                    && priority.is_none_or(|p| setting.priority == p)
                            })
                            .count();
                        count.set_label(&total.to_string());
                        if total == 0 {
                            button.add_css_class("gsa-empty");
                        } else {
                            button.remove_css_class("gsa-empty");
                        }
                        button.update_property(&[Property::Description(&format!(
                            "{total} matching findings. Counts follow search, category and status."
                        ))]);
                    }
                }
                let rebuild_cards = last_preview.get() != Some(show_preview);
                last_preview.set(Some(show_preview));
                let mut visible = 0;
                for (setting, child) in &entries {
                    if rebuild_cards {
                        child.set_child(Some(&setting_card(setting, open.clone(), show_preview)));
                    }
                    let show = selected.matches_context(setting)
                        && priority.is_none_or(|p| setting.priority == p);
                    child.set_visible(show);
                    visible += usize::from(show);
                }
                count.set_label(&format!("{visible} of {} shown", entries.len()));
                cards.set_visible(visible > 0);
                empty.set_visible(visible == 0);
            })
        };
        apply();
        for dropdown in [&category, &status] {
            let apply = apply.clone();
            dropdown.connect_selected_notify(move |_| apply());
        }
        for (_, button, _) in &priority_buttons {
            let apply = apply.clone();
            button.connect_toggled(move |button| {
                if button.is_active() {
                    apply();
                }
            });
        }
        let search_apply = apply.clone();
        search.connect_changed(move |_| search_apply());
        search.connect_stop_search(|entry| entry.set_text(""));
        let preview_apply = apply.clone();
        preview.connect_toggled(move |_| preview_apply());
        let weak_category = category.downgrade();
        let weak_status = status.downgrade();
        let weak_all = priority_buttons[0].1.downgrade();
        let weak_search = search.downgrade();
        let reset_apply = apply.clone();
        let reset_suppress = suppress_filter_apply.clone();
        reset.connect_clicked(move |_| {
            if let (Some(category), Some(status), Some(all), Some(search)) = (
                weak_category.upgrade(),
                weak_status.upgrade(),
                weak_all.upgrade(),
                weak_search.upgrade(),
            ) {
                reset_suppress.set(true);
                search.set_text("");
                category.set_selected(0);
                status.set_selected(0);
                all.set_active(true);
                reset_suppress.set(false);
                reset_apply();
            }
        });
    }
}

fn setting_card(setting: &SettingView, open: OpenDetail, preview: bool) -> gtk::Button {
    let summary = setting.card_summary(preview);
    let button = gtk::Button::new();
    button.set_widget_name(&setting.detail.id);
    button.add_css_class("gsa-setting");
    let (tone, icon) = priority_style(setting);
    button.add_css_class(tone);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let current = gtk::Box::new(gtk::Orientation::Vertical, 5);
    current.add_css_class("gsa-setting-main");
    let title = label(&summary.title, "gsa-setting-title");
    if setting.control.is_some() {
        title.add_css_class("gsa-assignment");
    }
    current.append(&title);
    if let Some(value) = &summary.value {
        let value = label(value, "gsa-value");
        current.append(&value);
    }
    if let Some(note) = summary.note {
        let note = label(note, "metadata");
        current.append(&note);
    }
    content.append(&current);
    content.append(&priority_badge(summary.status, tone, icon));
    if let Some(action) = &summary.action {
        let action = label(action, "gsa-card-action");
        content.append(&action);
    }
    let explanation = label(&summary.description, "gsa-reason");
    content.append(&explanation);
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let location = label(summary.location, "metadata");
    location.set_hexpand(true);
    footer.append(&location);
    footer.append(&label("More info", "gsa-detail-link"));
    footer.append(&gtk::Image::from_icon_name("go-next-symbolic"));
    content.append(&footer);
    button.set_child(Some(&content));
    button.update_property(&[
        Property::Label(&format!("{}. {}", summary.title, summary.status)),
        Property::Description(&format!(
            "Current: {}. {}. {}. {}. More info",
            summary.value.as_deref().unwrap_or(&summary.title),
            summary.note.unwrap_or(""),
            summary.action.as_deref().unwrap_or(summary.status),
            summary.description,
        )),
    ]);
    let detail = DetailContent::Setting {
        setting: Box::new(setting.clone()),
        preview,
    };
    button.connect_clicked(move |_| open(detail.clone()));
    button
}

pub(super) fn priority_style(setting: &SettingView) -> (&'static str, &'static str) {
    match setting.state {
        FindingState::Keep => ("gsa-good", "object-select-symbolic"),
        FindingState::Change | FindingState::Conditional | FindingState::Overlap => {
            match setting.priority {
                FindingPriority::High => ("gsa-high", "dialog-warning-symbolic"),
                FindingPriority::Medium => ("gsa-medium", "preferences-system-symbolic"),
                FindingPriority::Low => ("gsa-low", "edit-clear-all-symbolic"),
                FindingPriority::None => ("gsa-neutral", "dialog-information-symbolic"),
            }
        }
        _ => ("gsa-neutral", "dialog-information-symbolic"),
    }
}

fn reviewed_comparison(setting: &SettingView, current: &str, suggested: &str) -> gtk::FlowBox {
    let values = gtk::FlowBox::builder()
        .focusable(false)
        .can_focus(false)
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .homogeneous(true)
        .column_spacing(8)
        .row_spacing(6)
        .build();
    values.add_css_class(priority_style(setting).0);
    let (target, icon) = if setting.state == FindingState::Keep {
        ("Keep this value", "object-select-symbolic")
    } else {
        ("Recommended", "go-next-symbolic")
    };
    let assignment_prefix = setting.control.as_ref().map(|c| format!("{}=", c.name));
    let current_source = setting.control.as_ref().and_then(|c| c.location);
    for (caption, value, role, symbol, source_opt) in [
        ("Current", current, "gsa-current", None, current_source),
        (target, suggested, "gsa-recommended", Some(icon), None),
    ] {
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 4);
        cell.add_css_class("gsa-value-cell");
        cell.add_css_class(role);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        if let Some(symbol) = symbol {
            let marker = gtk::Image::from_icon_name(symbol);
            marker.set_pixel_size(14);
            header.append(&marker);
        }
        let cap_lbl = label(caption, "gsa-value-caption");
        cap_lbl.set_valign(gtk::Align::Center);
        if source_opt.is_some() {
            cap_lbl.set_hexpand(true);
            cap_lbl.set_xalign(0.0);
        }
        header.append(&cap_lbl);
        if let Some(src) = source_opt {
            let src_lbl = label(src, "gsa-value-source");
            if !src.starts_with("GSA ") {
                src_lbl.add_css_class("gsa-source-external");
            }
            src_lbl.set_halign(gtk::Align::End);
            src_lbl.set_valign(gtk::Align::Center);
            src_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            src_lbl.set_single_line_mode(true);
            src_lbl.set_tooltip_text(Some(src));
            header.append(&src_lbl);
        }
        cell.append(&header);
        let literal = label(value, "gsa-value");
        if current != suggested
            && let Some(prefix) = &assignment_prefix
            && let Some(suffix) = value.strip_prefix(prefix)
        {
            literal.set_markup(&format!(
                "{}<span weight='heavy' size='larger'>{}</span>",
                gtk::glib::markup_escape_text(prefix),
                gtk::glib::markup_escape_text(suffix),
            ));
        }
        cell.append(&literal);
        flow_item(&values, &cell);
    }
    values
}

pub(super) fn value_comparison(setting: &SettingView, preview: bool) -> gtk::Box {
    let comparison = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    if let Some(change) = setting.reviewed_change() {
        let (current, suggested) = setting.reviewed_values(change);
        let values = reviewed_comparison(setting, &current, &suggested);
        values.set_hexpand(true);
        comparison.append(&values);
        return comparison;
    }
    let (suggested_label, suggested) = setting.comparison(preview);
    let current_source = setting.control.as_ref().and_then(|c| c.location);
    for (index, (name, value, source_opt)) in [
        (
            setting.current_caption(),
            setting.current.as_str(),
            current_source,
        ),
        (suggested_label, suggested, None),
    ]
    .into_iter()
    .enumerate()
    {
        if index > 0 {
            comparison.append(&gtk::Image::from_icon_name("go-next-symbolic"));
        }
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 6);
        cell.set_hexpand(true);
        cell.add_css_class("gsa-value-cell");
        if let Some(src) = source_opt {
            let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let cap_lbl = label(name, "metadata");
            cap_lbl.set_hexpand(true);
            cap_lbl.set_xalign(0.0);
            cap_lbl.set_valign(gtk::Align::Center);
            header.append(&cap_lbl);
            let src_lbl = label(src, "gsa-value-source");
            if !src.starts_with("GSA ") {
                src_lbl.add_css_class("gsa-source-external");
            }
            src_lbl.set_halign(gtk::Align::End);
            src_lbl.set_valign(gtk::Align::Center);
            src_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            src_lbl.set_single_line_mode(true);
            src_lbl.set_tooltip_text(Some(src));
            header.append(&src_lbl);
            cell.append(&header);
        } else {
            cell.append(&label(name, "metadata"));
        }
        cell.append(&label(value, "gsa-value"));
        comparison.append(&cell);
    }
    comparison
}

pub(super) fn priority_badge(caption: &str, class: &str, icon: &str) -> gtk::Box {
    let badge = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    badge.add_css_class("gsa-priority");
    badge.add_css_class(class);
    badge.set_halign(gtk::Align::Start);
    badge.append(&gtk::Image::from_icon_name(icon));
    badge.append(&label(caption, "gsa-priority-label"));
    badge
}

fn evidence_button(row: &EvidenceRow, open: OpenDetail) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_widget_name(&row.id);
    button.set_child(Some(&label(&row.title, "body")));
    button.update_property(&[Property::Label(&row.title)]);
    let row = row.clone();
    button.connect_clicked(move |_| open(DetailContent::Evidence(row.clone())));
    button
}

#[cfg(test)]
mod tests;
