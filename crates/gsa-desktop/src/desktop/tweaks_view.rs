//! Categorized Tweaks Catalog widget with tri-state Global -> Per-Game inheritance,
//! smart relevance folding, closed typed value controls, in-place row updates,
//! and zero-side-effect staging into a pinned Pending Changes bar.
use super::{
    apply_profile_dialog::{self, ApplyDialogOutcome, ProfileChangeSet, StagedReviewContext},
    clear,
    detail_view::{CatalogTweakDetail, DetailContent},
    expander,
    gamescope_section::{GamescopeSection, GamescopeSectionArgs, GamescopeUpdateArgs},
    label, show_toast,
};
use crate::{
    gamescope_profile::GsaGamescopeConfig,
    launch_profile::{
        GsaLaunchProfile, GsaLookupEntry, GsaProfileStore, GsaWrapper, MAX_ENV_ENTRIES,
        resolve_gsa_run_command,
    },
    launcher_setup::LauncherTarget,
    tweak_catalog::{
        self, DXVK_HUD_FLAGS, EffectiveRowState, RelevanceContext, StagedEnvAction,
        StagedProfileDraft, StagedWrapperAction, TweakCategory, TweakControl, TweakSpec,
        TweakTarget, validate_control_value,
    },
    workspace::{
        FindingPriority, FindingState, HostWrappersDiagnostic, ProfileAction, ProfileItem,
        ProfileScopeAdvice, SettingView,
    },
};
use adw::prelude::*;
use gtk::{accessible::Property, glib};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CatalogFilter {
    RecommendedAndActive,
    Compatible,
    All,
}

#[derive(Clone)]
pub(super) struct AdviceOverlay {
    pub priority: FindingPriority,
    pub state: FindingState,
    pub recommended_value: Option<String>,
    pub setting: Option<Box<SettingView>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DiscoveredGpuOption {
    pub pci_id: String,
    pub label: String,
}

#[derive(Clone)]
pub(super) struct TweaksContext {
    pub is_global_page: bool,
    pub initial_filter: CatalogFilter,
    pub launcher: String,
    pub game_title: Option<String>,
    pub game_key: Option<String>,
    pub lookup: Option<GsaLookupEntry>,
    pub launcher_target: Option<LauncherTarget>,
    pub gsa_wrapper_active: bool,
    pub setup_label: Option<String>,
    pub setup_command: Option<String>,
    pub setup_note: Option<String>,
    pub host_wrappers: Option<HostWrappersDiagnostic>,
    pub relevance: RelevanceContext,
    pub gpus: Vec<DiscoveredGpuOption>,
    pub advice_by_id: BTreeMap<String, AdviceOverlay>,
    pub external_by_id: BTreeMap<String, String>,
    pub external_gamescope: Option<GsaGamescopeConfig>,
    pub read_only_mode: bool,
}

impl Default for TweaksContext {
    fn default() -> Self {
        Self {
            is_global_page: true,
            initial_filter: CatalogFilter::Compatible,
            launcher: "All launchers".into(),
            game_title: None,
            game_key: None,
            lookup: None,
            launcher_target: None,
            gsa_wrapper_active: false,
            setup_label: None,
            setup_command: None,
            setup_note: None,
            host_wrappers: None,
            relevance: RelevanceContext::default(),
            gpus: Vec::new(),
            advice_by_id: BTreeMap::new(),
            external_by_id: BTreeMap::new(),
            external_gamescope: None,
            read_only_mode: false,
        }
    }
}

struct CascadeMenuRefs {
    revert_btn: gtk::Button,
    unset_btn: gtk::Button,
    global_btn: gtk::Button,
    global_val: Rc<RefCell<String>>,
}

struct TweakRowHandle {
    spec: &'static TweakSpec,
    row: gtk::Box,
    info: gtk::Box,
    state_pill: gtk::Label,
    rec_chip: gtk::Label,
    detail_btn: gtk::Button,
    detail_eff_text: Rc<RefCell<String>>,
    cascade: Option<CascadeMenuRefs>,
    sync_control: Rc<dyn Fn(&EffectiveRowState)>,
    search_text: String,
}

struct CategorySectionHandle {
    section: gtk::Box,
    rec_pill: gtk::Label,
    act_pill: gtk::Label,
    primary_rows: Vec<TweakRowHandle>,
    folded_rows: Vec<TweakRowHandle>,
    fold_exp: Option<gtk::Expander>,
    fold_inner: Option<gtk::Widget>,
    user_fold_expanded: Rc<Cell<bool>>,
}

/// Reusable categorized Tweaks Catalog mounted on both Page 2 (Global Profile)
/// and Page 3 (Game Workspace -> Tweaks & Advice).
#[derive(Clone)]
pub(super) struct TweaksView {
    pub root: gtk::Box,
    pub gamescope_root: gtk::Box,
    pub pending_bar: gtk::Box,
    sections_box: gtk::Box,
    empty_box: gtk::Box,
    empty_label: gtk::Label,
    browse_compat_btn: gtk::Button,
    gamescope_host: gtk::Box,
    gamescope_search_entry: gtk::SearchEntry,
    gamescope_error_label: gtk::Label,
    gamescope_section: Rc<RefCell<Option<GamescopeSection>>>,
    toolbar_row: gtk::Box,
    search_entry: gtk::SearchEntry,
    filter_rec_btn: gtk::ToggleButton,
    filter_compat_btn: gtk::ToggleButton,
    filter_all_btn: gtk::ToggleButton,
    filter: Rc<Cell<CatalogFilter>>,
    two_columns: Rc<Cell<bool>>,
    gamescope_adv_expanded: Rc<Cell<Option<bool>>>,
    entries_pill: gtk::Label,
    active_switch: gtk::Switch,
    paused_banner: gtk::Box,
    pending_label: gtk::Label,
    apply_btn: gtk::Button,
    applying: Rc<Cell<bool>>,
    error_label: gtk::Label,
    store: Rc<Option<GsaProfileStore>>,
    ctx: Rc<RefCell<TweaksContext>>,
    saved_global: Rc<RefCell<Option<GsaLaunchProfile>>>,
    saved_game: Rc<RefCell<Option<GsaLaunchProfile>>>,
    draft: Rc<RefCell<StagedProfileDraft>>,
    section_handles: Rc<RefCell<Vec<CategorySectionHandle>>>,
    suppress_active_signal: Rc<Cell<bool>>,
    suppress_filter_signal: Rc<Cell<bool>>,
    suppress_control_signal: Rc<Cell<bool>>,
    on_detail: Rc<dyn Fn(DetailContent)>,
    on_saved: Rc<dyn Fn(ApplyDialogOutcome)>,
}

type ControlUpdater = Rc<dyn Fn(&EffectiveRowState)>;
type RowControlPair = (gtk::Widget, ControlUpdater);

impl TweaksView {
    pub fn new(
        store_override: Option<GsaProfileStore>,
        initial_ctx: TweaksContext,
        on_detail: impl Fn(DetailContent) + 'static,
        on_saved: impl Fn(ApplyDialogOutcome) + 'static,
    ) -> Self {
        let store = Rc::new(store_override.or_else(|| GsaProfileStore::from_environment().ok()));

        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_widget_name("gsa-tweaks-catalog");
        root.set_hexpand(true);

        // Top controls bar
        let controls = gtk::Box::new(gtk::Orientation::Vertical, 8);

        let search_entry = gtk::SearchEntry::builder()
            .placeholder_text("Search tweaks, env vars, or flags…")
            .hexpand(true)
            .build();
        search_entry.set_widget_name("gsa-tweaks-search");
        search_entry.update_property(&[Property::Label("Search tweaks and environment variables")]);
        controls.append(&search_entry);

        let filter_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        filter_box.add_css_class("linked");
        filter_box.add_css_class("gsa-mode-toggle");
        filter_box.set_halign(gtk::Align::Start);
        let f_rec = gtk::ToggleButton::with_label("Active");
        f_rec.set_widget_name("gsa-filter-active");
        f_rec.update_property(&[Property::Label("Filter: Active and recommended tweaks")]);
        f_rec.set_tooltip_text(Some(
            "Show only GSA recommended and currently active tweaks",
        ));
        let f_compat = gtk::ToggleButton::with_label("Compatible");
        f_compat.set_widget_name("gsa-filter-compatible");
        f_compat.update_property(&[Property::Label("Filter: Compatible tweaks")]);
        f_compat.set_tooltip_text(Some(
            "Show hardware/API-relevant tweaks (fold cross-vendor & debug flags)",
        ));
        let f_all = gtk::ToggleButton::with_label("All");
        f_all.set_widget_name("gsa-filter-all");
        f_all.update_property(&[Property::Label("Filter: All tweaks")]);
        f_all.set_tooltip_text(Some("Show all allowlisted env vars and wrappers unfolded"));
        let initial_filter = initial_ctx.initial_filter;
        f_compat.set_group(Some(&f_rec));
        f_all.set_group(Some(&f_rec));
        match initial_filter {
            CatalogFilter::RecommendedAndActive => f_rec.set_active(true),
            CatalogFilter::Compatible => f_compat.set_active(true),
            CatalogFilter::All => f_all.set_active(true),
        }
        filter_box.append(&f_rec);
        filter_box.append(&f_compat);
        filter_box.append(&f_all);

        let status_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let active_lbl = label("Profile active", "caption");
        active_lbl.set_wrap(false);
        let active_switch = gtk::Switch::new();
        active_switch.set_widget_name("gsa-profile-active-switch");
        active_switch.set_valign(gtk::Align::Center);
        active_switch.set_active(true);
        active_switch.update_property(&[Property::Label("Profile active")]);
        active_switch.set_tooltip_text(Some(
            "Turn off to temporarily pause this profile without deleting your settings",
        ));

        let entries_pill = label("0 / 64 env", "gsa-scope-pill");
        entries_pill.add_css_class("gsa-neutral");
        entries_pill.set_widget_name("gsa-entries-counter");
        entries_pill.set_wrap(false);

        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        status_row.set_hexpand(true);
        status_row.append(&spacer);
        status_row.append(&active_lbl);
        status_row.append(&active_switch);
        status_row.append(&entries_pill);

        let toolbar_row = gtk::Box::new(gtk::Orientation::Vertical, 8);
        toolbar_row.append(&filter_box);
        toolbar_row.append(&status_row);
        controls.append(&toolbar_row);

        let paused_banner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        paused_banner.add_css_class("gsa-notice-banner");
        paused_banner.set_widget_name("gsa-profile-paused-banner");
        paused_banner.append(&label(
            "Profile paused — gsa-run will ignore this file until you turn Profile active back on.",
            "gsa-notice-text",
        ));
        paused_banner.set_visible(false);
        controls.append(&paused_banner);

        let error_label = label("", "error");
        error_label.set_visible(false);
        controls.append(&error_label);

        root.append(&controls);

        let sections_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
        sections_box.set_hexpand(true);
        root.append(&sections_box);

        let empty_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        empty_box.add_css_class("gsa-tweak-section");
        let empty_label = label(
            "No active or recommended tweaks for this game yet.",
            "dim-label",
        );
        let browse_compat_btn = gtk::Button::with_label("Browse Compatible tweaks");
        browse_compat_btn.set_halign(gtk::Align::Start);
        browse_compat_btn.set_widget_name("gsa-browse-compatible-tweaks");
        browse_compat_btn.update_property(&[Property::Label("Browse Compatible tweaks")]);
        empty_box.append(&empty_label);
        empty_box.append(&browse_compat_btn);
        empty_box.set_visible(false);
        root.append(&empty_box);

        // Dedicated Gamescope Compositor panel
        let gamescope_root = gtk::Box::new(gtk::Orientation::Vertical, 10);
        gamescope_root.set_widget_name("gsa-gamescope-panel");
        gamescope_root.set_hexpand(true);

        let gamescope_search_entry = gtk::SearchEntry::builder()
            .placeholder_text("Search Gamescope options (e.g. cursor, hdr, fsr, vrr)…")
            .hexpand(true)
            .build();
        gamescope_search_entry.set_widget_name("gsa-gamescope-search");
        gamescope_search_entry
            .update_property(&[Property::Label("Search Gamescope compositor options")]);
        gamescope_root.append(&gamescope_search_entry);

        let gamescope_error_label = label("", "error");
        gamescope_error_label.set_visible(false);
        gamescope_root.append(&gamescope_error_label);

        let gamescope_host = gtk::Box::new(gtk::Orientation::Vertical, 10);
        gamescope_host.set_hexpand(true);
        gamescope_root.append(&gamescope_host);

        // Pinned Pending Changes Bar
        let pending_bar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        pending_bar.add_css_class("gsa-pending-bar");
        pending_bar.set_widget_name("gsa-pending-changes-bar");
        pending_bar.set_visible(false);

        let pending_label = label("0 pending changes", "heading");
        pending_label.set_hexpand(true);
        let discard_btn = gtk::Button::with_label("Discard");
        discard_btn.set_widget_name("gsa-pending-discard");
        discard_btn.update_property(&[Property::Description("Discard pending tweak changes")]);
        let review_btn = gtk::Button::with_label("Apply");
        review_btn.set_widget_name("gsa-pending-review-apply");
        review_btn.add_css_class("suggested-action");
        review_btn.update_property(&[Property::Description("Apply pending tweak changes")]);

        pending_bar.append(&pending_label);
        pending_bar.append(&discard_btn);
        pending_bar.append(&review_btn);

        let view = Self {
            root,
            gamescope_root,
            pending_bar,
            sections_box,
            empty_box,
            empty_label,
            browse_compat_btn: browse_compat_btn.clone(),
            gamescope_host,
            gamescope_search_entry,
            gamescope_error_label,
            gamescope_section: Rc::new(RefCell::new(None)),
            toolbar_row,
            search_entry,
            filter_rec_btn: f_rec.clone(),
            filter_compat_btn: f_compat.clone(),
            filter_all_btn: f_all.clone(),
            filter: Rc::new(Cell::new(initial_filter)),
            two_columns: Rc::new(Cell::new(false)),
            gamescope_adv_expanded: Rc::new(Cell::new(None)),
            entries_pill,
            active_switch,
            paused_banner,
            pending_label,
            apply_btn: review_btn.clone(),
            applying: Rc::new(Cell::new(false)),
            error_label,
            store,
            ctx: Rc::new(RefCell::new(initial_ctx)),
            saved_global: Rc::new(RefCell::new(None)),
            saved_game: Rc::new(RefCell::new(None)),
            draft: Rc::new(RefCell::new(StagedProfileDraft::default())),
            section_handles: Rc::new(RefCell::new(Vec::new())),
            suppress_active_signal: Rc::new(Cell::new(false)),
            suppress_filter_signal: Rc::new(Cell::new(false)),
            suppress_control_signal: Rc::new(Cell::new(false)),
            on_detail: Rc::new(on_detail),
            on_saved: Rc::new(on_saved),
        };

        {
            let compat_w = view.filter_compat_btn.downgrade();
            browse_compat_btn.connect_clicked(move |_| {
                if let Some(btn) = compat_w.upgrade() {
                    btn.set_active(true);
                }
            });
        }

        // Search updates visibility in place (zero widget destruction)
        {
            let v = view.clone();
            view.search_entry.connect_search_changed(move |_| {
                v.sync_in_place();
            });
        }
        {
            let v = view.clone();
            view.gamescope_search_entry
                .connect_search_changed(move |_| {
                    v.sync_gamescope_in_place();
                });
        }
        for (btn, mode) in [
            (f_rec, CatalogFilter::RecommendedAndActive),
            (f_compat, CatalogFilter::Compatible),
            (f_all, CatalogFilter::All),
        ] {
            let v = view.clone();
            btn.connect_toggled(move |b| {
                if v.suppress_filter_signal.get() {
                    return;
                }
                if b.is_active() {
                    v.filter.set(mode);
                    v.rebuild_tweaks_layout();
                }
            });
        }

        // Wire Profile Active switch
        {
            let v = view.clone();
            view.active_switch.connect_state_set(move |_, active| {
                if v.suppress_active_signal.get() {
                    return glib::Propagation::Proceed;
                }
                let is_global = v.ctx.borrow().is_global_page;
                if is_global {
                    v.draft
                        .borrow_mut()
                        .stage_global_enabled(v.saved_global.borrow().as_ref(), active);
                } else {
                    v.draft
                        .borrow_mut()
                        .stage_game_enabled(v.saved_game.borrow().as_ref(), active);
                }
                v.refresh_chrome();
                glib::Propagation::Proceed
            });
        }

        // Wire Discard & Apply
        {
            let v = view.clone();
            discard_btn.connect_clicked(move |_| {
                v.draft.borrow_mut().clear();
                v.error_label.set_visible(false);
                v.gamescope_error_label.set_visible(false);
                v.sync_in_place();
            });
        }
        {
            let v = view.clone();
            review_btn.connect_clicked(move |btn| {
                v.on_apply_clicked(btn);
            });
        }

        view.reload_from_store_with_fallback(true);
        view
    }

    pub fn set_two_columns(&self, two_cols: bool) {
        self.toolbar_row.set_orientation(if two_cols {
            gtk::Orientation::Horizontal
        } else {
            gtk::Orientation::Vertical
        });
        if self.two_columns.replace(two_cols) != two_cols {
            self.rebuild();
        }
    }

    pub fn set_context(&self, ctx: TweaksContext) {
        let initial_filter = ctx.initial_filter;
        self.ctx.replace(ctx);
        self.draft.borrow_mut().clear();
        self.error_label.set_visible(false);
        self.gamescope_error_label.set_visible(false);
        self.set_filter_programmatic(initial_filter);
        self.reload_from_store_with_fallback(true);
    }

    pub fn reload_from_store(&self) {
        self.reload_from_store_with_fallback(false);
    }

    fn reload_from_store_with_fallback(&self, allow_fallback: bool) {
        if let Some(store) = self.store.as_ref() {
            let g = store.load_global().ok().flatten();
            let p = self
                .ctx
                .borrow()
                .game_key
                .as_deref()
                .and_then(|k| store.load_game(k).ok().flatten());
            self.saved_global.replace(g);
            self.saved_game.replace(p);
        }
        if allow_fallback && self.filter.get() == CatalogFilter::RecommendedAndActive {
            let active_count = self.count_active_recommended_items();
            if active_count == 0 {
                self.set_filter_programmatic(CatalogFilter::Compatible);
            }
        }
        self.rebuild();
    }

    fn set_filter_programmatic(&self, mode: CatalogFilter) {
        self.filter.set(mode);
        self.suppress_filter_signal.set(true);
        match mode {
            CatalogFilter::RecommendedAndActive => self.filter_rec_btn.set_active(true),
            CatalogFilter::Compatible => self.filter_compat_btn.set_active(true),
            CatalogFilter::All => self.filter_all_btn.set_active(true),
        }
        self.suppress_filter_signal.set(false);
    }

    fn count_active_recommended_items(&self) -> usize {
        let ctx = self.ctx.borrow();
        let saved_g = self.saved_global.borrow();
        let saved_p = self.saved_game.borrow();
        let draft = self.draft.borrow();
        let mut count = 0usize;
        for spec in tweak_catalog::CATALOG {
            let effective = self.compute_effective_with(
                spec,
                ctx.is_global_page,
                &draft,
                saved_g.as_ref(),
                saved_p.as_ref(),
            );
            let is_active = !matches!(effective, EffectiveRowState::NotSet);
            let was_saved_active = self.was_saved_active_with(
                spec,
                ctx.is_global_page,
                saved_g.as_ref(),
                saved_p.as_ref(),
            );
            let is_recommended = ctx
                .advice_by_id
                .get(spec.id)
                .is_some_and(|a| a.state.actionable());
            let has_external = ctx.external_by_id.contains_key(spec.id);
            if is_active || was_saved_active || is_recommended || has_external {
                count += 1;
            }
        }
        count
    }

    /// Stage GSA's recommended `ProfileItem`s cleanly in memory without writing to disk.
    pub fn stage_recommended(&self, items: &[ProfileItem]) -> usize {
        let mut staged = 0usize;
        let saved_g = self.saved_global.borrow().clone();
        let saved_p = self.saved_game.borrow().clone();
        let mut draft = self.draft.borrow_mut();
        for item in items {
            let Some(spec) = tweak_catalog::find_spec(&item.name) else {
                continue;
            };
            let prev = draft.clone();
            let to_global = item.scope == ProfileScopeAdvice::GlobalDefault
                && matches!(item.action, ProfileAction::Enable | ProfileAction::Keep);
            match (spec.target, item.action) {
                (TweakTarget::Env(key), ProfileAction::Enable | ProfileAction::Keep) => {
                    let Some(val) = item
                        .value
                        .clone()
                        .or_else(|| has_safe_default_on(spec).then(|| spec.default_on.to_owned()))
                    else {
                        continue;
                    };
                    let _ = if to_global {
                        draft.stage_global_env(saved_g.as_ref(), key, StagedEnvAction::Set(val))
                    } else {
                        draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Set(val))
                    };
                }
                (TweakTarget::Env(key), ProfileAction::Disable) => {
                    let _ = draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Unset);
                }
                (TweakTarget::Wrapper(w), ProfileAction::Enable | ProfileAction::Keep) => {
                    if to_global {
                        draft.stage_global_wrapper(
                            saved_g.as_ref(),
                            w,
                            StagedWrapperAction::Enable,
                        );
                    } else {
                        draft.stage_game_wrapper(saved_p.as_ref(), w, StagedWrapperAction::Enable);
                    }
                }
                (TweakTarget::Wrapper(w), ProfileAction::Disable) => {
                    draft.stage_game_wrapper(saved_p.as_ref(), w, StagedWrapperAction::Disable);
                }
            }
            if *draft != prev {
                staged += 1;
            }
        }
        drop(draft);
        if staged > 0 && self.filter.get() == CatalogFilter::RecommendedAndActive {
            self.rebuild_tweaks_layout();
        } else {
            self.sync_in_place();
        }
        staged
    }

    /// Stage a single recommended `ProfileItem` cleanly in memory without writing to disk.
    pub fn stage_single_item(&self, item: &ProfileItem) -> bool {
        self.stage_recommended(std::slice::from_ref(item)) > 0
    }

    pub fn focus_search(&self) -> bool {
        if self.root.is_mapped() {
            self.search_entry.grab_focus()
        } else if self.gamescope_root.is_mapped() {
            self.gamescope_search_entry.grab_focus()
        } else {
            false
        }
    }

    fn on_apply_clicked(&self, parent: &impl IsA<gtk::Widget>) {
        if self.applying.get() {
            return;
        }
        let ctx = self.ctx.borrow().clone();
        let draft = self.draft.borrow().clone();
        if draft.is_empty() {
            return;
        }
        let store = match (*self.store)
            .clone()
            .map(Ok)
            .unwrap_or_else(GsaProfileStore::from_environment)
        {
            Ok(s) => s,
            Err(err) => {
                self.show_apply_error(parent, &err);
                return;
            }
        };
        let fallback_cmd = || {
            let base = resolve_gsa_run_command();
            if ctx.launcher == "Steam" {
                format!("{base} %command%")
            } else {
                base
            }
        };
        let setup_command = ctx.setup_command.clone().or_else(|| Some(fallback_cmd()));
        let setup_label = ctx.setup_label.clone().or_else(|| {
            (ctx.launcher == "Steam")
                .then(|| "Steam → Properties → General → Launch Options".to_owned())
        });
        let setup_note = ctx.setup_note.clone().or_else(|| {
            (ctx.launcher == "Steam").then(|| {
                "Paste this once into Steam Launch Options so GSA profiles apply automatically."
                    .to_owned()
            })
        });
        let direct_mode = ctx.is_global_page || ctx.gsa_wrapper_active;
        let review_ctx = StagedReviewContext {
            launcher: ctx.launcher.clone(),
            game_title: ctx.game_title.clone(),
            game_key: ctx.game_key.clone(),
            lookup: ctx.lookup.clone(),
            launcher_target: ctx.launcher_target.clone(),
            gsa_wrapper_active: ctx.gsa_wrapper_active,
            setup_label,
            setup_command,
            setup_note,
        };
        let change_set = ProfileChangeSet::from_staged_draft(&review_ctx, &draft);

        if direct_mode {
            let change_count = draft.change_count();
            let target_label = if ctx.is_global_page {
                "Global profile"
            } else {
                "game profile"
            };
            let reminder = if !ctx.is_global_page && !ctx.gsa_wrapper_active {
                if ctx.launcher == "Steam" {
                    " · set `gsa-run %command%` in Steam to activate"
                } else {
                    " · enable gsa-run in Advice to activate"
                }
            } else {
                ""
            };
            let summary = format!(
                "Applied {change_count} change{} to {target_label}{reminder}",
                if change_count == 1 { "" } else { "s" }
            );
            self.applying.set(true);
            self.apply_btn.set_sensitive(false);
            let v = self.clone();
            let host = parent.clone();
            apply_profile_dialog::apply_change_set_direct_with_store(
                store,
                parent,
                change_set,
                summary,
                move |res| {
                    v.applying.set(false);
                    v.apply_btn.set_sensitive(true);
                    match res {
                        Ok(outcome) => {
                            v.draft.borrow_mut().clear();
                            v.error_label.set_visible(false);
                            v.gamescope_error_label.set_visible(false);
                            v.reload_from_store();
                            (v.on_saved)(outcome);
                        }
                        Err(err) => {
                            v.show_apply_error(&host, &err);
                        }
                    }
                },
            );
            return;
        }

        let v = self.clone();
        let anchor = parent.clone().upcast::<gtk::Widget>();
        let dialog = apply_profile_dialog::open_change_set_with_store(
            store,
            change_set,
            Some(anchor),
            move |outcome| {
                v.draft.borrow_mut().clear();
                v.error_label.set_visible(false);
                v.gamescope_error_label.set_visible(false);
                if outcome.launcher.is_some() {
                    v.ctx.borrow_mut().gsa_wrapper_active = true;
                }
                v.reload_from_store();
                (v.on_saved)(outcome);
            },
        );
        dialog.present(Some(parent));
    }

    fn show_apply_error(&self, parent: &impl IsA<gtk::Widget>, err: &str) {
        self.error_label.set_label(err);
        self.error_label.set_visible(true);
        self.gamescope_error_label.set_label(err);
        self.gamescope_error_label.set_visible(true);
        show_toast(parent, &format!("Could not save profile: {err}"));
    }

    fn refresh_chrome(&self) {
        let ctx = self.ctx.borrow();
        let is_global = ctx.is_global_page;
        let read_only = ctx.read_only_mode;
        let gsa_active = ctx.gsa_wrapper_active;
        drop(ctx);
        let draft = self.draft.borrow();
        let saved_g = self.saved_global.borrow();
        let saved_p = self.saved_game.borrow();

        let (env_count, enabled) = if is_global {
            let p = draft.preview_global(saved_g.as_ref());
            (p.env.len(), p.enabled)
        } else {
            let p = draft.preview_game(saved_p.as_ref());
            (p.env.len(), p.enabled)
        };

        self.entries_pill
            .set_label(&format!("{env_count} / {MAX_ENV_ENTRIES} env"));
        self.suppress_active_signal.set(true);
        self.active_switch.set_active(enabled);
        self.active_switch.set_sensitive(!read_only);
        self.suppress_active_signal.set(false);
        self.paused_banner.set_visible(!enabled);

        let changes = draft.change_count();
        self.pending_bar.set_visible(!read_only && changes > 0);
        self.pending_label.set_label(&format!(
            "{changes} pending change{}",
            if changes == 1 { "" } else { "s" }
        ));
        self.apply_btn.set_label(if is_global || gsa_active {
            "Apply"
        } else {
            "Review & Apply…"
        });
    }

    fn rebuild_gamescope(&self) {
        clear(&self.gamescope_host);
        let ctx = self.ctx.borrow().clone();
        let query = self
            .gamescope_search_entry
            .text()
            .trim()
            .to_ascii_lowercase();
        let two_cols = self.two_columns.get();
        let saved_g = self.saved_global.borrow().clone();
        let saved_p = self.saved_game.borrow().clone();
        let draft = self.draft.borrow().clone();
        let preview_g = draft.preview_global(saved_g.as_ref());
        let preview_p = draft.preview_game(saved_p.as_ref());
        let g_gs = preview_g.gamescope.clone().unwrap_or_default();
        let p_gs = preview_p.gamescope.clone().unwrap_or_default();

        let v_gs = self.clone();
        let is_global_gs = ctx.is_global_page;
        let gs_section = GamescopeSection::new(GamescopeSectionArgs {
            is_global_page: is_global_gs,
            read_only: ctx.read_only_mode,
            two_cols,
            query,
            global_cfg: g_gs,
            game_cfg: p_gs,
            external_steam_cfg: ctx.external_gamescope.clone(),
            host_gamescope_installed: ctx.host_wrappers.as_ref().map(|w| w.gamescope),
            adv_expanded: self.gamescope_adv_expanded.clone(),
            on_update: Rc::new(move |next_cfg| {
                let res = if is_global_gs {
                    v_gs.draft
                        .borrow_mut()
                        .stage_global_gamescope(v_gs.saved_global.borrow().as_ref(), next_cfg)
                } else {
                    v_gs.draft
                        .borrow_mut()
                        .stage_game_gamescope(v_gs.saved_game.borrow().as_ref(), next_cfg)
                };
                if let Err(err) = res {
                    v_gs.gamescope_error_label.set_label(&err);
                    v_gs.gamescope_error_label.set_visible(true);
                } else {
                    v_gs.gamescope_error_label.set_visible(false);
                }
                v_gs.sync_in_place();
            }),
        });
        self.gamescope_host.append(&gs_section.root);
        self.gamescope_section.replace(Some(gs_section));
    }

    fn sync_gamescope_in_place(&self) {
        if let Some(s) = self.gamescope_section.borrow().as_ref() {
            let ctx = self.ctx.borrow().clone();
            let query = self
                .gamescope_search_entry
                .text()
                .trim()
                .to_ascii_lowercase();
            let saved_g = self.saved_global.borrow().clone();
            let saved_p = self.saved_game.borrow().clone();
            let draft = self.draft.borrow().clone();
            let preview_g = draft.preview_global(saved_g.as_ref());
            let preview_p = draft.preview_game(saved_p.as_ref());
            let g_gs = preview_g.gamescope.clone().unwrap_or_default();
            let p_gs = preview_p.gamescope.clone().unwrap_or_default();
            s.update(GamescopeUpdateArgs {
                query,
                global_cfg: g_gs,
                game_cfg: p_gs,
                external_steam_cfg: ctx.external_gamescope,
                host_gamescope_installed: ctx.host_wrappers.as_ref().map(|w| w.gamescope),
            });
        } else {
            self.rebuild_gamescope();
        }
    }

    pub fn rebuild(&self) {
        self.rebuild_gamescope();
        self.rebuild_tweaks_layout();
    }

    fn rebuild_tweaks_layout(&self) {
        clear(&self.sections_box);
        self.section_handles.borrow_mut().clear();

        let ctx = self.ctx.borrow().clone();
        let filter = self.filter.get();
        let two_cols = self.two_columns.get();
        let saved_g = self.saved_global.borrow().clone();
        let saved_p = self.saved_game.borrow().clone();
        let draft = self.draft.borrow().clone();

        for &category in TweakCategory::ALL {
            let mut primary_specs: Vec<&'static TweakSpec> = Vec::new();
            let mut folded_specs: Vec<&'static TweakSpec> = Vec::new();

            for spec in tweak_catalog::specs_in_category(category) {
                let effective = self.compute_effective_with(
                    spec,
                    ctx.is_global_page,
                    &draft,
                    saved_g.as_ref(),
                    saved_p.as_ref(),
                );
                let is_active = !matches!(effective, EffectiveRowState::NotSet);
                let was_saved_active = self.was_saved_active_with(
                    spec,
                    ctx.is_global_page,
                    saved_g.as_ref(),
                    saved_p.as_ref(),
                );
                let is_recommended = ctx
                    .advice_by_id
                    .get(spec.id)
                    .is_some_and(|a| a.state.actionable());
                let has_external = ctx.external_by_id.contains_key(spec.id);

                match filter {
                    CatalogFilter::RecommendedAndActive => {
                        if !is_active && !was_saved_active && !is_recommended && !has_external {
                            continue;
                        }
                        primary_specs.push(spec);
                    }
                    CatalogFilter::Compatible => {
                        if is_active
                            || was_saved_active
                            || is_recommended
                            || has_external
                            || ctx.relevance.is_primary_visible(spec)
                        {
                            primary_specs.push(spec);
                        } else {
                            folded_specs.push(spec);
                        }
                    }
                    CatalogFilter::All => {
                        primary_specs.push(spec);
                    }
                }
            }

            if primary_specs.is_empty() && folded_specs.is_empty() {
                continue;
            }

            let section = gtk::Box::new(gtk::Orientation::Vertical, 6);
            section.add_css_class("gsa-tweak-section");
            section.set_widget_name(&format!("gsa-category-{}", category_slug(category)));

            let head_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            head_row.add_css_class("gsa-tweak-section-head");
            let cat_title = super::heading(category.title(), "heading", 2);
            cat_title.set_wrap(false);
            cat_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
            cat_title.set_width_chars(0);
            head_row.append(&cat_title);

            let cat_help = gtk::Image::from_icon_name("dialog-question-symbolic");
            cat_help.set_pixel_size(15);
            cat_help.set_opacity(0.62);
            cat_help.set_valign(gtk::Align::Center);
            cat_help.set_tooltip_text(Some(category.description()));
            head_row.append(&cat_help);

            let head_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            head_spacer.set_hexpand(true);
            head_row.append(&head_spacer);

            let rec_pill = label("", "gsa-tweak-micro-chip");
            rec_pill.add_css_class("gsa-accent");
            rec_pill.set_valign(gtk::Align::Center);
            rec_pill.set_wrap(false);
            rec_pill.set_visible(false);
            head_row.append(&rec_pill);

            let act_pill = label("", "gsa-active-pill");
            act_pill.set_valign(gtk::Align::Center);
            act_pill.set_wrap(false);
            act_pill.set_visible(false);
            head_row.append(&act_pill);

            section.append(&head_row);

            let primary_rows: Vec<TweakRowHandle> = primary_specs
                .iter()
                .map(|&spec| self.build_tweak_row(spec))
                .collect();
            if !primary_rows.is_empty() {
                section.append(&layout_tweak_rows(&primary_rows, two_cols));
            }

            let folded_rows: Vec<TweakRowHandle> = folded_specs
                .iter()
                .map(|&spec| self.build_tweak_row(spec))
                .collect();
            let user_fold_expanded = Rc::new(Cell::new(false));
            let (fold_exp, fold_inner) = if !folded_rows.is_empty() {
                let exp = expander(&format!("More options ({})", folded_rows.len()));
                exp.set_widget_name(&format!("gsa-fold-{}", category_slug(category)));
                let inner = layout_tweak_rows(&folded_rows, two_cols);
                inner.set_margin_top(4);
                exp.set_child(Some(&inner));
                let flag = user_fold_expanded.clone();
                let search_w = self.search_entry.downgrade();
                exp.connect_expanded_notify(move |e| {
                    let searching = search_w
                        .upgrade()
                        .is_some_and(|s| !s.text().trim().is_empty());
                    if !searching {
                        flag.set(e.is_expanded());
                    }
                });
                section.append(&exp);
                (Some(exp), Some(inner.upcast::<gtk::Widget>()))
            } else {
                (None, None)
            };

            self.sections_box.append(&section);
            self.section_handles
                .borrow_mut()
                .push(CategorySectionHandle {
                    section,
                    rec_pill,
                    act_pill,
                    primary_rows,
                    folded_rows,
                    fold_exp,
                    fold_inner,
                    user_fold_expanded,
                });
        }

        self.sync_tweaks_in_place();
        self.refresh_chrome();
    }

    /// Update all existing tweak rows, section counters, Chrome, and Gamescope **in place**
    /// without destroying or recreating widgets.
    pub fn sync_in_place(&self) {
        self.refresh_chrome();
        self.sync_tweaks_in_place();
        self.sync_gamescope_in_place();
    }

    fn sync_tweaks_in_place(&self) {
        let ctx = self.ctx.borrow().clone();
        let query = self.search_entry.text().trim().to_ascii_lowercase();
        let filter = self.filter.get();
        let saved_g = self.saved_global.borrow().clone();
        let saved_p = self.saved_game.borrow().clone();
        let draft = self.draft.borrow().clone();

        let mut total_shown = 0usize;
        let handles = self.section_handles.borrow();

        for cat_handle in handles.iter() {
            let mut active_count = 0usize;
            let mut recommended_count = 0usize;
            let mut primary_visible = 0usize;
            let mut folded_visible = 0usize;

            for row_h in &cat_handle.primary_rows {
                let effective = self.compute_effective_with(
                    row_h.spec,
                    ctx.is_global_page,
                    &draft,
                    saved_g.as_ref(),
                    saved_p.as_ref(),
                );
                if !matches!(effective, EffectiveRowState::NotSet) {
                    active_count += 1;
                }
                if ctx
                    .advice_by_id
                    .get(row_h.spec.id)
                    .is_some_and(|a| a.state.actionable())
                {
                    recommended_count += 1;
                }
                self.sync_row_handle(row_h, &ctx, &effective);
                let vis = query.is_empty()
                    || query
                        .split_whitespace()
                        .all(|t| row_h.search_text.contains(t));
                row_h.row.set_visible(vis);
                if vis {
                    primary_visible += 1;
                }
            }

            for row_h in &cat_handle.folded_rows {
                let effective = self.compute_effective_with(
                    row_h.spec,
                    ctx.is_global_page,
                    &draft,
                    saved_g.as_ref(),
                    saved_p.as_ref(),
                );
                if !matches!(effective, EffectiveRowState::NotSet) {
                    active_count += 1;
                }
                if ctx
                    .advice_by_id
                    .get(row_h.spec.id)
                    .is_some_and(|a| a.state.actionable())
                {
                    recommended_count += 1;
                }
                self.sync_row_handle(row_h, &ctx, &effective);
                let vis = query.is_empty()
                    || query
                        .split_whitespace()
                        .all(|t| row_h.search_text.contains(t));
                row_h.row.set_visible(vis);
                if vis {
                    folded_visible += 1;
                }
            }

            if recommended_count > 0 {
                cat_handle
                    .rec_pill
                    .set_label(&format!("{recommended_count} recommended"));
                cat_handle.rec_pill.set_visible(true);
            } else {
                cat_handle.rec_pill.set_visible(false);
            }
            if active_count > 0 {
                cat_handle
                    .act_pill
                    .set_label(&format!("{active_count} active"));
                cat_handle.act_pill.set_visible(true);
            } else {
                cat_handle.act_pill.set_visible(false);
            }

            if let (Some(exp), Some(inner)) = (&cat_handle.fold_exp, &cat_handle.fold_inner) {
                if !query.is_empty() {
                    if exp.parent().is_some() {
                        exp.set_child(gtk::Widget::NONE);
                        cat_handle.section.remove(exp);
                        cat_handle.section.append(inner);
                    }
                    inner.set_visible(folded_visible > 0);
                } else {
                    if exp.parent().is_none() {
                        cat_handle.section.remove(inner);
                        exp.set_child(Some(inner));
                        cat_handle.section.append(exp);
                    }
                    exp.set_visible(folded_visible > 0);
                    exp.set_label(Some(&format!("More options ({folded_visible})")));
                    exp.set_expanded(cat_handle.user_fold_expanded.get());
                }
            }

            let section_vis = primary_visible + folded_visible > 0;
            cat_handle.section.set_visible(section_vis);
            total_shown += primary_visible + folded_visible;
        }

        if total_shown == 0 {
            self.empty_label.set_label(if !query.is_empty() {
                "No allowlisted tweaks match your search."
            } else {
                "No active or recommended tweaks for this game yet."
            });
            self.browse_compat_btn
                .set_visible(query.is_empty() && filter == CatalogFilter::RecommendedAndActive);
            self.empty_box.set_visible(true);
        } else {
            self.empty_box.set_visible(false);
        }
    }

    fn compute_effective_with(
        &self,
        spec: &'static TweakSpec,
        is_global_page: bool,
        draft: &StagedProfileDraft,
        saved_g: Option<&GsaLaunchProfile>,
        saved_p: Option<&GsaLaunchProfile>,
    ) -> EffectiveRowState {
        if is_global_page {
            let g = draft.preview_global(saved_g);
            match spec.target {
                TweakTarget::Env(k) => g.env.get(k).map_or(EffectiveRowState::NotSet, |v| {
                    EffectiveRowState::GlobalOnly(v.clone())
                }),
                TweakTarget::Wrapper(w) => {
                    if g.wrappers.contains(&w) {
                        EffectiveRowState::GlobalOnly("on".into())
                    } else {
                        EffectiveRowState::NotSet
                    }
                }
            }
        } else {
            draft.effective_row_state(saved_g, saved_p, spec.target)
        }
    }

    fn was_saved_active_with(
        &self,
        spec: &'static TweakSpec,
        is_global_page: bool,
        saved_g: Option<&GsaLaunchProfile>,
        saved_p: Option<&GsaLaunchProfile>,
    ) -> bool {
        if is_global_page {
            saved_g.is_some_and(|g| match spec.target {
                TweakTarget::Env(k) => g.env.contains_key(k),
                TweakTarget::Wrapper(w) => g.wrappers.contains(&w),
            })
        } else {
            saved_p.is_some_and(|p| match spec.target {
                TweakTarget::Env(k) => p.env.contains_key(k) || p.unset.iter().any(|u| u == k),
                TweakTarget::Wrapper(w) => {
                    p.wrappers.contains(&w) || p.disable_wrappers.contains(&w)
                }
            }) || saved_g.is_some_and(|g| match spec.target {
                TweakTarget::Env(k) => g.env.contains_key(k),
                TweakTarget::Wrapper(w) => g.wrappers.contains(&w),
            })
        }
    }

    fn global_has_spec(&self, spec: &'static TweakSpec) -> bool {
        let g = self
            .draft
            .borrow()
            .preview_global(self.saved_global.borrow().as_ref());
        match spec.target {
            TweakTarget::Env(k) => g.env.contains_key(k),
            TweakTarget::Wrapper(w) => g.wrappers.contains(&w),
        }
    }

    fn current_effective_for(&self, spec: &'static TweakSpec) -> EffectiveRowState {
        let is_global = self.ctx.borrow().is_global_page;
        let saved_g = self.saved_global.borrow();
        let saved_p = self.saved_game.borrow();
        let draft = self.draft.borrow();
        self.compute_effective_with(spec, is_global, &draft, saved_g.as_ref(), saved_p.as_ref())
    }

    fn sync_row_handle(
        &self,
        handle: &TweakRowHandle,
        ctx: &TweaksContext,
        effective: &EffectiveRowState,
    ) {
        let spec = handle.spec;
        let advice = ctx.advice_by_id.get(spec.id);
        let external = ctx.external_by_id.get(spec.id);

        if advice.is_some_and(|a| a.state.actionable()) {
            handle.row.add_css_class("gsa-tweak-recommended");
        } else {
            handle.row.remove_css_class("gsa-tweak-recommended");
        }
        match effective {
            EffectiveRowState::GlobalOnly(_) | EffectiveRowState::PerGameOverride(_) => {
                handle.row.add_css_class("gsa-tweak-active");
                handle.row.remove_css_class("gsa-tweak-unset");
            }
            EffectiveRowState::PerGameUnset => {
                handle.row.remove_css_class("gsa-tweak-active");
                handle.row.add_css_class("gsa-tweak-unset");
            }
            EffectiveRowState::NotSet => {
                handle.row.remove_css_class("gsa-tweak-active");
                handle.row.remove_css_class("gsa-tweak-unset");
            }
        }

        let (state_text, state_cls) = match effective {
            EffectiveRowState::NotSet => (
                if let Some(ext) = external {
                    format!("In {}: {ext}", ctx.launcher)
                } else {
                    "Not set".into()
                },
                "gsa-neutral",
            ),
            EffectiveRowState::GlobalOnly(v) => (
                if ctx.is_global_page {
                    format!("Global: {v}")
                } else {
                    format!("Inherited · Global: {v}")
                },
                "gsa-accent",
            ),
            EffectiveRowState::PerGameOverride(v) => (format!("This game: {v}"), "gsa-good"),
            EffectiveRowState::PerGameUnset => (
                match spec.target {
                    TweakTarget::Env(_) => "Unset for this game".into(),
                    TweakTarget::Wrapper(_) => "Disabled from Global".into(),
                },
                "gsa-medium",
            ),
        };

        if !matches!(effective, EffectiveRowState::NotSet) || external.is_some() {
            handle.state_pill.set_label(&state_text);
            set_tweak_tone_class(&handle.state_pill, state_cls);
            handle.state_pill.set_visible(true);
            handle.rec_chip.set_visible(false);
        } else if let Some(adv) = advice
            && let Some(rec) = &adv.recommended_value
        {
            handle.state_pill.set_visible(false);
            handle.rec_chip.set_label(&format!("→ {rec}"));
            handle.rec_chip.set_visible(true);
        } else {
            handle.state_pill.set_visible(false);
            handle.rec_chip.set_visible(false);
        }

        let host_binary_missing = ctx
            .host_wrappers
            .as_ref()
            .is_some_and(|hw| match spec.target {
                TweakTarget::Wrapper(GsaWrapper::Gamemode) => !hw.gamemoderun,
                TweakTarget::Wrapper(GsaWrapper::GamePerformance) => !hw.game_performance,
                TweakTarget::Env(_) => false,
            });
        let mut tip_lines = vec![
            format!("{} ({})", spec.title, spec.id),
            spec.description.to_owned(),
            format!("Current: {state_text}"),
        ];
        if let Some(ext) = external {
            tip_lines.push(format!("Detected in {}: {ext}", ctx.launcher));
        }
        if let Some(rec) = advice.and_then(|a| a.recommended_value.as_ref()) {
            tip_lines.push(format!("GSA recommends: {rec}"));
        }
        if spec.anti_cheat_caution {
            tip_lines.push("Caution: anti-cheat games may reject this flag.".into());
        }
        if host_binary_missing {
            tip_lines.push(format!(
                "Warning: `{}` was not found on this system's PATH; gsa-run will skip it unless installed.",
                spec.id
            ));
        }
        tip_lines.push(format!("Allowed: {}", grammar_description(spec.control)));
        tip_lines.push("Click ? for full details & inheritance rules.".into());
        let tooltip = tip_lines.join("\n");
        handle.info.set_tooltip_text(Some(&tooltip));
        handle.detail_btn.set_tooltip_text(Some(&tooltip));
        *handle.detail_eff_text.borrow_mut() = state_text;

        self.suppress_control_signal.set(true);
        (handle.sync_control)(effective);
        self.suppress_control_signal.set(false);

        if let Some(cascade) = &handle.cascade {
            cascade.revert_btn.set_visible(matches!(
                effective,
                EffectiveRowState::PerGameOverride(_) | EffectiveRowState::PerGameUnset
            ));
            cascade.unset_btn.set_visible(
                matches!(effective, EffectiveRowState::GlobalOnly(_))
                    || external.is_some()
                    || matches!(effective, EffectiveRowState::PerGameOverride(_)),
            );
            let promote_val = match effective {
                EffectiveRowState::PerGameOverride(v) | EffectiveRowState::GlobalOnly(v) => {
                    Some(v.clone())
                }
                EffectiveRowState::NotSet | EffectiveRowState::PerGameUnset => {
                    has_safe_default_on(spec).then(|| spec.default_on.to_owned())
                }
            };
            if let Some(promote_val) = promote_val {
                let global_lbl = match spec.target {
                    TweakTarget::Env(_) => format!("Set globally ({}={})", spec.id, promote_val),
                    TweakTarget::Wrapper(_) => format!("Set globally ({})", spec.id),
                };
                cascade.global_btn.set_label(&global_lbl);
                cascade.global_btn.set_visible(true);
                *cascade.global_val.borrow_mut() = promote_val;
            } else {
                cascade.global_btn.set_visible(false);
                cascade.global_val.borrow_mut().clear();
            }
        }
    }

    fn build_tweak_row(&self, spec: &'static TweakSpec) -> TweakRowHandle {
        let ctx = self.ctx.borrow();
        let advice = ctx.advice_by_id.get(spec.id).cloned();
        let external = ctx.external_by_id.get(spec.id).cloned();
        let is_global_page = ctx.is_global_page;
        let read_only = ctx.read_only_mode;
        let launcher_name = ctx.launcher.clone();
        let has_ac = ctx.relevance.has_anti_cheat;
        let host_binary_missing = ctx
            .host_wrappers
            .as_ref()
            .is_some_and(|hw| match spec.target {
                TweakTarget::Wrapper(GsaWrapper::Gamemode) => !hw.gamemoderun,
                TweakTarget::Wrapper(GsaWrapper::GamePerformance) => !hw.game_performance,
                TweakTarget::Env(_) => false,
            });
        drop(ctx);

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_valign(gtk::Align::Center);
        row.add_css_class("gsa-tweak-row");
        row.set_widget_name(&format!("gsa-tweak-{}", spec.id));

        let info = gtk::Box::new(gtk::Orientation::Vertical, 1);
        info.set_hexpand(true);
        info.set_valign(gtk::Align::Center);

        let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        title_row.set_valign(gtk::Align::Center);
        let title_lbl = gtk::Label::builder()
            .label(spec.title)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(0)
            .build();
        title_lbl.add_css_class("gsa-tweak-title");
        title_row.append(&title_lbl);

        if let Some(adv) = &advice {
            let (text, cls) = match adv.priority {
                FindingPriority::High => ("High", "gsa-high"),
                FindingPriority::Medium => ("Medium", "gsa-medium"),
                FindingPriority::Low => ("Low", "gsa-good"),
                FindingPriority::None => match adv.state {
                    FindingState::Keep => ("Keep", "gsa-good"),
                    FindingState::Conflict | FindingState::Overlap => ("Conflict", "gsa-medium"),
                    FindingState::Draft => ("Draft", "gsa-neutral"),
                    _ => (adv.state.label(), "gsa-neutral"),
                },
            };
            let pill = gtk::Label::new(Some(text));
            pill.add_css_class("gsa-tweak-micro-chip");
            pill.add_css_class(cls);
            title_row.append(&pill);
        } else if spec.anti_cheat_caution && has_ac {
            let ac = gtk::Label::new(Some("Anti-cheat"));
            ac.add_css_class("gsa-tweak-micro-chip");
            ac.add_css_class("gsa-high");
            title_row.append(&ac);
        } else if let Some((badge, cls)) = spec.badges.iter().find_map(|b| {
            let cls = match *b {
                "NVIDIA" => Some("gsa-good"),
                "Radeon" => Some("gsa-high"),
                "CachyOS" | "Mesa" | "Multi-GPU" => Some("gsa-accent"),
                "Anti-cheat" | "Caution" | "Debug" | "Legacy" | "Fork-only" => Some("gsa-medium"),
                _ => None,
            }?;
            Some((*b, cls))
        }) {
            let chip = gtk::Label::new(Some(badge));
            chip.add_css_class("gsa-tweak-micro-chip");
            chip.add_css_class(cls);
            title_row.append(&chip);
        }
        info.append(&title_row);

        let sub_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        sub_row.set_valign(gtk::Align::Center);
        let key_text = match (spec.target, spec.control) {
            (TweakTarget::Env(k), TweakControl::Bool01 | TweakControl::BoolTrueFalse) => {
                format!("{k}={}", spec.default_on)
            }
            _ => spec.id.to_owned(),
        };
        let key_lbl = gtk::Label::builder()
            .label(&key_text)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(0)
            .build();
        key_lbl.add_css_class("gsa-tweak-key");
        sub_row.append(&key_lbl);

        let state_pill = gtk::Label::builder()
            .label("")
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(0)
            .build();
        state_pill.add_css_class("gsa-tweak-micro-chip");
        state_pill.set_visible(false);
        sub_row.append(&state_pill);

        let rec_chip = gtk::Label::builder()
            .label("")
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(0)
            .build();
        rec_chip.add_css_class("gsa-tweak-micro-chip");
        rec_chip.add_css_class("gsa-accent");
        rec_chip.set_visible(false);
        sub_row.append(&rec_chip);

        if host_binary_missing {
            let warn_chip = gtk::Label::builder()
                .label("Not installed")
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .width_chars(0)
                .build();
            warn_chip.add_css_class("gsa-tweak-micro-chip");
            warn_chip.add_css_class("gsa-medium");
            warn_chip.set_widget_name(&format!("gsa-tweak-missing-{}", spec.id));
            warn_chip.set_tooltip_text(Some(&format!(
                "`{}` was not detected on this system's PATH.",
                spec.id
            )));
            sub_row.append(&warn_chip);
        }
        info.append(&sub_row);
        row.append(&info);

        let ctrl_box = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        ctrl_box.set_valign(gtk::Align::Center);
        let sync_control: Rc<dyn Fn(&EffectiveRowState)> = if !read_only {
            let (ctrl_w, sync_fn) = self.build_control_widget(spec, is_global_page);
            ctrl_box.append(&ctrl_w);
            sync_fn
        } else {
            Rc::new(|_| {})
        };

        let detail_eff_text = Rc::new(RefCell::new(String::new()));
        let detail_btn = gtk::Button::builder()
            .icon_name("dialog-question-symbolic")
            .valign(gtk::Align::Center)
            .build();
        detail_btn.add_css_class("flat");
        detail_btn.add_css_class("gsa-tweak-help-btn");
        detail_btn.set_widget_name(&format!("gsa-tweak-detail-{}", spec.id));
        detail_btn.update_property(&[Property::Label(&format!("Details for {}", spec.title))]);
        {
            let on_detail = self.on_detail.clone();
            let adv_opt = advice.clone();
            let eff_text_slot = detail_eff_text.clone();
            let ext_text = external
                .as_ref()
                .map(|e| format!("Detected in {launcher_name}: {e}"));
            let has_ac_c = has_ac;
            detail_btn.connect_clicked(move |_| {
                if let Some(setting) = adv_opt.as_ref().and_then(|a| a.setting.as_ref()) {
                    on_detail(DetailContent::Setting {
                        setting: setting.clone(),
                        preview: false,
                    });
                } else {
                    let mut badges: Vec<String> =
                        spec.badges.iter().map(|b| (*b).to_owned()).collect();
                    if spec.anti_cheat_caution && has_ac_c {
                        badges.push("Anti-cheat caution".into());
                    }
                    on_detail(DetailContent::CatalogTweak(CatalogTweakDetail {
                        id: spec.id.into(),
                        title: spec.title.into(),
                        category: spec.category.title().into(),
                        description: spec.description.into(),
                        effective_summary: eff_text_slot.borrow().clone(),
                        external_summary: ext_text.clone(),
                        grammar_hint: grammar_description(spec.control),
                        badges,
                        inheritance_note: match spec.target {
                            TweakTarget::Env(_) => {
                                "gsa-run loads your Global profile first, then merges this game's override or explicit unset (which also removes matching outer launcher variables)."
                                    .into()
                            }
                            TweakTarget::Wrapper(_) => {
                                "gsa-run merges wrappers from your Global profile and this game's profile. Disabling a wrapper per game suppresses the Global setting (outer launcher wrappers are managed in the launcher)."
                                    .into()
                            }
                        },
                    }));
                }
            });
        }
        ctrl_box.append(&detail_btn);

        let cascade = if !read_only && !is_global_page {
            let (menu_w, refs) = self.build_cascade_menu(spec);
            ctrl_box.append(&menu_w);
            Some(refs)
        } else {
            None
        };

        row.append(&ctrl_box);

        let search_text = format!(
            "{} {} {} {}",
            spec.id,
            spec.title,
            spec.description,
            spec.badges.join(" ")
        )
        .to_ascii_lowercase();

        TweakRowHandle {
            spec,
            row,
            info,
            state_pill,
            rec_chip,
            detail_btn,
            detail_eff_text,
            cascade,
            sync_control,
            search_text,
        }
    }

    fn build_control_widget(
        &self,
        spec: &'static TweakSpec,
        is_global_page: bool,
    ) -> RowControlPair {
        match spec.control {
            TweakControl::Bool01 | TweakControl::BoolTrueFalse => {
                let sw = gtk::Switch::new();
                sw.set_valign(gtk::Align::Center);
                sw.set_widget_name(&format!("gsa-ctrl-{}", spec.id));
                sw.update_property(&[
                    Property::Label(spec.title),
                    Property::Description(spec.description),
                ]);
                let v = self.clone();
                let sup = self.suppress_control_signal.clone();
                sw.connect_state_set(move |_, active| {
                    if sup.get() {
                        return glib::Propagation::Proceed;
                    }
                    let was_global = matches!(
                        v.current_effective_for(spec),
                        EffectiveRowState::GlobalOnly(_)
                    );
                    let res = v.apply_toggle(spec, active, is_global_page, was_global);
                    if let Err(err) = res {
                        v.error_label.set_label(&err);
                        v.error_label.set_visible(true);
                    } else {
                        v.error_label.set_visible(false);
                    }
                    v.sync_in_place();
                    glib::Propagation::Stop
                });
                let sw_c = sw.clone();
                let sync: Rc<dyn Fn(&EffectiveRowState)> = Rc::new(move |eff| {
                    let current_val = effective_value(eff);
                    let is_on = match spec.target {
                        TweakTarget::Wrapper(_) => current_val.is_some(),
                        TweakTarget::Env(_) => {
                            current_val.is_some_and(|val| matches!(val, "1" | "true"))
                        }
                    };
                    sw_c.set_active(is_on);
                });
                (sw.upcast(), sync)
            }
            TweakControl::Enum(options) => {
                let mut labels: Vec<&str> = vec!["Not set"];
                labels.extend(options.iter().map(|(_, label)| *label));
                let model = gtk::StringList::new(&labels);
                let dropdown = gtk::DropDown::new(Some(model), gtk::Expression::NONE);
                dropdown.add_css_class("gsa-tweak-ctrl");
                dropdown.set_valign(gtk::Align::Center);
                dropdown.set_widget_name(&format!("gsa-ctrl-{}", spec.id));
                dropdown.update_property(&[
                    Property::Label(spec.title),
                    Property::Description(spec.description),
                ]);
                let v = self.clone();
                let sup = self.suppress_control_signal.clone();
                dropdown.connect_selected_notify(move |dd| {
                    if sup.get() {
                        return;
                    }
                    let idx = dd.selected();
                    let was_global = matches!(
                        v.current_effective_for(spec),
                        EffectiveRowState::GlobalOnly(_)
                    );
                    let res = if idx == 0 {
                        v.apply_clear_or_unset(spec, is_global_page, was_global)
                    } else if let Some((val, _)) = options.get((idx - 1) as usize) {
                        v.apply_set_value(spec, val, is_global_page)
                    } else {
                        Ok(())
                    };
                    if let Err(err) = res {
                        v.error_label.set_label(&err);
                        v.error_label.set_visible(true);
                    } else {
                        v.error_label.set_visible(false);
                    }
                    v.sync_in_place();
                });
                let dd_c = dropdown.clone();
                let sync: Rc<dyn Fn(&EffectiveRowState)> = Rc::new(move |eff| {
                    let current_val = effective_value(eff);
                    let selected_idx = current_val
                        .and_then(|cv| options.iter().position(|(val, _)| *val == cv))
                        .map_or(0, |idx| (idx + 1) as u32);
                    dd_c.set_selected(selected_idx);
                });
                (dropdown.upcast(), sync)
            }
            TweakControl::MultiToken(tokens) => {
                self.build_multi_token_button(spec, tokens, is_global_page)
            }
            TweakControl::DxvkHud => self.build_dxvk_hud_button(spec, is_global_page),
            TweakControl::SizeWithUnit
            | TweakControl::IntRange { .. }
            | TweakControl::GpuSelector { .. } => {
                self.build_validated_value_button(spec, is_global_page)
            }
        }
    }

    fn build_multi_token_button(
        &self,
        spec: &'static TweakSpec,
        tokens: &'static [&'static str],
        is_global_page: bool,
    ) -> RowControlPair {
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(&format!("Allowed {} flags", spec.id), "heading"));

        let mut checks: Vec<(&'static str, gtk::CheckButton)> = Vec::new();
        for &tok in tokens {
            let chk = gtk::CheckButton::with_label(tok);
            pop_box.append(&chk);
            checks.push((tok, chk));
        }

        let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let clear_btn = gtk::Button::with_label("Clear");
        let apply_btn = gtk::Button::with_label("Stage");
        apply_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        btn_row.append(&apply_btn);
        pop_box.append(&btn_row);

        let popover = gtk::Popover::builder().child(&pop_box).build();
        let menu_btn = gtk::MenuButton::builder()
            .label("Flags…")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.set_widget_name(&format!("gsa-ctrl-{}", spec.id));
        menu_btn.update_property(&[Property::Description(&format!(
            "{}: {}",
            spec.title, spec.description
        ))]);

        let checks_rc = Rc::new(checks);
        {
            let v = self.clone();
            let pop_w = popover.downgrade();
            let chks = checks_rc.clone();
            apply_btn.connect_clicked(move |_| {
                let picked: Vec<&str> = chks
                    .iter()
                    .filter(|(_, c)| c.is_active())
                    .map(|(t, _)| *t)
                    .collect();
                let res = if picked.is_empty() {
                    let explicit_unset = !is_global_page && v.global_has_spec(spec);
                    v.apply_clear_or_unset(spec, is_global_page, explicit_unset)
                } else {
                    v.apply_set_value(spec, &picked.join(","), is_global_page)
                };
                if let Err(err) = res {
                    v.error_label.set_label(&err);
                    v.error_label.set_visible(true);
                } else {
                    v.error_label.set_visible(false);
                }
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
        }
        {
            let v = self.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let explicit_unset = !is_global_page && v.global_has_spec(spec);
                let _ = v.apply_clear_or_unset(spec, is_global_page, explicit_unset);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
        }

        let mb_c = menu_btn.clone();
        let sync: Rc<dyn Fn(&EffectiveRowState)> = Rc::new(move |eff| {
            let current_val = effective_value(eff);
            let active_tokens: Vec<&str> = current_val
                .map(|val| {
                    val.split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let caption = if active_tokens.is_empty() {
                "Flags…".to_owned()
            } else {
                let joined = active_tokens.join(",");
                if joined.len() <= 14 {
                    joined
                } else {
                    format!("{} flags", active_tokens.len())
                }
            };
            mb_c.set_label(&caption);
            for (tok, chk) in checks_rc.iter() {
                chk.set_active(active_tokens.contains(tok));
            }
        });
        (menu_btn.upcast(), sync)
    }

    fn build_dxvk_hud_button(
        &self,
        spec: &'static TweakSpec,
        is_global_page: bool,
    ) -> RowControlPair {
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label("DXVK_HUD mode", "heading"));

        let preset_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let popover = gtk::Popover::builder().child(&pop_box).build();
        for (val, lbl) in [("0", "Off (0)"), ("1", "Default (1)"), ("full", "Full")] {
            let b = gtk::Button::with_label(lbl);
            let v = self.clone();
            let pop_w = popover.downgrade();
            b.connect_clicked(move |_| {
                let _ = v.apply_set_value(spec, val, is_global_page);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
            preset_row.append(&b);
        }
        pop_box.append(&preset_row);
        pop_box.append(&label("Or combine specific flags:", "caption"));

        let mut checks: Vec<(&'static str, gtk::CheckButton)> = Vec::new();
        for &flag in DXVK_HUD_FLAGS {
            let chk = gtk::CheckButton::with_label(flag);
            pop_box.append(&chk);
            checks.push((flag, chk));
        }
        let action_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let clear_btn = gtk::Button::with_label("Clear");
        let stage_btn = gtk::Button::with_label("Stage flags");
        stage_btn.add_css_class("suggested-action");
        action_row.append(&clear_btn);
        action_row.append(&stage_btn);
        pop_box.append(&action_row);

        let checks_rc = Rc::new(checks);
        {
            let v = self.clone();
            let pop_w = popover.downgrade();
            let chks = checks_rc.clone();
            stage_btn.connect_clicked(move |_| {
                let picked: Vec<&str> = chks
                    .iter()
                    .filter(|(_, c)| c.is_active())
                    .map(|(t, _)| *t)
                    .collect();
                let res = if picked.is_empty() {
                    let explicit_unset = !is_global_page && v.global_has_spec(spec);
                    v.apply_clear_or_unset(spec, is_global_page, explicit_unset)
                } else {
                    v.apply_set_value(spec, &picked.join(","), is_global_page)
                };
                if let Err(err) = res {
                    v.error_label.set_label(&err);
                    v.error_label.set_visible(true);
                } else {
                    v.error_label.set_visible(false);
                }
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
        }
        {
            let v = self.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let explicit_unset = !is_global_page && v.global_has_spec(spec);
                let _ = v.apply_clear_or_unset(spec, is_global_page, explicit_unset);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
        }

        let menu_btn = gtk::MenuButton::builder()
            .label("HUD…")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.set_widget_name(&format!("gsa-ctrl-{}", spec.id));
        menu_btn.update_property(&[Property::Description(&format!(
            "{}: {}",
            spec.title, spec.description
        ))]);

        let mb_c = menu_btn.clone();
        let sync: Rc<dyn Fn(&EffectiveRowState)> = Rc::new(move |eff| {
            let current_val = effective_value(eff);
            let caption = match current_val {
                None => "HUD…",
                Some(val) if val.len() <= 14 => val,
                Some(_) => "Custom HUD",
            };
            mb_c.set_label(caption);
            let cur_tokens: Vec<&str> = current_val
                .filter(|val| !matches!(*val, "0" | "1" | "full"))
                .map(|val| val.split(',').map(str::trim).collect())
                .unwrap_or_default();
            for (flag, chk) in checks_rc.iter() {
                chk.set_active(cur_tokens.contains(flag));
            }
        });
        (menu_btn.upcast(), sync)
    }

    fn build_validated_value_button(
        &self,
        spec: &'static TweakSpec,
        is_global_page: bool,
    ) -> RowControlPair {
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(spec.id, "heading"));
        pop_box.append(&label(&grammar_description(spec.control), "caption"));

        let gpus = self.ctx.borrow().gpus.clone();
        let placeholder = if !has_safe_default_on(spec) {
            gpus.first()
                .map(|g| g.pci_id.as_str())
                .unwrap_or("e.g. 1002:744c or 10de:2684")
        } else {
            spec.default_on
        };
        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some(placeholder));
        entry.update_property(&[Property::Label(spec.title)]);
        pop_box.append(&entry);

        let presets: &[&str] = match spec.control {
            TweakControl::SizeWithUnit => &["4G", "8G", "12G", "20G"],
            TweakControl::IntRange { presets, .. } => presets,
            TweakControl::GpuSelector {
                allow_list: true, ..
            } => &["list"],
            TweakControl::GpuSelector {
                allow_index: true, ..
            } => &["0", "1", "1!"],
            _ => &[],
        };
        if !presets.is_empty() {
            let p_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            for &p in presets {
                let pb = gtk::Button::with_label(p);
                let e_w = entry.downgrade();
                pb.connect_clicked(move |_| {
                    if let Some(e) = e_w.upgrade() {
                        e.set_text(p);
                    }
                });
                p_row.append(&pb);
            }
            pop_box.append(&p_row);
        }
        if matches!(
            spec.control,
            TweakControl::GpuSelector {
                allow_pci: true,
                ..
            }
        ) && !gpus.is_empty()
        {
            pop_box.append(&label("Detected PCI GPUs:", "caption"));
            for gpu in &gpus {
                let gpu_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                let pick_btn = gtk::Button::with_label(&gpu.label);
                pick_btn.set_hexpand(true);
                pick_btn.set_widget_name(&format!("gsa-gpu-pick-{}-{}", spec.id, gpu.pci_id));
                let e_w = entry.downgrade();
                let pci = gpu.pci_id.clone();
                pick_btn.connect_clicked(move |_| {
                    if let Some(e) = e_w.upgrade() {
                        e.set_text(&pci);
                    }
                });
                gpu_row.append(&pick_btn);

                let strict_val = format!("{}!", gpu.pci_id);
                let strict_btn = gtk::Button::with_label("Only (!)");
                strict_btn.set_tooltip_text(Some(&format!("Set {strict_val} to hide other GPUs")));
                strict_btn.set_widget_name(&format!("gsa-gpu-only-{}-{}", spec.id, gpu.pci_id));
                let e_w2 = entry.downgrade();
                strict_btn.connect_clicked(move |_| {
                    if let Some(e) = e_w2.upgrade() {
                        e.set_text(&strict_val);
                    }
                });
                gpu_row.append(&strict_btn);
                pop_box.append(&gpu_row);
            }
        }

        let pop_err = label("", "error");
        pop_err.set_visible(false);
        pop_box.append(&pop_err);

        let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let clear_btn = gtk::Button::with_label("Clear");
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        btn_row.append(&stage_btn);
        pop_box.append(&btn_row);

        let popover = gtk::Popover::builder().child(&pop_box).build();
        let menu_btn = gtk::MenuButton::builder()
            .label("Set…")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.set_widget_name(&format!("gsa-ctrl-{}", spec.id));
        menu_btn.update_property(&[Property::Description(&format!(
            "{}: {}",
            spec.title, spec.description
        ))]);

        {
            let v = self.clone();
            let e_w = entry.downgrade();
            let err_w = pop_err.downgrade();
            let pop_w = popover.downgrade();
            stage_btn.connect_clicked(move |_| {
                let raw = e_w
                    .upgrade()
                    .map(|e| e.text().to_string())
                    .unwrap_or_default();
                match validate_control_value(spec, &raw) {
                    Ok(normalized) => {
                        if let Err(err) = v.apply_set_value(spec, &normalized, is_global_page) {
                            if let Some(l) = err_w.upgrade() {
                                l.set_label(&err);
                                l.set_visible(true);
                            }
                            return;
                        }
                        if let Some(p) = pop_w.upgrade() {
                            p.popdown();
                        }
                        v.sync_in_place();
                    }
                    Err(err) => {
                        if let Some(l) = err_w.upgrade() {
                            l.set_label(&err);
                            l.set_visible(true);
                        }
                    }
                }
            });
        }
        {
            let stage_w = stage_btn.downgrade();
            entry.connect_activate(move |_| {
                if let Some(b) = stage_w.upgrade() {
                    b.emit_clicked();
                }
            });
        }
        {
            let v = self.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let explicit_unset = !is_global_page && v.global_has_spec(spec);
                let _ = v.apply_clear_or_unset(spec, is_global_page, explicit_unset);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
        }

        let mb_c = menu_btn.clone();
        let entry_c = entry;
        let err_c = pop_err;
        let unset_prefill = if has_safe_default_on(spec) {
            spec.default_on
        } else {
            ""
        };
        let sync: Rc<dyn Fn(&EffectiveRowState)> = Rc::new(move |eff| {
            let current_val = effective_value(eff);
            let caption: String = match current_val {
                None => "Set…".to_owned(),
                Some(val) if val.chars().count() <= 14 => val.to_owned(),
                Some(val) => format!("{}…", val.chars().take(12).collect::<String>()),
            };
            mb_c.set_label(&caption);
            let next_text = current_val.unwrap_or(unset_prefill);
            if entry_c.text().as_str() != next_text {
                entry_c.set_text(next_text);
            }
            err_c.set_visible(false);
        });
        (menu_btn.upcast(), sync)
    }

    fn build_cascade_menu(&self, spec: &'static TweakSpec) -> (gtk::Widget, CascadeMenuRefs) {
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        pop_box.set_margin_top(6);
        pop_box.set_margin_bottom(6);
        pop_box.set_margin_start(8);
        pop_box.set_margin_end(8);
        let popover = gtk::Popover::builder().child(&pop_box).build();

        let make_item = |caption: &str| {
            let btn = gtk::Button::with_label(caption);
            btn.add_css_class("flat");
            pop_box.append(&btn);
            btn
        };

        let revert_btn = make_item("Revert to Global / Default");
        {
            let v = self.clone();
            let pop_w = popover.downgrade();
            revert_btn.connect_clicked(move |_| {
                let _ = v.apply_clear_or_unset(spec, false, false);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
        }

        let unset_lbl = match spec.target {
            TweakTarget::Env(_) => "Unset for this game",
            TweakTarget::Wrapper(_) => "Disable from Global",
        };
        let unset_btn = make_item(unset_lbl);
        {
            let v = self.clone();
            let pop_w = popover.downgrade();
            unset_btn.connect_clicked(move |_| {
                let _ = v.apply_clear_or_unset(spec, false, true);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
        }

        let has_safe_default = has_safe_default_on(spec);
        let initial_global_val = if has_safe_default {
            spec.default_on.to_owned()
        } else {
            String::new()
        };
        let global_val = Rc::new(RefCell::new(initial_global_val));
        let global_lbl = match spec.target {
            TweakTarget::Env(_) if has_safe_default => {
                format!("Set globally ({}={})", spec.id, spec.default_on)
            }
            TweakTarget::Env(_) => format!("Set globally ({})", spec.id),
            TweakTarget::Wrapper(_) => format!("Set globally ({})", spec.id),
        };
        let global_btn = make_item(&global_lbl);
        if !has_safe_default {
            global_btn.set_visible(false);
        }
        {
            let v = self.clone();
            let pop_w = popover.downgrade();
            let val_slot = global_val.clone();
            global_btn.connect_clicked(move |_| {
                let val = val_slot.borrow().clone();
                if !val.is_empty() && val != "0000:0000" {
                    let _ = v.apply_set_value(spec, &val, true);
                }
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
        }

        let menu = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .tooltip_text("Per-game inheritance & override options")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu.add_css_class("flat");
        menu.add_css_class("gsa-tweak-help-btn");
        menu.set_widget_name(&format!("gsa-cascade-{}", spec.id));
        menu.update_property(&[Property::Label(&format!(
            "Inheritance options for {}",
            spec.title
        ))]);
        (
            menu.upcast(),
            CascadeMenuRefs {
                revert_btn,
                unset_btn,
                global_btn,
                global_val,
            },
        )
    }

    fn apply_toggle(
        &self,
        spec: &'static TweakSpec,
        active: bool,
        is_global_page: bool,
        was_global: bool,
    ) -> Result<(), String> {
        if active {
            self.apply_set_value(spec, spec.default_on, is_global_page)
        } else {
            self.apply_clear_or_unset(spec, is_global_page, was_global)
        }
    }

    fn apply_set_value(
        &self,
        spec: &'static TweakSpec,
        value: &str,
        to_global: bool,
    ) -> Result<(), String> {
        let saved_g = self.saved_global.borrow();
        let saved_p = self.saved_game.borrow();
        let mut draft = self.draft.borrow_mut();
        match spec.target {
            TweakTarget::Env(key) => {
                let normalized = validate_control_value(spec, value)?;
                if to_global {
                    draft.stage_global_env(saved_g.as_ref(), key, StagedEnvAction::Set(normalized))
                } else {
                    draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Set(normalized))
                }
            }
            TweakTarget::Wrapper(w) => {
                if to_global {
                    draft.stage_global_wrapper(saved_g.as_ref(), w, StagedWrapperAction::Enable);
                } else {
                    draft.stage_game_wrapper(saved_p.as_ref(), w, StagedWrapperAction::Enable);
                }
                Ok(())
            }
        }
    }

    fn apply_clear_or_unset(
        &self,
        spec: &'static TweakSpec,
        is_global_page: bool,
        explicit_unset: bool,
    ) -> Result<(), String> {
        let saved_g = self.saved_global.borrow();
        let saved_p = self.saved_game.borrow();
        let mut draft = self.draft.borrow_mut();
        match spec.target {
            TweakTarget::Env(key) => {
                if is_global_page {
                    draft.stage_global_env(saved_g.as_ref(), key, StagedEnvAction::Clear)
                } else if explicit_unset {
                    draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Unset)
                } else {
                    draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Clear)
                }
            }
            TweakTarget::Wrapper(w) => {
                if is_global_page {
                    draft.stage_global_wrapper(saved_g.as_ref(), w, StagedWrapperAction::Clear);
                } else if explicit_unset {
                    draft.stage_game_wrapper(saved_p.as_ref(), w, StagedWrapperAction::Disable);
                } else {
                    draft.stage_game_wrapper(saved_p.as_ref(), w, StagedWrapperAction::Clear);
                }
                Ok(())
            }
        }
    }
}

fn has_safe_default_on(spec: &TweakSpec) -> bool {
    !spec.default_on.is_empty() && spec.default_on != "0000:0000"
}

fn effective_value(effective: &EffectiveRowState) -> Option<&str> {
    match effective {
        EffectiveRowState::GlobalOnly(v) | EffectiveRowState::PerGameOverride(v) => {
            Some(v.as_str())
        }
        EffectiveRowState::NotSet | EffectiveRowState::PerGameUnset => None,
    }
}

fn set_tweak_tone_class(widget: &impl IsA<gtk::Widget>, cls: &str) {
    for old in [
        "gsa-neutral",
        "gsa-accent",
        "gsa-good",
        "gsa-medium",
        "gsa-high",
    ] {
        if old != cls {
            widget.remove_css_class(old);
        }
    }
    widget.add_css_class(cls);
}

fn layout_tweak_rows(rows: &[TweakRowHandle], two_cols: bool) -> gtk::Widget {
    if two_cols {
        let grid = gtk::Grid::builder()
            .column_spacing(14)
            .row_spacing(2)
            .column_homogeneous(true)
            .hexpand(true)
            .build();
        for (idx, handle) in rows.iter().enumerate() {
            let col = (idx % 2) as i32;
            let r = (idx / 2) as i32;
            grid.attach(&handle.row, col, r, 1, 1);
        }
        if rows.len() == 1 {
            let placeholder = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            placeholder.set_hexpand(true);
            grid.attach(&placeholder, 1, 0, 1, 1);
        }
        grid.upcast()
    } else {
        let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
        col.set_hexpand(true);
        for handle in rows {
            col.append(&handle.row);
        }
        col.upcast()
    }
}

fn category_slug(cat: TweakCategory) -> &'static str {
    match cat {
        TweakCategory::WrappersOverlaysSystem => "wrappers",
        TweakCategory::ProtonRuntimeSync => "proton",
        TweakCategory::DirectXRendering => "directx",
        TweakCategory::ShaderCachesGpu => "shaders",
        TweakCategory::UpscalersNvapiLatency => "upscalers",
        TweakCategory::ControllersCompat => "controllers",
    }
}

fn grammar_description(control: TweakControl) -> String {
    match control {
        TweakControl::Bool01 => "Boolean toggle: 1 (enabled) or 0 (disabled).".into(),
        TweakControl::BoolTrueFalse => "Boolean toggle: true or false.".into(),
        TweakControl::Enum(opts) => {
            let vals: Vec<&str> = opts.iter().map(|(v, _)| *v).collect();
            format!("Allowed values: {}.", vals.join(", "))
        }
        TweakControl::MultiToken(toks) => {
            format!("Comma-separated allowlisted flags: {}.", toks.join(", "))
        }
        TweakControl::DxvkHud => format!(
            "Mode (0, 1, full) or comma-separated flags: {}.",
            DXVK_HUD_FLAGS.join(", ")
        ),
        TweakControl::SizeWithUnit => {
            "Positive integer (1..9999) with K, M, or G suffix (e.g. 12G).".into()
        }
        TweakControl::IntRange { min, max, .. } => format!("Whole number between {min} and {max}."),
        TweakControl::GpuSelector {
            allow_pci,
            allow_index,
            allow_list,
        } => {
            let mut modes = Vec::new();
            if allow_index {
                modes.push("index (0..255)");
            }
            modes.push("PCI vendor:device (VVVV:DDDD)");
            if allow_pci {
                modes.push("pci-DDDD_BB_SS_F");
            }
            if allow_list {
                modes.push("list");
            }
            format!(
                "Allowed selectors: {} (optional trailing !).",
                modes.join(", ")
            )
        }
    }
}

/// Derive hardware/API relevance strictly from an already-assessed `ReportView` (zero extra I/O).
pub(super) fn relevance_from_report(report: &gsa_workspace::ReportView) -> RelevanceContext {
    let mut rel = RelevanceContext::default();
    let diag = &report.diagnostics;
    for gpu in &diag.system.gpus {
        if !gpu.is_hardware {
            continue;
        }
        rel.known_gpus = true;
        let low = gpu.vendor.to_ascii_lowercase();
        if low.contains("nvidia") {
            rel.has_nvidia = true;
        }
        if low.contains("amd") {
            rel.has_amd = true;
        }
        if low.contains("intel") {
            rel.has_intel = true;
        }
    }
    for api in &diag.game.graphics_apis {
        let low = api.to_ascii_lowercase();
        rel.known_apis = true;
        if low.contains("12") {
            rel.has_d3d12 = true;
        }
        if low.contains("11") || low.contains("10") || low.contains("9") {
            rel.has_d3d11 = true;
        }
        if low.contains("8") {
            rel.has_d3d8 = true;
        }
    }
    rel.has_anti_cheat = !diag.game.anti_cheat_hints.is_empty();
    rel
}

/// Aggregate host GPU relevance across already-assessed reports for Page 2 Global Profile
/// (strictly read-only; zero extra probing).
pub(super) fn aggregate_host_relevance<'a>(
    reports: impl IntoIterator<Item = &'a gsa_workspace::ReportView>,
) -> RelevanceContext {
    let mut rel = RelevanceContext::default();
    for report in reports {
        for gpu in &report.diagnostics.system.gpus {
            if !gpu.is_hardware {
                continue;
            }
            rel.known_gpus = true;
            let low = gpu.vendor.to_ascii_lowercase();
            if low.contains("nvidia") {
                rel.has_nvidia = true;
            }
            if low.contains("amd") {
                rel.has_amd = true;
            }
            if low.contains("intel") {
                rel.has_intel = true;
            }
        }
    }
    rel
}

fn pci_vendor_hex(vendor: &str) -> Option<&'static str> {
    let low = vendor.to_ascii_lowercase();
    if low.contains("nvidia") {
        Some("10de")
    } else if low.contains("amd") {
        Some("1002")
    } else if low.contains("intel") {
        Some("8086")
    } else {
        None
    }
}

fn push_discovered_gpus_from_report(
    report: &gsa_workspace::ReportView,
    out: &mut Vec<DiscoveredGpuOption>,
) {
    for gpu in &report.diagnostics.system.gpus {
        if !gpu.is_hardware {
            continue;
        }
        let Some(vendor_hex) = pci_vendor_hex(gpu.vendor) else {
            continue;
        };
        let dev = gpu.pci_device.trim();
        if dev.len() != 4 || !dev.bytes().all(|b| b.is_ascii_hexdigit()) || dev == "0000" {
            continue;
        }
        let pci_id = format!("{vendor_hex}:{}", dev.to_ascii_lowercase());
        if out.iter().any(|existing| existing.pci_id == pci_id) {
            continue;
        }
        let label = match gpu
            .model_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(name) => format!("{name} ({pci_id})"),
            None => format!("{} ({pci_id})", gpu.vendor),
        };
        out.push(DiscoveredGpuOption { pci_id, label });
    }
}

pub(super) fn discovered_gpus_from_report(
    report: &gsa_workspace::ReportView,
) -> Vec<DiscoveredGpuOption> {
    let mut out = Vec::new();
    push_discovered_gpus_from_report(report, &mut out);
    out
}

pub(super) fn aggregate_host_gpus<'a>(
    reports: impl IntoIterator<Item = &'a gsa_workspace::ReportView>,
) -> Vec<DiscoveredGpuOption> {
    let mut out = Vec::new();
    for report in reports {
        push_discovered_gpus_from_report(report, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::tests::{all_labels, descendants, on_gtk_thread, settle, until};

    #[test]
    fn tweaks_context_default_keeps_optional_fields_none() {
        let ctx = TweaksContext::default();
        assert!(ctx.is_global_page);
        assert!(ctx.game_title.is_none());
        assert!(ctx.launcher_target.is_none());
        assert!(ctx.setup_label.is_none());
        assert!(ctx.setup_command.is_none());
        assert!(ctx.setup_note.is_none());
        assert!(ctx.host_wrappers.is_none());
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn tweaks_view_shows_missing_binary_warnings_fixes_cascade_label_and_routes_inactive_apply() {
        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let game_yaml = tmp.path().join("lutris/games/sample.yml");
            let system_yaml = tmp.path().join("lutris/system.yml");
            std::fs::create_dir_all(game_yaml.parent().unwrap()).unwrap();
            std::fs::write(&game_yaml, "game:\n  exe: /games/S/s.exe\n").unwrap();

            let window = adw::Window::builder()
                .default_width(960)
                .default_height(780)
                .build();
            window.add_css_class("gsa-workspace");
            let overlay = adw::ToastOverlay::new();
            let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
            overlay.set_child(Some(&container));
            window.set_content(Some(&overlay));

            let saved = Rc::new(RefCell::new(None::<ApplyDialogOutcome>));
            let saved_slot = saved.clone();
            let ctx = TweaksContext {
                is_global_page: false,
                initial_filter: CatalogFilter::All,
                launcher: "Lutris".into(),
                game_title: Some("Sample Game".into()),
                game_key: Some("lutris-native-0123456789ab".into()),
                launcher_target: Some(LauncherTarget::Lutris {
                    game_yaml: game_yaml.clone(),
                    system_yaml,
                }),
                gsa_wrapper_active: false,
                host_wrappers: Some(HostWrappersDiagnostic {
                    game_performance: false,
                    gamemoderun: false,
                    mangohud: true,
                    gamescope: false,
                }),
                ..Default::default()
            };
            let view = TweaksView::new(
                Some(store.clone()),
                ctx,
                |_| {},
                move |out| {
                    saved_slot.replace(Some(out));
                },
            );
            container.append(&crate::desktop::scroll(&view.root));
            container.append(&crate::desktop::scroll(&view.gamescope_root));
            container.append(&view.pending_bar);
            window.present();
            until(|| window.is_mapped());
            settle();

            // Missing binary badges on gamemoderun, game-performance, and gamescope
            assert!(
                descendants(&view.root)
                    .into_iter()
                    .any(|w| w.widget_name() == "gsa-tweak-missing-gamemoderun")
            );
            assert!(
                descendants(&view.root)
                    .into_iter()
                    .any(|w| w.widget_name() == "gsa-tweak-missing-game-performance")
            );
            assert!(
                descendants(&view.gamescope_root)
                    .into_iter()
                    .any(|w| w.widget_name() == "gsa-gamescope-missing-badge")
            );

            // Cascade menu on wrapper must say "Set globally (gamemoderun)" without "=1"
            let cascade_btn = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-cascade-gamemoderun")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .expect("gamemoderun cascade menu");
            let pop = cascade_btn.popover().expect("cascade popover");
            let pop_labels = all_labels(&pop);
            assert!(
                pop_labels.iter().any(|l| l == "Set globally (gamemoderun)"),
                "Unexpected cascade labels: {pop_labels:?}"
            );
            assert!(!pop_labels.iter().any(|l| l.contains("gamemoderun=1")));

            // Stage an env tweak -> per-game inactive gsa-run shows "Review & Apply…" and opens staged dialog
            let ntsync_sw = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-ctrl-PROTON_USE_NTSYNC")
                .and_then(|w| w.downcast::<gtk::Switch>().ok())
                .expect("PROTON_USE_NTSYNC switch");
            ntsync_sw.activate();
            settle();
            let apply_btn = descendants(&view.pending_bar)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-pending-review-apply")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("Apply button");
            assert_eq!(apply_btn.label().as_deref(), Some("Review & Apply…"));
            apply_btn.emit_clicked();
            settle();

            // Confirm staged Review & Apply dialog -> enables Lutris gsa-run + writes profile
            let staged_confirm = descendants(&window)
                .into_iter()
                .chain(
                    gtk::Window::list_toplevels()
                        .into_iter()
                        .filter_map(|o| o.downcast::<gtk::Widget>().ok())
                        .flat_map(|w| descendants(&w)),
                )
                .find(|w| w.widget_name() == "gsa-staged-confirm")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("staged dialog confirm button");
            staged_confirm.emit_clicked();
            until(|| saved.borrow().is_some());
            settle();

            let out = saved.borrow().clone().unwrap();
            assert!(out.profile.is_some());
            assert!(out.launcher.is_some());
            assert!(
                std::fs::read_to_string(&game_yaml)
                    .unwrap()
                    .contains("gsa-run")
            );
            // After launcher enablement, gsa_wrapper_active flipped to true -> button reverts to "Apply"
            assert_eq!(apply_btn.label().as_deref(), Some("Apply"));

            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn tweaks_view_in_place_updates_preserve_focus_clear_global_and_stage_recommended_count() {
        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let mut global = GsaLaunchProfile::new_empty();
            global
                .env
                .insert("VKD3D_CONFIG".into(), "descriptor_heap".into());
            global.env.insert("DXVK_HUD".into(), "fps".into());
            global
                .env
                .insert("MESA_SHADER_CACHE_MAX_SIZE".into(), "12G".into());
            global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
            store.save_global(&global).unwrap();

            let mut per_game = GsaLaunchProfile::new_empty();
            per_game.env.insert("DXVK_FRAME_RATE".into(), "120".into());
            store
                .save_game("steam-native-100-0123456789ab", &per_game)
                .unwrap();

            let window = adw::Window::builder()
                .default_width(960)
                .default_height(780)
                .build();
            window.add_css_class("gsa-workspace");
            let overlay = adw::ToastOverlay::new();
            let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
            overlay.set_child(Some(&container));
            window.set_content(Some(&overlay));

            let view = TweaksView::new(
                Some(store),
                TweaksContext {
                    is_global_page: false,
                    initial_filter: CatalogFilter::Compatible,
                    launcher: "Steam".into(),
                    game_title: Some("Demo".into()),
                    game_key: Some("steam-native-100-0123456789ab".into()),
                    gsa_wrapper_active: true,
                    ..Default::default()
                },
                |_| {},
                |_| {},
            );
            container.append(&crate::desktop::scroll(&view.root));
            container.append(&view.pending_bar);
            window.present();
            until(|| window.is_mapped());
            settle();

            // 1. Toggling switch updates row in place without replacing widget or losing focus.
            let ntsync_sw = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-ctrl-PROTON_USE_NTSYNC")
                .and_then(|w| w.downcast::<gtk::Switch>().ok())
                .unwrap();
            let ptr_before = ntsync_sw.as_ptr();
            ntsync_sw.grab_focus();
            settle();
            ntsync_sw.activate();
            settle();
            let ntsync_sw_after = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-ctrl-PROTON_USE_NTSYNC")
                .and_then(|w| w.downcast::<gtk::Switch>().ok())
                .unwrap();
            assert_eq!(ptr_before, ntsync_sw_after.as_ptr());
            assert_eq!(
                gtk::prelude::GtkWindowExt::focus(&window).as_ref(),
                Some(ntsync_sw_after.upcast_ref::<gtk::Widget>())
            );

            // 2. "Clear" on inherited Global MultiToken / DxvkHud / Validated stages explicit Unset.
            for id in ["VKD3D_CONFIG", "DXVK_HUD", "MESA_SHADER_CACHE_MAX_SIZE"] {
                let btn = descendants(&view.root)
                    .into_iter()
                    .find(|w| w.widget_name() == format!("gsa-ctrl-{id}"))
                    .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                    .unwrap();
                let pop = btn.popover().unwrap();
                btn.popup();
                settle();
                let clear = crate::desktop::tests::button_by_label(&pop, "Clear");
                clear.emit_clicked();
                settle();
                assert_eq!(
                    view.current_effective_for(tweak_catalog::find_spec(id).unwrap()),
                    EffectiveRowState::PerGameUnset,
                    "Clear on inherited Global {id} must stage PerGameUnset"
                );
            }

            // 3. "Set globally" preserves per-game value (DXVK_FRAME_RATE=120, not default_on=60).
            let cascade_fps = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-cascade-DXVK_FRAME_RATE")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .unwrap();
            let pop_fps = cascade_fps.popover().unwrap();
            let global_labels = all_labels(&pop_fps);
            assert!(
                global_labels
                    .iter()
                    .any(|l| l == "Set globally (DXVK_FRAME_RATE=120)"),
                "Expected per-game value 120 in Set globally label: {global_labels:?}"
            );

            // 4. stage_recommended skips already-satisfied items in count.
            view.draft.borrow_mut().clear();
            view.sync_in_place();
            let items = vec![
                ProfileItem {
                    name: "PROTON_USE_NTSYNC".into(),
                    value: Some("1".into()),
                    action: ProfileAction::Enable,
                    scope: ProfileScopeAdvice::GlobalDefault,
                    scope_reason: "",
                },
                ProfileItem {
                    name: "PROTON_USE_PIPEWIRE".into(),
                    value: Some("1".into()),
                    action: ProfileAction::Enable,
                    scope: ProfileScopeAdvice::PerGameOnly,
                    scope_reason: "",
                },
            ];
            let staged = view.stage_recommended(&items);
            assert_eq!(
                staged, 1,
                "PROTON_USE_NTSYNC=1 already in global -> only 1 newly staged"
            );

            window.close();
            settle();
        });
    }

    #[test]
    fn discovered_gpus_from_report_extracts_valid_hardware_pci_ids() {
        let mut report = gsa_workspace::ReportView::project(
            gsa_advice::test_fixtures::space_marine_with_frame_generation(),
            gsa_workspace::AttemptToken(1),
        )
        .unwrap();
        report.diagnostics.system.gpus = vec![
            gsa_workspace::GpuDiagnostic {
                vendor: "AMD",
                pci_device: "744C".into(),
                model_name: Some("Radeon RX 7900 XTX".into()),
                kernel_driver: Some("amdgpu"),
                kernel_driver_version: None,
                vulkan_driver: Some("radv"),
                vulkan_driver_version: None,
                vulkan_api_version: None,
                is_hardware: true,
                ext_descriptor_heap: false,
                ext_descriptor_buffer: false,
                ext_nv_low_latency2: false,
            },
            gsa_workspace::GpuDiagnostic {
                vendor: "NVIDIA",
                pci_device: "0000".into(),
                model_name: Some("Bogus".into()),
                kernel_driver: None,
                kernel_driver_version: None,
                vulkan_driver: None,
                vulkan_driver_version: None,
                vulkan_api_version: None,
                is_hardware: true,
                ext_descriptor_heap: false,
                ext_descriptor_buffer: false,
                ext_nv_low_latency2: false,
            },
            gsa_workspace::GpuDiagnostic {
                vendor: "Intel",
                pci_device: "56a0".into(),
                model_name: None,
                kernel_driver: Some("xe"),
                kernel_driver_version: None,
                vulkan_driver: None,
                vulkan_driver_version: None,
                vulkan_api_version: None,
                is_hardware: false,
                ext_descriptor_heap: false,
                ext_descriptor_buffer: false,
                ext_nv_low_latency2: false,
            },
        ];
        let gpus = discovered_gpus_from_report(&report);
        assert_eq!(
            gpus,
            vec![DiscoveredGpuOption {
                pci_id: "1002:744c".into(),
                label: "Radeon RX 7900 XTX (1002:744c)".into(),
            }]
        );
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn mesa_vk_device_select_never_prefills_or_promotes_zero_pci_and_populates_discovered_gpus() {
        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let window = adw::Window::builder()
                .default_width(960)
                .default_height(780)
                .build();
            window.add_css_class("gsa-workspace");
            let overlay = adw::ToastOverlay::new();
            let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
            overlay.set_child(Some(&container));
            window.set_content(Some(&overlay));

            let view = TweaksView::new(
                Some(store),
                TweaksContext {
                    is_global_page: false,
                    initial_filter: CatalogFilter::All,
                    launcher: "Steam".into(),
                    game_title: Some("Demo".into()),
                    game_key: Some("steam-native-100-0123456789ab".into()),
                    gpus: vec![DiscoveredGpuOption {
                        pci_id: "1002:744c".into(),
                        label: "AMD Radeon RX 7900 XTX (1002:744c)".into(),
                    }],
                    ..Default::default()
                },
                |_| {},
                |_| {},
            );
            container.append(&crate::desktop::scroll(&view.root));
            container.append(&view.pending_bar);
            window.present();
            until(|| window.is_mapped());
            settle();

            let mesa_btn = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-ctrl-MESA_VK_DEVICE_SELECT")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .expect("MESA_VK_DEVICE_SELECT button");
            let pop = mesa_btn.popover().expect("MESA_VK_DEVICE_SELECT popover");
            let entry = descendants(&pop)
                .into_iter()
                .find_map(|w| w.downcast::<gtk::Entry>().ok())
                .expect("entry inside popover");
            assert_eq!(entry.text().as_str(), "");
            assert_ne!(entry.placeholder_text().as_deref(), Some("0000:0000"));

            let cascade_btn = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-cascade-MESA_VK_DEVICE_SELECT")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .expect("MESA_VK_DEVICE_SELECT cascade menu");
            let cascade_pop = cascade_btn.popover().expect("cascade popover");
            assert!(
                !all_labels(&cascade_pop)
                    .iter()
                    .any(|l| l.contains("0000:0000") || l.contains("MESA_VK_DEVICE_SELECT=)")),
                "must never expose bogus 0000:0000 or empty value in cascade menu: {:?}",
                all_labels(&cascade_pop)
            );
            let global_cascade_btn = descendants(&cascade_pop)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| {
                    b.label()
                        .as_deref()
                        .is_some_and(|l| l.starts_with("Set globally"))
                })
                .expect("cascade Set globally button");
            cascade_btn.popup();
            settle();
            assert!(
                !global_cascade_btn.is_visible(),
                "Set globally button must be hidden when MESA_VK_DEVICE_SELECT has no safe default"
            );
            cascade_btn.popdown();
            settle();

            // stage_recommended without an explicit value must NOT stage empty "" for MESA_VK_DEVICE_SELECT.
            let staged_empty = view.stage_recommended(&[ProfileItem {
                name: "MESA_VK_DEVICE_SELECT".into(),
                value: None,
                action: ProfileAction::Enable,
                scope: ProfileScopeAdvice::PerGameOnly,
                scope_reason: "",
            }]);
            assert_eq!(
                staged_empty, 0,
                "stage_recommended must skip MESA_VK_DEVICE_SELECT when value is None"
            );

            // Dynamic GPU pick button fills entry and stages 1002:744c!
            let only_btn = descendants(&pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-gpu-only-MESA_VK_DEVICE_SELECT-1002:744c")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("dynamic GPU strict button");
            mesa_btn.popup();
            settle();
            only_btn.emit_clicked();
            settle();
            assert_eq!(entry.text().as_str(), "1002:744c!");
            let stage_btn = crate::desktop::tests::button_by_label(&pop, "Stage");
            stage_btn.emit_clicked();
            settle();

            // Once staged per-game, cascade "Set globally" becomes visible with real value 1002:744c!
            cascade_btn.popup();
            settle();
            assert!(global_cascade_btn.is_visible());
            assert!(
                all_labels(&cascade_pop)
                    .iter()
                    .any(|l| l == "Set globally (MESA_VK_DEVICE_SELECT=1002:744c!)"),
                "expected real promoted value in cascade menu: {:?}",
                all_labels(&cascade_pop)
            );
            cascade_btn.popdown();
            settle();

            window.close();
            settle();
        });
    }
}
