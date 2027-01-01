//! Categorized Tweaks Catalog widget with tri-state Global -> Per-Game inheritance,
//! smart relevance folding, closed typed value controls, in-place row updates,
//! and zero-side-effect staging into a pinned Pending Changes bar.
use super::{
    apply_profile_dialog::{self, ApplyDialogOutcome, ProfileChangeSet, StagedReviewContext},
    async_guard::{RequestGate, RequestToken},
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowFlavor {
    Standard,
    Vkd3dDescriptorHeap,
    Vkd3dExtraFlags,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DescriptorHeapMode {
    Auto,
    On,
    Off,
}

fn parse_csv_tokens(val: Option<&str>) -> Vec<String> {
    val.map(|s| {
        s.split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect()
    })
    .unwrap_or_default()
}

fn descriptor_heap_mode_of(eff: &EffectiveRowState) -> DescriptorHeapMode {
    let tokens = parse_csv_tokens(effective_value(eff));
    if tokens.iter().any(|t| t == "no_descriptor_heap") {
        DescriptorHeapMode::Off
    } else if tokens.iter().any(|t| t == "descriptor_heap") {
        DescriptorHeapMode::On
    } else {
        DescriptorHeapMode::Auto
    }
}

fn vkd3d_extra_tokens_of(eff: &EffectiveRowState) -> Vec<String> {
    parse_csv_tokens(effective_value(eff))
        .into_iter()
        .filter(|t| t != "descriptor_heap" && t != "no_descriptor_heap")
        .collect()
}

struct TweakRowHandle {
    spec: &'static TweakSpec,
    flavor: RowFlavor,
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
    inner: Rc<TweaksInner>,
}

#[derive(Clone)]
pub(super) struct WeakTweaksView(std::rc::Weak<TweaksInner>);

impl WeakTweaksView {
    pub fn upgrade(&self) -> Option<TweaksView> {
        self.0.upgrade().map(|inner| TweaksView {
            root: inner.root.clone(),
            gamescope_root: inner.gamescope_root.clone(),
            pending_bar: inner.pending_bar.clone(),
            inner,
        })
    }
}

impl std::ops::Deref for TweaksView {
    type Target = TweaksInner;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

pub(super) struct TweaksInner {
    root: gtk::Box,
    gamescope_root: gtk::Box,
    pending_bar: gtk::Box,
    weak_self: std::cell::OnceCell<std::rc::Weak<TweaksInner>>,
    sections_box: gtk::Box,
    empty_box: gtk::Box,
    empty_label: gtk::Label,
    browse_compat_btn: gtk::Button,
    gamescope_host: gtk::Box,
    gamescope_search_entry: gtk::SearchEntry,
    gamescope_paused_banner: gtk::Box,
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
    #[cfg_attr(not(test), allow(dead_code))]
    has_store_override: bool,
    load_gate: RequestGate,
    user_changed_filter: Rc<Cell<bool>>,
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
    on_pending_changed: PendingChangedSlot,
}

type PendingChangedSlot = Rc<RefCell<Option<Rc<dyn Fn(usize)>>>>;
type ControlUpdater = Rc<dyn Fn(&EffectiveRowState)>;
type RowControlPair = (gtk::Widget, ControlUpdater);

impl TweaksView {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn new(
        store_override: Option<GsaProfileStore>,
        initial_ctx: TweaksContext,
        on_detail: impl Fn(DetailContent) + 'static,
        on_saved: impl Fn(ApplyDialogOutcome) + 'static,
    ) -> Self {
        Self::new_with_profiles(store_override, initial_ctx, None, on_detail, on_saved)
    }

    pub fn new_with_profiles(
        store_override: Option<GsaProfileStore>,
        initial_ctx: TweaksContext,
        initial_profiles: Option<(Option<GsaLaunchProfile>, Option<GsaLaunchProfile>)>,
        on_detail: impl Fn(DetailContent) + 'static,
        on_saved: impl Fn(ApplyDialogOutcome) + 'static,
    ) -> Self {
        let has_store_override = store_override.is_some();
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
        active_lbl.set_visible(false);
        let active_switch = gtk::Switch::new();
        active_switch.set_widget_name("gsa-profile-active-switch");
        active_switch.set_valign(gtk::Align::Center);
        active_switch.set_active(true);
        active_switch.set_visible(false);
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

        let gamescope_paused_banner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        gamescope_paused_banner.add_css_class("gsa-notice-banner");
        gamescope_paused_banner.set_widget_name("gsa-gamescope-paused-banner");
        gamescope_paused_banner.append(&label(
            "Profile paused — gsa-run will ignore this file until you turn Profile active back on.",
            "gsa-notice-text",
        ));
        gamescope_paused_banner.set_visible(false);
        gamescope_root.append(&gamescope_paused_banner);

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

        let inner = Rc::new(TweaksInner {
            root: root.clone(),
            gamescope_root: gamescope_root.clone(),
            pending_bar: pending_bar.clone(),
            weak_self: std::cell::OnceCell::new(),
            sections_box,
            empty_box,
            empty_label,
            browse_compat_btn: browse_compat_btn.clone(),
            gamescope_host,
            gamescope_search_entry,
            gamescope_paused_banner,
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
            has_store_override,
            load_gate: RequestGate::new(),
            user_changed_filter: Rc::new(Cell::new(false)),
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
            on_pending_changed: Rc::new(RefCell::new(None)),
        });
        let _ = inner.weak_self.set(Rc::downgrade(&inner));
        let view = Self {
            root,
            gamescope_root,
            pending_bar,
            inner,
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
            let v_w = view.weak();
            view.search_entry.connect_search_changed(move |_| {
                if let Some(v) = v_w.upgrade() {
                    v.sync_tweaks_in_place();
                }
            });
        }
        {
            let v_w = view.weak();
            view.gamescope_search_entry
                .connect_search_changed(move |_| {
                    if let Some(v) = v_w.upgrade() {
                        v.sync_gamescope_in_place();
                    }
                });
        }
        for (btn, mode) in [
            (f_rec, CatalogFilter::RecommendedAndActive),
            (f_compat, CatalogFilter::Compatible),
            (f_all, CatalogFilter::All),
        ] {
            let v_w = view.weak();
            btn.connect_toggled(move |b| {
                let Some(v) = v_w.upgrade() else { return };
                if v.suppress_filter_signal.get() {
                    return;
                }
                if b.is_active() {
                    v.user_changed_filter.set(true);
                    v.filter.set(mode);
                    v.rebuild_tweaks_layout();
                }
            });
        }

        // Wire Profile Active switch
        {
            let v_w = view.weak();
            view.active_switch.connect_state_set(move |_, active| {
                let Some(v) = v_w.upgrade() else {
                    return glib::Propagation::Proceed;
                };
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
                v.sync_gamescope_in_place();
                glib::Propagation::Proceed
            });
        }

        // Wire Discard & Apply
        {
            let v_w = view.weak();
            discard_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
                if v.applying.get() {
                    return;
                }
                v.draft.borrow_mut().clear();
                v.error_label.set_visible(false);
                v.gamescope_error_label.set_visible(false);
                v.sync_in_place();
            });
        }
        {
            let v_w = view.weak();
            review_btn.connect_clicked(move |btn| {
                if let Some(v) = v_w.upgrade() {
                    v.on_apply_clicked(btn);
                }
            });
        }

        if let Some((saved_g, saved_p)) = initial_profiles {
            view.apply_loaded_profiles_internal(saved_g, saved_p, true);
        } else if has_store_override {
            view.reload_from_store_with_fallback(true);
        } else {
            view.apply_loaded_profiles_internal(None, None, true);
            view.reload_from_store_async(true, None);
        }
        view
    }
}

impl TweaksInner {
    fn weak(&self) -> std::rc::Weak<Self> {
        self.weak_self.get().cloned().unwrap_or_default()
    }

    pub fn teardown(&self) {
        self.gamescope_section.borrow_mut().take();
        self.section_handles.borrow_mut().clear();
        self.on_pending_changed.borrow_mut().take();
    }

    pub fn set_on_pending_changed(&self, cb: impl Fn(usize) + 'static) {
        self.on_pending_changed.replace(Some(Rc::new(cb)));
        let changes = self.draft.borrow().change_count();
        let f = self.on_pending_changed.borrow().clone();
        if let Some(f) = f {
            f(changes);
        }
    }

    pub fn set_setup_command(&self, cmd: String) {
        self.ctx.borrow_mut().setup_command = Some(cmd);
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

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn set_context(&self, ctx: TweaksContext) {
        self.load_gate.invalidate();
        self.user_changed_filter.set(false);
        let initial_filter = ctx.initial_filter;
        self.ctx.replace(ctx);
        self.draft.borrow_mut().clear();
        self.error_label.set_visible(false);
        self.gamescope_error_label.set_visible(false);
        self.set_filter_programmatic(initial_filter);
        if self.has_store_override {
            self.reload_from_store_with_fallback(true);
        } else {
            self.apply_loaded_profiles_internal(None, None, true);
            self.reload_from_store_async(true, None);
        }
    }

    pub fn set_context_with_profiles(
        &self,
        ctx: TweaksContext,
        saved_global: Option<GsaLaunchProfile>,
        saved_game: Option<GsaLaunchProfile>,
    ) {
        self.load_gate.invalidate();
        self.user_changed_filter.set(false);
        let initial_filter = ctx.initial_filter;
        self.ctx.replace(ctx);
        self.draft.borrow_mut().clear();
        self.error_label.set_visible(false);
        self.gamescope_error_label.set_visible(false);
        self.set_filter_programmatic(initial_filter);
        self.apply_loaded_profiles_internal(saved_global, saved_game, true);
    }

    pub fn apply_loaded_profiles(
        &self,
        saved_global: Option<GsaLaunchProfile>,
        saved_game: Option<GsaLaunchProfile>,
    ) {
        self.load_gate.invalidate();
        self.apply_loaded_profiles_internal(
            saved_global,
            saved_game,
            !self.user_changed_filter.get(),
        );
    }

    pub fn begin_external_load(&self) -> RequestToken {
        self.load_gate.issue()
    }

    pub fn apply_loaded_profiles_if_current(
        &self,
        token: RequestToken,
        saved_global: Option<GsaLaunchProfile>,
        saved_game: Option<GsaLaunchProfile>,
    ) {
        if !self.load_gate.is_current(token) {
            return;
        }
        self.load_gate.invalidate();
        self.apply_loaded_profiles_internal(
            saved_global,
            saved_game,
            !self.user_changed_filter.get(),
        );
    }

    pub fn saved_global_snapshot(&self) -> Option<GsaLaunchProfile> {
        self.saved_global.borrow().clone()
    }

    pub fn draft_snapshot(&self) -> StagedProfileDraft {
        self.draft.borrow().clone()
    }

    pub fn restore_draft(&self, draft: StagedProfileDraft) {
        if draft.is_empty() {
            return;
        }
        *self.draft.borrow_mut() = draft;
        self.rebuild();
    }

    pub fn downgrade(&self) -> WeakTweaksView {
        WeakTweaksView(self.weak())
    }

    pub fn reload_from_store(&self) {
        self.reload_from_store_async(false, None);
    }

    /// Reload saved profiles after an out-of-band Gamescope toggle from the left rail,
    /// clearing any stale per-game Gamescope draft while preserving staged env/wrapper tweaks.
    pub fn reload_after_external_gamescope(&self) {
        self.draft.borrow_mut().game_gamescope = None;
        self.reload_from_store_async(false, None);
    }

    fn apply_loaded_profiles_internal(
        &self,
        saved_global: Option<GsaLaunchProfile>,
        saved_game: Option<GsaLaunchProfile>,
        allow_fallback: bool,
    ) {
        self.saved_global.replace(saved_global);
        self.saved_game.replace(saved_game);
        if allow_fallback && self.ctx.borrow().initial_filter == CatalogFilter::RecommendedAndActive
        {
            let active_count = self.count_active_recommended_items();
            self.set_filter_programmatic(if active_count == 0 {
                CatalogFilter::Compatible
            } else {
                CatalogFilter::RecommendedAndActive
            });
        }
        self.rebuild();
    }

    fn reload_from_store_async(&self, allow_fallback: bool, on_done: Option<Box<dyn FnOnce()>>) {
        let token = self.load_gate.issue();
        let store_opt = (*self.store).clone();
        let game_key = self.ctx.borrow().game_key.clone();
        let v_w = self.weak();
        glib::MainContext::default().spawn_local(async move {
            let loaded = gtk::gio::spawn_blocking(move || {
                let store = store_opt.or_else(|| GsaProfileStore::from_environment().ok())?;
                let g = store.load_global().ok().flatten();
                let p = game_key
                    .as_deref()
                    .and_then(|k| store.load_game(k).ok().flatten());
                Some((g, p))
            })
            .await
            .ok()
            .flatten();
            if let Some(v) = v_w.upgrade()
                && v.load_gate.is_current(token)
                && let Some((g, p)) = loaded
            {
                let fallback = allow_fallback && !v.user_changed_filter.get();
                v.apply_loaded_profiles_internal(g, p, fallback);
            }
            if let Some(cb) = on_done {
                cb();
            }
        });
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
            self.apply_loaded_profiles_internal(g, p, allow_fallback);
        } else {
            self.apply_loaded_profiles_internal(None, None, allow_fallback);
        }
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
        if self.applying.get() {
            return 0;
        }
        let mut staged = 0usize;
        let mut first_error: Option<String> = None;
        let saved_g = self.saved_global.borrow().clone();
        let saved_p = self.saved_game.borrow().clone();
        let is_global_page = self.ctx.borrow().is_global_page;
        let mut draft = self.draft.borrow_mut();
        for item in items {
            let Some(spec) = tweak_catalog::find_spec(&item.name) else {
                continue;
            };
            let prev = draft.clone();
            let to_global = item.scope == ProfileScopeAdvice::GlobalDefault;
            match (spec.target, item.action) {
                (TweakTarget::Env(key), ProfileAction::Enable | ProfileAction::Keep) => {
                    let Some(mut val) = item
                        .value
                        .clone()
                        .or_else(|| has_safe_default_on(spec).then(|| spec.default_on.to_owned()))
                    else {
                        continue;
                    };
                    if key == "VKD3D_CONFIG"
                        && matches!(val.as_str(), "descriptor_heap" | "no_descriptor_heap")
                    {
                        let eff = self.compute_effective_with(
                            spec,
                            to_global,
                            &draft,
                            saved_g.as_ref(),
                            saved_p.as_ref(),
                        );
                        let mut merged = vkd3d_extra_tokens_of(&eff);
                        merged.insert(0, val);
                        val = merged.join(",");
                    } else if key == "DXVK_CONFIG" {
                        let eff = self.compute_effective_with(
                            spec,
                            to_global,
                            &draft,
                            saved_g.as_ref(),
                            saved_p.as_ref(),
                        );
                        if let Some(existing) = effective_value(&eff).filter(|s| !s.is_empty()) {
                            let incoming: Vec<(&str, &str)> = val
                                .split([';', ','])
                                .filter_map(|part| part.trim().split_once('='))
                                .map(|(k, v)| (k.trim(), v.trim()))
                                .filter(|(k, v)| !k.is_empty() && !v.is_empty())
                                .collect();
                            let mut merged: Vec<String> = existing
                                .split([';', ','])
                                .filter_map(|part| part.trim().split_once('='))
                                .map(|(k, v)| (k.trim(), v.trim()))
                                .filter(|(k, v)| {
                                    !k.is_empty()
                                        && !v.is_empty()
                                        && !incoming.iter().any(|(ik, _)| ik == k)
                                })
                                .map(|(k, v)| format!("{k}={v}"))
                                .collect();
                            for (k, v) in incoming {
                                merged.push(format!("{k}={v}"));
                            }
                            if let Ok(norm) =
                                gsa_launch::env_registry::validate_dxvk_config(&merged.join(";"))
                            {
                                val = norm;
                            }
                        }
                    }
                    let res = if to_global {
                        let g_res = draft.stage_global_env(
                            saved_g.as_ref(),
                            key,
                            StagedEnvAction::Set(val.clone()),
                        );
                        if g_res.is_ok() && !is_global_page {
                            let preview_g = draft.preview_global(saved_g.as_ref());
                            let preview_p = draft.preview_game(saved_p.as_ref());
                            if preview_g.enabled
                                && preview_p.enabled
                                && (preview_p.unset.contains(key)
                                    || preview_p.custom_env.contains_key(key)
                                    || preview_p
                                        .env
                                        .get(key)
                                        .is_some_and(|v| Some(v) != preview_g.env.get(key)))
                            {
                                draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Clear)
                            } else {
                                g_res
                            }
                        } else {
                            g_res
                        }
                    } else {
                        draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Set(val))
                    };
                    if let Err(err) = res
                        && first_error.is_none()
                    {
                        first_error = Some(err);
                    }
                }
                (TweakTarget::Env(key), ProfileAction::Disable) => {
                    if let Some(mut val) = item.value.clone() {
                        if key == "VKD3D_CONFIG" {
                            let eff = self.compute_effective_with(
                                spec,
                                to_global,
                                &draft,
                                saved_g.as_ref(),
                                saved_p.as_ref(),
                            );
                            let mut merged = parse_csv_tokens(Some(&val));
                            for tok in vkd3d_extra_tokens_of(&eff) {
                                if !merged.iter().any(|t| t == &tok) {
                                    merged.push(tok);
                                }
                            }
                            val = merged.join(",");
                        }
                        let res = if to_global {
                            let g_res = draft.stage_global_env(
                                saved_g.as_ref(),
                                key,
                                StagedEnvAction::Set(val.clone()),
                            );
                            if g_res.is_ok() && !is_global_page {
                                let preview_g = draft.preview_global(saved_g.as_ref());
                                let preview_p = draft.preview_game(saved_p.as_ref());
                                if preview_g.enabled
                                    && preview_p.enabled
                                    && (preview_p.unset.contains(key)
                                        || preview_p.custom_env.contains_key(key)
                                        || preview_p
                                            .env
                                            .get(key)
                                            .is_some_and(|v| Some(v) != preview_g.env.get(key)))
                                {
                                    draft.stage_game_env(
                                        saved_p.as_ref(),
                                        key,
                                        StagedEnvAction::Clear,
                                    )
                                } else {
                                    g_res
                                }
                            } else {
                                g_res
                            }
                        } else {
                            draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Set(val))
                        };
                        if let Err(err) = res
                            && first_error.is_none()
                        {
                            first_error = Some(err);
                        }
                    } else {
                        let res = if to_global {
                            let g_res = draft.stage_global_env(
                                saved_g.as_ref(),
                                key,
                                StagedEnvAction::Clear,
                            );
                            if g_res.is_ok() && !is_global_page {
                                let preview_g = draft.preview_global(saved_g.as_ref());
                                let preview_p = draft.preview_game(saved_p.as_ref());
                                if preview_g.enabled
                                    && preview_p.enabled
                                    && (preview_p.env.contains_key(key)
                                        || preview_p.custom_env.contains_key(key))
                                {
                                    draft.stage_game_env(
                                        saved_p.as_ref(),
                                        key,
                                        StagedEnvAction::Clear,
                                    )
                                } else {
                                    g_res
                                }
                            } else {
                                g_res
                            }
                        } else {
                            draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Unset)
                        };
                        if let Err(err) = res
                            && first_error.is_none()
                        {
                            first_error = Some(err);
                        }
                    }
                }
                (TweakTarget::Wrapper(w), ProfileAction::Enable | ProfileAction::Keep) => {
                    if to_global {
                        draft.stage_global_wrapper(
                            saved_g.as_ref(),
                            w,
                            StagedWrapperAction::Enable,
                        );
                        if !is_global_page {
                            let preview_g = draft.preview_global(saved_g.as_ref());
                            let preview_p = draft.preview_game(saved_p.as_ref());
                            if preview_g.enabled
                                && preview_p.enabled
                                && preview_p.disable_wrappers.contains(&w)
                            {
                                draft.stage_game_wrapper(
                                    saved_p.as_ref(),
                                    w,
                                    StagedWrapperAction::Clear,
                                );
                            }
                        }
                    } else {
                        draft.stage_game_wrapper(saved_p.as_ref(), w, StagedWrapperAction::Enable);
                    }
                }
                (TweakTarget::Wrapper(w), ProfileAction::Disable) => {
                    if to_global {
                        draft.stage_global_wrapper(saved_g.as_ref(), w, StagedWrapperAction::Clear);
                        if !is_global_page {
                            let preview_g = draft.preview_global(saved_g.as_ref());
                            let preview_p = draft.preview_game(saved_p.as_ref());
                            if preview_g.enabled
                                && preview_p.enabled
                                && preview_p.wrappers.contains(&w)
                            {
                                draft.stage_game_wrapper(
                                    saved_p.as_ref(),
                                    w,
                                    StagedWrapperAction::Clear,
                                );
                            }
                        }
                    } else {
                        draft.stage_game_wrapper(saved_p.as_ref(), w, StagedWrapperAction::Disable);
                    }
                }
            }
            if *draft != prev {
                staged += 1;
            }
        }
        drop(draft);
        if let Some(err) = first_error {
            self.error_label.set_label(&err);
            self.error_label.set_visible(true);
        } else {
            self.error_label.set_visible(false);
        }
        if staged > 0 && self.filter.get() == CatalogFilter::RecommendedAndActive {
            self.rebuild_tweaks_layout();
        } else {
            self.sync_in_place();
        }
        staged
    }

    /// Return the currently displayed inline staging error, if any.
    pub fn last_stage_error(&self) -> Option<String> {
        if self.error_label.is_visible() {
            let txt = self.error_label.label().to_string();
            (!txt.is_empty()).then_some(txt)
        } else {
            None
        }
    }

    fn record_stage_result(&self, res: Result<(), String>) {
        match res {
            Ok(()) => self.error_label.set_visible(false),
            Err(err) => {
                self.error_label.set_label(&err);
                self.error_label.set_visible(true);
            }
        }
    }

    /// Stage a single recommended `ProfileItem` cleanly in memory without writing to disk.
    pub fn stage_single_item(&self, item: &ProfileItem) -> bool {
        self.stage_recommended(std::slice::from_ref(item)) > 0
    }

    /// Stage a per-game Gamescope advice fix cleanly in memory (materializing a per-game
    /// override when inherited from Global Gamescope). Returns `true` if staged.
    pub fn stage_gamescope_fix(
        &self,
        fix: gsa_launch::gamescope_profile::GamescopeAdviceFix,
    ) -> bool {
        if self.applying.get() || self.ctx.borrow().is_global_page {
            return false;
        }
        let saved_g = self.saved_global.borrow().clone();
        let saved_p = self.saved_game.borrow().clone();
        let mut draft = self.draft.borrow_mut();
        let preview_g = draft.preview_global(saved_g.as_ref());
        let preview_p = draft.preview_game(saved_p.as_ref());
        let global_gs = preview_g
            .enabled
            .then_some(preview_g.gamescope.as_ref())
            .flatten();
        let game_gs = preview_p.gamescope.as_ref();
        let Some(next_cfg) =
            gsa_launch::gamescope_profile::apply_gamescope_advice_fix(global_gs, game_gs, fix)
        else {
            return false;
        };
        if let Err(err) = draft.stage_game_gamescope(saved_p.as_ref(), Some(next_cfg)) {
            self.gamescope_error_label.set_label(&err);
            self.gamescope_error_label.set_visible(true);
            return false;
        }
        self.gamescope_error_label.set_visible(false);
        drop(draft);
        self.refresh_chrome();
        self.sync_gamescope_in_place();
        true
    }

    /// Build a standalone single-change `StagedProfileDraft` for applying a per-game
    /// Gamescope advice fix directly via the Apply dialog.
    pub fn build_gamescope_fix_draft(
        &self,
        fix: gsa_launch::gamescope_profile::GamescopeAdviceFix,
    ) -> Option<StagedProfileDraft> {
        if self.ctx.borrow().is_global_page {
            return None;
        }
        let saved_g = self.saved_global.borrow().clone();
        let saved_p = self.saved_game.borrow().clone();
        let global_gs = saved_g
            .as_ref()
            .filter(|p| p.enabled)
            .and_then(|p| p.gamescope.as_ref());
        let game_gs = saved_p.as_ref().and_then(|p| p.gamescope.as_ref());
        let next_cfg =
            gsa_launch::gamescope_profile::apply_gamescope_advice_fix(global_gs, game_gs, fix)?;
        let mut draft = StagedProfileDraft::default();
        draft
            .stage_game_gamescope(saved_p.as_ref(), Some(next_cfg))
            .ok()?;
        (!draft.is_empty()).then_some(draft)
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
        let direct_mode = ctx.is_global_page || ctx.gsa_wrapper_active;
        let setup_command = if direct_mode {
            None
        } else {
            ctx.setup_command.clone().or_else(|| {
                Some(if ctx.launcher == "Steam" {
                    "gsa-run %command%".to_owned()
                } else {
                    "gsa-run".to_owned()
                })
            })
        };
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
            let has_g = change_set.items.iter().any(|i| i.initial_global);
            let has_p = change_set.items.iter().any(|i| !i.initial_global);
            let target_label = if ctx.is_global_page || (has_g && !has_p) {
                "Global profile"
            } else if has_g && has_p {
                "Global & game profiles"
            } else {
                "game profile"
            };
            let summary = format!(
                "Applied {change_count} change{} to {target_label}",
                if change_count == 1 { "" } else { "s" }
            );
            self.applying.set(true);
            self.apply_btn.set_sensitive(false);
            self.pending_bar.set_sensitive(false);
            self.sections_box.set_sensitive(false);
            self.gamescope_host.set_sensitive(false);
            self.active_switch.set_sensitive(false);
            let v_w = self.weak();
            let on_saved = self.on_saved.clone();
            let host = parent.clone();
            apply_profile_dialog::apply_change_set_direct_with_store(
                store,
                parent,
                change_set,
                summary,
                move |res| {
                    let Some(v) = v_w.upgrade() else {
                        if let Ok(outcome) = res {
                            on_saved(outcome);
                        }
                        return;
                    };
                    if let Ok(outcome) = res {
                        if !outcome.is_undo {
                            let editable = !v.ctx.borrow().read_only_mode;
                            v.applying.set(false);
                            v.apply_btn.set_sensitive(true);
                            v.pending_bar.set_sensitive(true);
                            v.sections_box.set_sensitive(editable);
                            v.gamescope_host.set_sensitive(editable);
                            v.active_switch.set_sensitive(editable);
                            v.draft.borrow_mut().clear();
                            v.error_label.set_visible(false);
                            v.gamescope_error_label.set_visible(false);
                        }
                        if outcome.launcher_reverted {
                            v.ctx.borrow_mut().gsa_wrapper_active = false;
                        }
                        let on_saved_cb = on_saved.clone();
                        v.reload_from_store_async(
                            false,
                            Some(Box::new(move || {
                                on_saved_cb(outcome);
                            })),
                        );
                    } else if let Err(err) = res {
                        let editable = !v.ctx.borrow().read_only_mode;
                        v.applying.set(false);
                        v.apply_btn.set_sensitive(true);
                        v.pending_bar.set_sensitive(true);
                        v.sections_box.set_sensitive(editable);
                        v.gamescope_host.set_sensitive(editable);
                        v.active_switch.set_sensitive(editable);
                        v.show_apply_error(&host, &err);
                    }
                },
            );
            return;
        }

        let v_w = self.weak();
        let on_saved = self.on_saved.clone();
        let anchor = parent.clone().upcast::<gtk::Widget>();
        let dialog = apply_profile_dialog::open_change_set_with_store(
            store,
            change_set,
            Some(anchor),
            move |outcome| {
                let Some(v) = v_w.upgrade() else {
                    on_saved(outcome);
                    return;
                };
                if !outcome.is_undo {
                    v.draft.borrow_mut().clear();
                    v.error_label.set_visible(false);
                    v.gamescope_error_label.set_visible(false);
                }
                if outcome.launcher.is_some() {
                    v.ctx.borrow_mut().gsa_wrapper_active = true;
                } else if outcome.launcher_reverted {
                    v.ctx.borrow_mut().gsa_wrapper_active = false;
                }
                let on_saved_cb = on_saved.clone();
                v.reload_from_store_async(
                    false,
                    Some(Box::new(move || {
                        on_saved_cb(outcome);
                    })),
                );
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
        let (is_global, read_only, gsa_active) = {
            let ctx = self.ctx.borrow();
            (
                ctx.is_global_page,
                ctx.read_only_mode,
                ctx.gsa_wrapper_active,
            )
        };
        let (env_count, enabled, changes) = {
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
            (env_count, enabled, draft.change_count())
        };

        self.entries_pill
            .set_label(&format!("{env_count} / {MAX_ENV_ENTRIES} env"));
        self.suppress_active_signal.set(true);
        self.active_switch.set_active(enabled);
        self.active_switch
            .set_sensitive(!read_only && !self.applying.get());
        self.suppress_active_signal.set(false);
        self.paused_banner.set_visible(!enabled);
        self.gamescope_paused_banner.set_visible(!enabled);

        self.pending_bar.set_visible(!read_only && changes > 0);
        self.pending_label.set_label(&format!(
            "{changes} staged change{} (unsaved)",
            if changes == 1 { "" } else { "s" }
        ));
        self.apply_btn.set_label(if is_global || gsa_active {
            "Apply Changes"
        } else {
            "Review & Apply…"
        });
        let cb = self.on_pending_changed.borrow().clone();
        if let Some(cb) = cb {
            cb(if read_only { 0 } else { changes });
        }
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
        let g_gs = if ctx.is_global_page || preview_g.enabled {
            preview_g.gamescope.clone().unwrap_or_default()
        } else {
            Default::default()
        };
        let p_gs = preview_p.gamescope.clone().unwrap_or_default();

        let v_gs_w = self.weak();
        let is_global_gs = ctx.is_global_page;
        let profile_paused = if ctx.is_global_page {
            !preview_g.enabled
        } else {
            !preview_p.enabled
        };
        let gs_section = GamescopeSection::new(GamescopeSectionArgs {
            is_global_page: is_global_gs,
            read_only: ctx.read_only_mode,
            two_cols,
            query,
            global_cfg: g_gs,
            game_cfg: p_gs,
            external_steam_cfg: ctx.external_gamescope.clone(),
            host_gamescope_installed: ctx.host_wrappers.as_ref().map(|w| w.gamescope),
            profile_paused,
            adv_expanded: self.gamescope_adv_expanded.clone(),
            on_update: Rc::new(move |next_cfg| {
                let Some(v_gs) = v_gs_w.upgrade() else {
                    return false;
                };
                let res = if is_global_gs {
                    v_gs.draft
                        .borrow_mut()
                        .stage_global_gamescope(v_gs.saved_global.borrow().as_ref(), next_cfg)
                } else {
                    v_gs.draft
                        .borrow_mut()
                        .stage_game_gamescope(v_gs.saved_game.borrow().as_ref(), next_cfg)
                };
                let ok = res.is_ok();
                if let Err(err) = res {
                    v_gs.gamescope_error_label.set_label(&err);
                    v_gs.gamescope_error_label.set_visible(true);
                } else {
                    v_gs.gamescope_error_label.set_visible(false);
                }
                v_gs.refresh_chrome();
                v_gs.sync_gamescope_in_place();
                ok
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
            let g_gs = if ctx.is_global_page || preview_g.enabled {
                preview_g.gamescope.clone().unwrap_or_default()
            } else {
                Default::default()
            };
            let p_gs = preview_p.gamescope.clone().unwrap_or_default();
            let profile_paused = if ctx.is_global_page {
                !preview_g.enabled
            } else {
                !preview_p.enabled
            };
            s.update(GamescopeUpdateArgs {
                query,
                global_cfg: g_gs,
                game_cfg: p_gs,
                external_steam_cfg: ctx.external_gamescope,
                host_gamescope_installed: ctx.host_wrappers.as_ref().map(|w| w.gamescope),
                profile_paused,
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
            let cat_tip = format!(
                "<b>{}</b>\n\n{}",
                glib::markup_escape_text(category.title()),
                glib::markup_escape_text(category.description())
            );
            cat_help.set_tooltip_markup(Some(&cat_tip));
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
                .flat_map(|&spec| {
                    let rows = self.build_rows_for_spec(spec);
                    if filter == CatalogFilter::RecommendedAndActive && spec.id == "VKD3D_CONFIG" {
                        let eff = self.compute_effective_with(
                            spec,
                            ctx.is_global_page,
                            &draft,
                            saved_g.as_ref(),
                            saved_p.as_ref(),
                        );
                        let empty_d = StagedProfileDraft::default();
                        let saved_eff = self.compute_effective_with(
                            spec,
                            ctx.is_global_page,
                            &empty_d,
                            saved_g.as_ref(),
                            saved_p.as_ref(),
                        );
                        let ext_tokens =
                            parse_csv_tokens(ctx.external_by_id.get(spec.id).map(String::as_str));
                        let dh_needed = descriptor_heap_mode_of(&eff) != DescriptorHeapMode::Auto
                            || descriptor_heap_mode_of(&saved_eff) != DescriptorHeapMode::Auto
                            || matches!(eff, EffectiveRowState::PerGameUnset)
                            || matches!(saved_eff, EffectiveRowState::PerGameUnset)
                            || ctx
                                .advice_by_id
                                .get(spec.id)
                                .is_some_and(|a| a.state.actionable())
                            || ext_tokens
                                .iter()
                                .any(|t| t == "descriptor_heap" || t == "no_descriptor_heap");
                        let extra_needed = !vkd3d_extra_tokens_of(&eff).is_empty()
                            || !vkd3d_extra_tokens_of(&saved_eff).is_empty()
                            || ext_tokens
                                .iter()
                                .any(|t| t != "descriptor_heap" && t != "no_descriptor_heap");
                        rows.into_iter()
                            .filter(move |r| match r.flavor {
                                RowFlavor::Vkd3dDescriptorHeap => dh_needed,
                                RowFlavor::Vkd3dExtraFlags => extra_needed,
                                RowFlavor::Standard => true,
                            })
                            .collect()
                    } else {
                        rows
                    }
                })
                .collect();
            if !primary_rows.is_empty() {
                section.append(&layout_tweak_rows(&primary_rows, two_cols));
            }

            let folded_rows: Vec<TweakRowHandle> = folded_specs
                .iter()
                .flat_map(|&spec| self.build_rows_for_spec(spec))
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

        let empty_draft = StagedProfileDraft::default();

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
                let saved_effective = self.compute_effective_with(
                    row_h.spec,
                    ctx.is_global_page,
                    &empty_draft,
                    saved_g.as_ref(),
                    saved_p.as_ref(),
                );
                if row_h.flavor != RowFlavor::Vkd3dExtraFlags
                    && !matches!(effective, EffectiveRowState::NotSet)
                {
                    active_count += 1;
                }
                if row_h.flavor != RowFlavor::Vkd3dExtraFlags
                    && ctx
                        .advice_by_id
                        .get(row_h.spec.id)
                        .is_some_and(|a| a.state.actionable())
                {
                    recommended_count += 1;
                }
                self.sync_row_handle(row_h, &ctx, &effective, &saved_effective);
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
                let saved_effective = self.compute_effective_with(
                    row_h.spec,
                    ctx.is_global_page,
                    &empty_draft,
                    saved_g.as_ref(),
                    saved_p.as_ref(),
                );
                if row_h.flavor != RowFlavor::Vkd3dExtraFlags
                    && !matches!(effective, EffectiveRowState::NotSet)
                {
                    active_count += 1;
                }
                if row_h.flavor != RowFlavor::Vkd3dExtraFlags
                    && ctx
                        .advice_by_id
                        .get(row_h.spec.id)
                        .is_some_and(|a| a.state.actionable())
                {
                    recommended_count += 1;
                }
                self.sync_row_handle(row_h, &ctx, &effective, &saved_effective);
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
            } else if ctx.is_global_page {
                "No active or recommended global tweaks yet."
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
            }) || saved_g.is_some_and(|g| {
                g.enabled
                    && match spec.target {
                        TweakTarget::Env(k) => g.env.contains_key(k),
                        TweakTarget::Wrapper(w) => g.wrappers.contains(&w),
                    }
            })
        }
    }

    fn global_has_spec(&self, spec: &'static TweakSpec) -> bool {
        let g = self
            .draft
            .borrow()
            .preview_global(self.saved_global.borrow().as_ref());
        if !g.enabled {
            return false;
        }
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
        saved_effective: &EffectiveRowState,
    ) {
        let spec = handle.spec;
        let advice = ctx.advice_by_id.get(spec.id);
        let external = ctx.external_by_id.get(spec.id);

        let is_staged = match handle.flavor {
            RowFlavor::Standard => effective != saved_effective,
            RowFlavor::Vkd3dDescriptorHeap => {
                descriptor_heap_mode_of(effective) != descriptor_heap_mode_of(saved_effective)
                    || (matches!(effective, EffectiveRowState::PerGameUnset)
                        != matches!(saved_effective, EffectiveRowState::PerGameUnset))
            }
            RowFlavor::Vkd3dExtraFlags => {
                vkd3d_extra_tokens_of(effective) != vkd3d_extra_tokens_of(saved_effective)
            }
        };

        if advice.is_some_and(|a| a.state.actionable())
            && handle.flavor != RowFlavor::Vkd3dExtraFlags
        {
            handle.row.add_css_class("gsa-tweak-recommended");
        } else {
            handle.row.remove_css_class("gsa-tweak-recommended");
        }

        if is_staged {
            handle.row.add_css_class("gsa-tweak-staged");
        } else {
            handle.row.remove_css_class("gsa-tweak-staged");
        }

        let row_is_active = match handle.flavor {
            RowFlavor::Standard => matches!(
                effective,
                EffectiveRowState::GlobalOnly(_) | EffectiveRowState::PerGameOverride(_)
            ),
            RowFlavor::Vkd3dDescriptorHeap => {
                descriptor_heap_mode_of(effective) != DescriptorHeapMode::Auto
            }
            RowFlavor::Vkd3dExtraFlags => !vkd3d_extra_tokens_of(effective).is_empty(),
        };

        if row_is_active {
            handle.row.add_css_class("gsa-tweak-active");
            handle.row.remove_css_class("gsa-tweak-unset");
        } else if matches!(effective, EffectiveRowState::PerGameUnset) {
            handle.row.remove_css_class("gsa-tweak-active");
            handle.row.add_css_class("gsa-tweak-unset");
        } else {
            handle.row.remove_css_class("gsa-tweak-active");
            handle.row.remove_css_class("gsa-tweak-unset");
        }

        let (state_text, state_cls, show_pill) = match handle.flavor {
            RowFlavor::Vkd3dDescriptorHeap => {
                let mode = descriptor_heap_mode_of(effective);
                let inherited =
                    matches!(effective, EffectiveRowState::GlobalOnly(_)) && !ctx.is_global_page;
                let ext_dh = external.and_then(|raw| {
                    parse_csv_tokens(Some(raw.as_str()))
                        .into_iter()
                        .find(|t| t == "descriptor_heap" || t == "no_descriptor_heap")
                });
                let (label_txt, cls, visible) =
                    if matches!(effective, EffectiveRowState::PerGameUnset) {
                        if is_staged {
                            ("Staged · Unset".into(), "gsa-medium", true)
                        } else {
                            ("Unset for this game".into(), "gsa-medium", true)
                        }
                    } else {
                        match mode {
                            DescriptorHeapMode::On => {
                                if is_staged {
                                    ("Staged · descriptor_heap".into(), "gsa-medium", true)
                                } else if inherited {
                                    ("Inherited · descriptor_heap".into(), "gsa-accent", true)
                                } else {
                                    ("On · descriptor_heap".into(), "gsa-good", true)
                                }
                            }
                            DescriptorHeapMode::Off => {
                                if is_staged {
                                    ("Staged · no_descriptor_heap".into(), "gsa-medium", true)
                                } else if inherited {
                                    ("Inherited · no_descriptor_heap".into(), "gsa-accent", true)
                                } else {
                                    ("Off · no_descriptor_heap".into(), "gsa-medium", true)
                                }
                            }
                            DescriptorHeapMode::Auto => {
                                if is_staged {
                                    ("Staged · Auto".into(), "gsa-medium", true)
                                } else if let Some(tok) = ext_dh {
                                    (format!("In {}: {tok}", ctx.launcher), "gsa-neutral", true)
                                } else {
                                    ("Auto (default)".into(), "gsa-neutral", false)
                                }
                            }
                        }
                    };
                (label_txt, cls, visible)
            }
            RowFlavor::Vkd3dExtraFlags => {
                let extra = vkd3d_extra_tokens_of(effective);
                let inherited =
                    matches!(effective, EffectiveRowState::GlobalOnly(_)) && !ctx.is_global_page;
                let ext_extra: Vec<String> = external
                    .map(|raw| {
                        parse_csv_tokens(Some(raw.as_str()))
                            .into_iter()
                            .filter(|t| t != "descriptor_heap" && t != "no_descriptor_heap")
                            .collect()
                    })
                    .unwrap_or_default();
                if matches!(effective, EffectiveRowState::PerGameUnset) {
                    if is_staged {
                        ("Staged · Unset".into(), "gsa-medium", true)
                    } else {
                        ("Unset for this game".into(), "gsa-medium", true)
                    }
                } else if is_staged {
                    let txt = if extra.is_empty() {
                        "Staged · Clear".into()
                    } else {
                        format!("Staged · {}", extra.join(","))
                    };
                    (txt, "gsa-medium", true)
                } else if !extra.is_empty() {
                    let joined = extra.join(",");
                    if inherited {
                        (format!("Inherited · {joined}"), "gsa-accent", true)
                    } else if ctx.is_global_page {
                        (format!("Global: {joined}"), "gsa-accent", true)
                    } else {
                        (format!("This game: {joined}"), "gsa-good", true)
                    }
                } else if !ext_extra.is_empty() {
                    (
                        format!("In {}: {}", ctx.launcher, ext_extra.join(",")),
                        "gsa-neutral",
                        true,
                    )
                } else {
                    ("Not set".into(), "gsa-neutral", false)
                }
            }
            RowFlavor::Standard => {
                if is_staged {
                    let txt = match effective {
                        EffectiveRowState::NotSet => "Staged · Clear".into(),
                        EffectiveRowState::GlobalOnly(v) => format!("Staged · Global: {v}"),
                        EffectiveRowState::PerGameOverride(v) => format!("Staged · {v}"),
                        EffectiveRowState::PerGameUnset => match spec.target {
                            TweakTarget::Env(_) => "Staged · Unset".into(),
                            TweakTarget::Wrapper(_) => "Staged · Disable".into(),
                        },
                    };
                    (txt, "gsa-medium", true)
                } else {
                    let (txt, cls) = match effective {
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
                        EffectiveRowState::PerGameOverride(v) => {
                            (format!("This game: {v}"), "gsa-good")
                        }
                        EffectiveRowState::PerGameUnset => (
                            match spec.target {
                                TweakTarget::Env(_) => "Unset for this game".into(),
                                TweakTarget::Wrapper(_) => "Disabled from Global".into(),
                            },
                            "gsa-medium",
                        ),
                    };
                    let vis = !matches!(effective, EffectiveRowState::NotSet) || external.is_some();
                    (txt, cls, vis)
                }
            }
        };

        if show_pill {
            handle.state_pill.set_label(&state_text);
            set_tweak_tone_class(&handle.state_pill, state_cls);
            handle.state_pill.set_visible(true);
            handle.rec_chip.set_visible(false);
        } else if handle.flavor != RowFlavor::Vkd3dExtraFlags
            && let Some(adv) = advice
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
        let (tip_title, tip_desc) = match handle.flavor {
            RowFlavor::Vkd3dDescriptorHeap => (
                "VKD3D Descriptor Heap",
                "Controls VKD3D-Proton's descriptor_heap DX12 optimization (On = descriptor_heap, Off = no_descriptor_heap opt-out).",
            ),
            RowFlavor::Vkd3dExtraFlags => (
                "VKD3D-Proton Extra Flags",
                "Optional extra comma-separated VKD3D_CONFIG flags (dxr, upload_hvv, single_queue, etc.) combined with Descriptor Heap.",
            ),
            RowFlavor::Standard => (spec.title, spec.description),
        };
        let tooltip_markup = build_tweak_tooltip_markup(
            tip_title,
            spec.id,
            tip_desc,
            &state_text,
            external.map(|ext| (ctx.launcher.as_str(), ext.as_str())),
            advice.and_then(|a| a.recommended_value.as_deref()),
            spec.anti_cheat_caution,
            host_binary_missing,
        );
        handle.info.set_tooltip_markup(Some(&tooltip_markup));
        handle.detail_btn.set_tooltip_markup(Some(&tooltip_markup));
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
            let promote_val = match handle.flavor {
                RowFlavor::Vkd3dExtraFlags => {
                    let extra = vkd3d_extra_tokens_of(effective);
                    if extra.is_empty() {
                        None
                    } else {
                        let global_eff = self.compute_effective_with(
                            spec,
                            true,
                            &self.draft.borrow(),
                            self.saved_global.borrow().as_ref(),
                            None,
                        );
                        let mut merged = Vec::new();
                        match descriptor_heap_mode_of(&global_eff) {
                            DescriptorHeapMode::On => merged.push("descriptor_heap".to_owned()),
                            DescriptorHeapMode::Off => merged.push("no_descriptor_heap".to_owned()),
                            DescriptorHeapMode::Auto => {}
                        }
                        merged.extend(extra);
                        Some(merged.join(","))
                    }
                }
                RowFlavor::Vkd3dDescriptorHeap => {
                    let dh_token = match descriptor_heap_mode_of(effective) {
                        DescriptorHeapMode::On => Some("descriptor_heap"),
                        DescriptorHeapMode::Off => Some("no_descriptor_heap"),
                        DescriptorHeapMode::Auto => {
                            has_safe_default_on(spec).then_some(spec.default_on)
                        }
                    };
                    dh_token.map(|tok| {
                        let global_eff = self.compute_effective_with(
                            spec,
                            true,
                            &self.draft.borrow(),
                            self.saved_global.borrow().as_ref(),
                            None,
                        );
                        let mut merged = vec![tok.to_owned()];
                        merged.extend(vkd3d_extra_tokens_of(&global_eff));
                        merged.join(",")
                    })
                }
                RowFlavor::Standard => match effective {
                    EffectiveRowState::PerGameOverride(v) | EffectiveRowState::GlobalOnly(v) => {
                        Some(v.clone())
                    }
                    EffectiveRowState::NotSet | EffectiveRowState::PerGameUnset => {
                        has_safe_default_on(spec).then(|| spec.default_on.to_owned())
                    }
                },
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

    fn build_rows_for_spec(&self, spec: &'static TweakSpec) -> Vec<TweakRowHandle> {
        if spec.id == "VKD3D_CONFIG" {
            vec![
                self.build_tweak_row_with_flavor(spec, RowFlavor::Vkd3dDescriptorHeap),
                self.build_tweak_row_with_flavor(spec, RowFlavor::Vkd3dExtraFlags),
            ]
        } else {
            vec![self.build_tweak_row_with_flavor(spec, RowFlavor::Standard)]
        }
    }

    fn build_tweak_row_with_flavor(
        &self,
        spec: &'static TweakSpec,
        flavor: RowFlavor,
    ) -> TweakRowHandle {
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

        let (row_title, row_widget_name, detail_widget_name, cascade_widget_name, key_text) =
            match flavor {
                RowFlavor::Vkd3dDescriptorHeap => (
                    "VKD3D Descriptor Heap",
                    "gsa-tweak-VKD3D_CONFIG-descriptor-heap".to_owned(),
                    "gsa-tweak-detail-VKD3D_CONFIG-descriptor-heap".to_owned(),
                    "gsa-cascade-VKD3D_CONFIG-descriptor-heap".to_owned(),
                    "VKD3D_CONFIG (descriptor_heap)".to_owned(),
                ),
                RowFlavor::Vkd3dExtraFlags => (
                    "VKD3D-Proton Extra Flags",
                    format!("gsa-tweak-{}", spec.id),
                    format!("gsa-tweak-detail-{}", spec.id),
                    format!("gsa-cascade-{}", spec.id),
                    "VKD3D_CONFIG".to_owned(),
                ),
                RowFlavor::Standard => {
                    let kt = match (spec.target, spec.control) {
                        (
                            TweakTarget::Env(k),
                            TweakControl::Bool01 | TweakControl::BoolTrueFalse,
                        ) => {
                            format!("{k}={}", spec.default_on)
                        }
                        _ => spec.id.to_owned(),
                    };
                    (
                        spec.title,
                        format!("gsa-tweak-{}", spec.id),
                        format!("gsa-tweak-detail-{}", spec.id),
                        format!("gsa-cascade-{}", spec.id),
                        kt,
                    )
                }
            };

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_valign(gtk::Align::Center);
        row.add_css_class("gsa-tweak-row");
        row.set_widget_name(&row_widget_name);

        let info = gtk::Box::new(gtk::Orientation::Vertical, 1);
        info.set_hexpand(true);
        info.set_valign(gtk::Align::Center);

        let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        title_row.set_valign(gtk::Align::Center);
        let title_lbl = gtk::Label::builder()
            .label(row_title)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(0)
            .build();
        title_lbl.add_css_class("gsa-tweak-title");
        title_row.append(&title_lbl);

        if flavor != RowFlavor::Vkd3dExtraFlags
            && let Some(adv) = &advice
        {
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
            let (ctrl_w, sync_fn) = match flavor {
                RowFlavor::Vkd3dDescriptorHeap => {
                    self.build_vkd3d_descriptor_heap_control(spec, is_global_page)
                }
                RowFlavor::Vkd3dExtraFlags => match spec.control {
                    TweakControl::MultiToken(tokens) => {
                        self.build_multi_token_button(spec, tokens, is_global_page, true)
                    }
                    _ => self.build_control_widget(spec, is_global_page),
                },
                RowFlavor::Standard => self.build_control_widget(spec, is_global_page),
            };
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
        detail_btn.set_widget_name(&detail_widget_name);
        detail_btn.update_property(&[Property::Label(&format!("Details for {row_title}"))]);
        {
            let on_detail = self.on_detail.clone();
            let adv_opt = if flavor == RowFlavor::Vkd3dExtraFlags {
                None
            } else {
                advice.clone()
            };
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
                        title: row_title.into(),
                        category: spec.category.title().into(),
                        description: spec.description.into(),
                        effective_summary: eff_text_slot.borrow().clone(),
                        external_summary: ext_text.clone(),
                        grammar_hint: spec_grammar_description(spec),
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
            let (menu_w, refs) = self.build_cascade_menu(spec, &cascade_widget_name, row_title);
            ctrl_box.append(&menu_w);
            Some(refs)
        } else {
            None
        };

        row.append(&ctrl_box);

        let extra_terms = match flavor {
            RowFlavor::Vkd3dDescriptorHeap => "descriptor_heap no_descriptor_heap vkd3d heap",
            RowFlavor::Vkd3dExtraFlags => {
                "dxr dxr11 nodxr upload_hvv no_upload_hvv force_static_cbv single_queue extra flags"
            }
            RowFlavor::Standard => "",
        };
        let search_text = format!(
            "{} {} {} {} {}",
            spec.id,
            row_title,
            spec.description,
            spec.badges.join(" "),
            extra_terms
        )
        .to_ascii_lowercase();

        TweakRowHandle {
            spec,
            flavor,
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

    fn build_vkd3d_descriptor_heap_control(
        &self,
        spec: &'static TweakSpec,
        is_global_page: bool,
    ) -> RowControlPair {
        let group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        group.add_css_class("linked");
        group.add_css_class("gsa-mode-toggle");
        group.set_valign(gtk::Align::Center);
        group.set_widget_name("gsa-ctrl-vkd3d-descriptor-heap");

        let auto_btn = gtk::ToggleButton::with_label("Auto");
        auto_btn.set_widget_name("gsa-vkd3d-dh-auto");
        auto_btn.set_tooltip_text(Some(
            "Default VKD3D-Proton behavior (neither descriptor_heap nor no_descriptor_heap set)",
        ));
        auto_btn.update_property(&[Property::Label("VKD3D Descriptor Heap: Auto")]);

        let on_btn = gtk::ToggleButton::with_label("On");
        on_btn.set_group(Some(&auto_btn));
        on_btn.set_widget_name("gsa-vkd3d-dh-on");
        on_btn.set_tooltip_text(Some(
            "Enable descriptor_heap (faster DX12 descriptor handling on supported Vulkan drivers)",
        ));
        on_btn.update_property(&[Property::Label("VKD3D Descriptor Heap: On")]);

        let off_btn = gtk::ToggleButton::with_label("Off");
        off_btn.set_group(Some(&auto_btn));
        off_btn.set_widget_name("gsa-vkd3d-dh-off");
        off_btn.set_tooltip_text(Some(
            "Set no_descriptor_heap to opt out when a DX12 game crashes or loses features",
        ));
        off_btn.update_property(&[Property::Label("VKD3D Descriptor Heap: Off")]);

        group.append(&auto_btn);
        group.append(&on_btn);
        group.append(&off_btn);

        let wire_mode = |btn: &gtk::ToggleButton, target_mode: DescriptorHeapMode| {
            let v_w = self.weak();
            let sup = self.suppress_control_signal.clone();
            btn.connect_toggled(move |b| {
                if sup.get() || !b.is_active() {
                    return;
                }
                let Some(v) = v_w.upgrade() else { return };
                let eff = v.current_effective_for(spec);
                let mut tokens = vkd3d_extra_tokens_of(&eff);
                match target_mode {
                    DescriptorHeapMode::On => tokens.insert(0, "descriptor_heap".to_owned()),
                    DescriptorHeapMode::Off => tokens.insert(0, "no_descriptor_heap".to_owned()),
                    DescriptorHeapMode::Auto => {}
                }
                let res = if tokens.is_empty() {
                    let explicit_unset = !is_global_page && v.global_has_spec(spec);
                    v.apply_clear_or_unset(spec, is_global_page, explicit_unset)
                } else {
                    v.apply_set_value(spec, &tokens.join(","), is_global_page)
                };
                if let Err(err) = res {
                    v.error_label.set_label(&err);
                    v.error_label.set_visible(true);
                } else {
                    v.error_label.set_visible(false);
                }
                v.sync_in_place();
            });
        };
        wire_mode(&auto_btn, DescriptorHeapMode::Auto);
        wire_mode(&on_btn, DescriptorHeapMode::On);
        wire_mode(&off_btn, DescriptorHeapMode::Off);

        let auto_c = auto_btn;
        let on_c = on_btn;
        let off_c = off_btn;
        let sync: Rc<dyn Fn(&EffectiveRowState)> =
            Rc::new(move |eff| match descriptor_heap_mode_of(eff) {
                DescriptorHeapMode::Auto => auto_c.set_active(true),
                DescriptorHeapMode::On => on_c.set_active(true),
                DescriptorHeapMode::Off => off_c.set_active(true),
            });
        (group.upcast(), sync)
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
                let v_w = self.weak();
                let sup = self.suppress_control_signal.clone();
                sw.connect_state_set(move |_, active| {
                    if sup.get() {
                        return glib::Propagation::Proceed;
                    }
                    let Some(v) = v_w.upgrade() else {
                        return glib::Propagation::Proceed;
                    };
                    let explicit_unset = !is_global_page && v.global_has_spec(spec);
                    let res = v.apply_toggle(spec, active, is_global_page, explicit_unset);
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
                    sw_c.set_state(is_on);
                });
                (sw.upcast(), sync)
            }
            TweakControl::Enum(options) => {
                if spec.id == "WINE_CPU_TOPOLOGY" {
                    return self.build_validated_value_button(spec, is_global_page);
                }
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
                let v_w = self.weak();
                let sup = self.suppress_control_signal.clone();
                dropdown.connect_selected_notify(move |dd| {
                    if sup.get() {
                        return;
                    }
                    let Some(v) = v_w.upgrade() else { return };
                    let idx = dd.selected();
                    let explicit_unset = !is_global_page && v.global_has_spec(spec);
                    let res = if idx == 0 {
                        v.apply_clear_or_unset(spec, is_global_page, explicit_unset)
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
                self.build_multi_token_button(spec, tokens, is_global_page, false)
            }
            TweakControl::DxvkHud => self.build_dxvk_hud_button(spec, is_global_page),
            TweakControl::BoolOrVersionPin => {
                self.build_bool_or_version_pin_control(spec, is_global_page)
            }
            TweakControl::SizeWithUnit
            | TweakControl::IntRange { .. }
            | TweakControl::GpuSelector { .. }
            | TweakControl::Text { .. } => self.build_validated_value_button(spec, is_global_page),
        }
    }

    fn build_bool_or_version_pin_control(
        &self,
        spec: &'static TweakSpec,
        is_global_page: bool,
    ) -> RowControlPair {
        let group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        group.add_css_class("linked");
        group.add_css_class("gsa-mode-toggle");
        group.set_valign(gtk::Align::Center);
        group.set_widget_name(&format!("gsa-ctrl-{}", spec.id));

        let off_btn = gtk::ToggleButton::with_label("0");
        off_btn.set_widget_name(&format!("gsa-pin-{}-0", spec.id));
        off_btn.set_tooltip_text(Some(&format!("Disable ({}=0)", spec.id)));
        off_btn.update_property(&[Property::Label(&format!("{}: 0 (Disabled)", spec.title))]);

        let on_btn = gtk::ToggleButton::with_label("1");
        on_btn.set_widget_name(&format!("gsa-pin-{}-1", spec.id));
        on_btn.set_tooltip_text(Some(&format!("Enable ({}=1)", spec.id)));
        on_btn.update_property(&[Property::Label(&format!("{}: 1 (Enabled)", spec.title))]);

        let latest_btn = gtk::ToggleButton::with_label("Latest");
        latest_btn.set_widget_name(&format!("gsa-pin-{}-latest", spec.id));
        latest_btn.set_tooltip_text(Some(&format!(
            "Use latest available version ({}=latest)",
            spec.id
        )));
        latest_btn.update_property(&[Property::Label(&format!("{}: latest", spec.title))]);

        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(&format!("{} version pin", spec.id), "heading"));
        pop_box.append(&label(&spec_grammar_description(spec), "caption"));

        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some("e.g. 310.2.1 or v4.0.2"));
        entry.set_widget_name(&format!("gsa-entry-{}", spec.id));
        entry.update_property(&[Property::Label(&format!("{} version pin", spec.title))]);
        pop_box.append(&entry);

        let pop_err = label("", "error");
        pop_err.set_widget_name(&format!("gsa-error-{}", spec.id));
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
        let pin_btn = gtk::MenuButton::builder()
            .label("Pin…")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        pin_btn.set_widget_name(&format!("gsa-pin-{}-custom", spec.id));
        pin_btn.set_tooltip_text(Some(
            "Pin a specific version (e.g. 310.2.1, v4.0.2) or clear",
        ));
        pin_btn.update_property(&[Property::Label(&format!(
            "{}: custom version pin",
            spec.title
        ))]);

        group.append(&off_btn);
        group.append(&on_btn);
        group.append(&latest_btn);
        group.append(&pin_btn);

        let wire_toggle = |btn: &gtk::ToggleButton, val: &'static str| {
            let v_w = self.weak();
            let sup = self.suppress_control_signal.clone();
            btn.connect_toggled(move |b| {
                if sup.get() {
                    return;
                }
                let Some(v) = v_w.upgrade() else { return };
                let res = if b.is_active() {
                    v.apply_set_value(spec, val, is_global_page)
                } else {
                    let explicit_unset = !is_global_page && v.global_has_spec(spec);
                    v.apply_clear_or_unset(spec, is_global_page, explicit_unset)
                };
                v.record_stage_result(res);
                v.sync_in_place();
            });
        };
        wire_toggle(&off_btn, "0");
        wire_toggle(&on_btn, "1");
        wire_toggle(&latest_btn, "latest");

        {
            let err_w = pop_err.downgrade();
            entry.connect_changed(move |_| {
                if let Some(l) = err_w.upgrade() {
                    l.set_visible(false);
                }
            });
        }
        {
            let v_w = self.weak();
            let e_w = entry.downgrade();
            let err_w = pop_err.downgrade();
            let pop_w = popover.downgrade();
            stage_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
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
                        if let Some(l) = err_w.upgrade() {
                            l.set_visible(false);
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
            let v_w = self.weak();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
                let explicit_unset = !is_global_page && v.global_has_spec(spec);
                let res = v.apply_clear_or_unset(spec, is_global_page, explicit_unset);
                v.record_stage_result(res);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
        }

        let off_c = off_btn;
        let on_c = on_btn;
        let latest_c = latest_btn;
        let pin_c = pin_btn;
        let entry_c = entry;
        let err_c = pop_err;
        let sync: Rc<dyn Fn(&EffectiveRowState)> = Rc::new(move |eff| {
            let current_val = effective_value(eff);
            off_c.set_active(current_val == Some("0"));
            on_c.set_active(current_val == Some("1"));
            latest_c.set_active(current_val.is_some_and(|v| v.eq_ignore_ascii_case("latest")));

            let custom_pin = current_val
                .filter(|v| !matches!(*v, "0" | "1") && !v.eq_ignore_ascii_case("latest"));
            if let Some(pin) = custom_pin {
                let caption = if pin.chars().count() <= 12 {
                    pin.to_owned()
                } else {
                    format!("{}…", pin.chars().take(10).collect::<String>())
                };
                pin_c.set_label(&caption);
                pin_c.add_css_class("gsa-accent");
            } else {
                pin_c.set_label("Pin…");
                pin_c.remove_css_class("gsa-accent");
            }
            let next_text = current_val.unwrap_or("");
            if entry_c.text().as_str() != next_text {
                entry_c.set_text(next_text);
            }
            err_c.set_visible(false);
        });
        (group.upcast(), sync)
    }

    fn build_multi_token_button(
        &self,
        spec: &'static TweakSpec,
        tokens: &'static [&'static str],
        is_global_page: bool,
        exclude_descriptor_heap: bool,
    ) -> RowControlPair {
        let is_dxvk_config = spec.id == "DXVK_CONFIG";
        let supports_freeform = matches!(spec.id, "DXVK_CONFIG" | "MANGOHUD_CONFIG");
        let sep = if is_dxvk_config { ";" } else { "," };

        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        let pop_heading = if exclude_descriptor_heap {
            format!("Extra {} flags", spec.id)
        } else if supports_freeform {
            format!("{} options", spec.id)
        } else {
            format!("Allowed {} flags", spec.id)
        };
        pop_box.append(&label(&pop_heading, "heading"));

        let (entry_opt, err_opt) = if supports_freeform {
            pop_box.append(&label(&spec_grammar_description(spec), "caption"));
            let entry = gtk::Entry::new();
            entry.set_placeholder_text(Some(if is_dxvk_config {
                "e.g. dxgi.syncInterval=0;dxvk.maxFrameRate=120"
            } else {
                "e.g. fps_only,preset=2,font_size=24"
            }));
            entry.set_widget_name(&format!("gsa-entry-{}", spec.id));
            entry.update_property(&[Property::Label(spec.title)]);
            pop_box.append(&entry);
            pop_box.append(&label("Quick presets:", "caption"));

            let pop_err = label("", "error");
            pop_err.set_widget_name(&format!("gsa-error-{}", spec.id));
            pop_err.set_visible(false);
            (Some(entry), Some(pop_err))
        } else {
            (None, None)
        };

        let mut checks: Vec<(&'static str, gtk::CheckButton)> = Vec::new();
        let visible_tokens: Vec<&'static str> = tokens
            .iter()
            .copied()
            .filter(|tok| {
                !exclude_descriptor_heap
                    || !matches!(*tok, "descriptor_heap" | "no_descriptor_heap")
            })
            .collect();
        if visible_tokens.len() > 8 {
            let grid = gtk::Grid::builder()
                .column_spacing(10)
                .row_spacing(2)
                .build();
            for (idx, &tok) in visible_tokens.iter().enumerate() {
                let chk = gtk::CheckButton::with_label(tok);
                grid.attach(&chk, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
                checks.push((tok, chk));
            }
            pop_box.append(&grid);
        } else {
            for &tok in &visible_tokens {
                let chk = gtk::CheckButton::with_label(tok);
                pop_box.append(&chk);
                checks.push((tok, chk));
            }
        }

        if let Some(pop_err) = &err_opt {
            pop_box.append(pop_err);
        }

        let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let clear_btn = gtk::Button::with_label("Clear");
        let apply_btn = gtk::Button::with_label("Stage");
        apply_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        btn_row.append(&apply_btn);
        pop_box.append(&btn_row);

        let default_caption = if exclude_descriptor_heap {
            "Extra flags…"
        } else {
            "Flags…"
        };
        let popover = gtk::Popover::builder().child(&pop_box).build();
        let menu_btn = gtk::MenuButton::builder()
            .label(default_caption)
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.set_widget_name(&format!("gsa-ctrl-{}", spec.id));
        menu_btn.update_property(&[Property::Description(&format!(
            "{}: {}",
            spec.title, spec.description
        ))]);

        let checks_rc = Rc::new(checks);
        let syncing = Rc::new(Cell::new(false));
        if exclude_descriptor_heap {
            let mutex_guard = Rc::new(Cell::new(false));
            for &(tok, ref chk) in checks_rc.iter() {
                let conflicts: &'static [&'static str] = match tok {
                    "nodxr" => &["dxr", "dxr11"],
                    "dxr" | "dxr11" => &["nodxr"],
                    "upload_hvv" => &["no_upload_hvv"],
                    "no_upload_hvv" => &["upload_hvv"],
                    _ => &[],
                };
                if conflicts.is_empty() {
                    continue;
                }
                let all_chks = checks_rc.clone();
                let guard = mutex_guard.clone();
                chk.connect_toggled(move |c| {
                    if guard.get() || !c.is_active() {
                        return;
                    }
                    guard.set(true);
                    for (other_tok, other_chk) in all_chks.iter() {
                        if conflicts.contains(other_tok) && other_chk.is_active() {
                            other_chk.set_active(false);
                        }
                    }
                    guard.set(false);
                });
            }
        }
        if let (Some(entry), Some(pop_err)) = (&entry_opt, &err_opt) {
            for &(tok, ref chk) in checks_rc.iter() {
                let e_w = entry.downgrade();
                let err_w = pop_err.downgrade();
                let sync_flag = syncing.clone();
                let sup_ctrl = self.suppress_control_signal.clone();
                chk.connect_toggled(move |c| {
                    if sync_flag.get() || sup_ctrl.get() {
                        return;
                    }
                    let Some(e) = e_w.upgrade() else { return };
                    sync_flag.set(true);
                    let raw = e.text().to_string();
                    let mut current: Vec<String> = if is_dxvk_config {
                        raw.split([';', ','])
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                            .collect()
                    } else {
                        raw.split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                            .collect()
                    };
                    if c.is_active() {
                        if !current.iter().any(|t| t == tok) {
                            current.push(tok.to_owned());
                        }
                    } else {
                        current.retain(|t| t != tok);
                    }
                    e.set_text(&current.join(sep));
                    if let Some(l) = err_w.upgrade() {
                        l.set_visible(false);
                    }
                    sync_flag.set(false);
                });
            }
            {
                let chks = checks_rc.clone();
                let err_w = pop_err.downgrade();
                let sync_flag = syncing.clone();
                let sup_ctrl = self.suppress_control_signal.clone();
                entry.connect_changed(move |e| {
                    if sync_flag.get() || sup_ctrl.get() {
                        return;
                    }
                    sync_flag.set(true);
                    if let Some(l) = err_w.upgrade() {
                        l.set_visible(false);
                    }
                    let raw = e.text().to_string();
                    let active_tokens: Vec<&str> = if is_dxvk_config {
                        raw.split([';', ','])
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .collect()
                    } else {
                        raw.split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .collect()
                    };
                    for (tok, chk) in chks.iter() {
                        chk.set_active(active_tokens.contains(tok));
                    }
                    sync_flag.set(false);
                });
            }
            {
                let apply_w = apply_btn.downgrade();
                entry.connect_activate(move |_| {
                    if let Some(b) = apply_w.upgrade() {
                        b.emit_clicked();
                    }
                });
            }
        }
        {
            let v_w = self.weak();
            let pop_w = popover.downgrade();
            let chks = checks_rc.clone();
            let e_w = entry_opt.as_ref().map(gtk::prelude::ObjectExt::downgrade);
            let err_w = err_opt.as_ref().map(gtk::prelude::ObjectExt::downgrade);
            apply_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
                if let Some(e_weak) = &e_w {
                    let raw = e_weak
                        .upgrade()
                        .map(|e| e.text().to_string())
                        .unwrap_or_default();
                    match validate_control_value(spec, &raw) {
                        Ok(normalized) => {
                            if let Err(err) = v.apply_set_value(spec, &normalized, is_global_page) {
                                if let Some(l) = err_w.as_ref().and_then(glib::WeakRef::upgrade) {
                                    l.set_label(&err);
                                    l.set_visible(true);
                                }
                                return;
                            }
                            if let Some(l) = err_w.as_ref().and_then(glib::WeakRef::upgrade) {
                                l.set_visible(false);
                            }
                            if let Some(p) = pop_w.upgrade() {
                                p.popdown();
                            }
                            v.sync_in_place();
                        }
                        Err(err) => {
                            if let Some(l) = err_w.as_ref().and_then(glib::WeakRef::upgrade) {
                                l.set_label(&err);
                                l.set_visible(true);
                            }
                        }
                    }
                    return;
                }
                let mut picked: Vec<&str> = chks
                    .iter()
                    .filter(|(_, c)| c.is_active())
                    .map(|(t, _)| *t)
                    .collect();
                if exclude_descriptor_heap {
                    match descriptor_heap_mode_of(&v.current_effective_for(spec)) {
                        DescriptorHeapMode::On => picked.insert(0, "descriptor_heap"),
                        DescriptorHeapMode::Off => picked.insert(0, "no_descriptor_heap"),
                        DescriptorHeapMode::Auto => {}
                    }
                }
                let res = if picked.is_empty() {
                    let explicit_unset = !is_global_page && v.global_has_spec(spec);
                    v.apply_clear_or_unset(spec, is_global_page, explicit_unset)
                } else {
                    v.apply_set_value(spec, &picked.join(sep), is_global_page)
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
            let v_w = self.weak();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
                let res = if exclude_descriptor_heap {
                    match descriptor_heap_mode_of(&v.current_effective_for(spec)) {
                        DescriptorHeapMode::On => {
                            v.apply_set_value(spec, "descriptor_heap", is_global_page)
                        }
                        DescriptorHeapMode::Off => {
                            v.apply_set_value(spec, "no_descriptor_heap", is_global_page)
                        }
                        DescriptorHeapMode::Auto => {
                            let explicit_unset = !is_global_page && v.global_has_spec(spec);
                            v.apply_clear_or_unset(spec, is_global_page, explicit_unset)
                        }
                    }
                } else {
                    let explicit_unset = !is_global_page && v.global_has_spec(spec);
                    v.apply_clear_or_unset(spec, is_global_page, explicit_unset)
                };
                v.record_stage_result(res);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                v.sync_in_place();
            });
        }

        let mb_c = menu_btn.clone();
        let entry_c = entry_opt;
        let err_c = err_opt;
        let sync_flag = syncing;
        let sync: Rc<dyn Fn(&EffectiveRowState)> = Rc::new(move |eff| {
            let current_val = effective_value(eff);
            let active_tokens: Vec<&str> = current_val
                .map(|val| {
                    let parts: Box<dyn Iterator<Item = &str>> = if is_dxvk_config {
                        Box::new(val.split([';', ',']))
                    } else {
                        Box::new(val.split(','))
                    };
                    parts
                        .map(str::trim)
                        .filter(|s| {
                            !s.is_empty()
                                && (!exclude_descriptor_heap
                                    || !matches!(*s, "descriptor_heap" | "no_descriptor_heap"))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let caption = if active_tokens.is_empty() {
                default_caption.to_owned()
            } else {
                let joined = active_tokens.join(sep);
                if joined.chars().count() <= 14 {
                    joined
                } else {
                    format!("{} flags", active_tokens.len())
                }
            };
            mb_c.set_label(&caption);
            sync_flag.set(true);
            for (tok, chk) in checks_rc.iter() {
                chk.set_active(active_tokens.contains(tok));
            }
            if let Some(entry) = &entry_c {
                let next_text = current_val.unwrap_or("");
                if entry.text().as_str() != next_text {
                    entry.set_text(next_text);
                }
            }
            if let Some(err) = &err_c {
                err.set_visible(false);
            }
            sync_flag.set(false);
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
            let v_w = self.weak();
            let pop_w = popover.downgrade();
            b.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
                let res = v.apply_set_value(spec, val, is_global_page);
                v.record_stage_result(res);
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
            let v_w = self.weak();
            let pop_w = popover.downgrade();
            let chks = checks_rc.clone();
            stage_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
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
            let v_w = self.weak();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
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
        pop_box.append(&label(&spec_grammar_description(spec), "caption"));

        let gpus = self.ctx.borrow().gpus.clone();
        let placeholder: String = if has_safe_default_on(spec) {
            spec.default_on.to_owned()
        } else {
            match spec.control {
                TweakControl::GpuSelector { .. } => gpus
                    .first()
                    .map(|g| g.pci_id.clone())
                    .unwrap_or_else(|| "e.g. 1002:744c or 10de:2684".into()),
                TweakControl::Text { presets, .. } => presets
                    .first()
                    .map(|p| format!("e.g. {p}"))
                    .unwrap_or_else(|| "Enter value…".into()),
                _ => spec.default_on.to_owned(),
            }
        };
        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some(&placeholder));
        entry.set_widget_name(&format!("gsa-entry-{}", spec.id));
        entry.update_property(&[Property::Label(spec.title)]);
        pop_box.append(&entry);

        if let TweakControl::Enum(opts) = spec.control {
            if !opts.is_empty() {
                let flow = gtk::FlowBox::builder()
                    .selection_mode(gtk::SelectionMode::None)
                    .max_children_per_line(2)
                    .column_spacing(4)
                    .row_spacing(4)
                    .build();
                for &(val, lbl) in opts {
                    let pb = gtk::Button::with_label(lbl);
                    pb.set_tooltip_text(Some(val));
                    let e_w = entry.downgrade();
                    pb.connect_clicked(move |_| {
                        if let Some(e) = e_w.upgrade() {
                            e.set_text(val);
                        }
                    });
                    flow.insert(&pb, -1);
                }
                pop_box.append(&flow);
            }
        } else {
            let presets: &[&str] = match spec.control {
                TweakControl::BoolOrVersionPin => &["0", "1", "latest"],
                TweakControl::SizeWithUnit => &["4G", "8G", "12G", "20G"],
                TweakControl::IntRange { presets, .. } => presets,
                TweakControl::Text { presets, .. } => presets,
                TweakControl::GpuSelector {
                    allow_list: true, ..
                } => &["list"],
                TweakControl::GpuSelector {
                    allow_index: true, ..
                } => &["0", "1", "1!"],
                _ => &[],
            };
            if !presets.is_empty() {
                let max_cols = if presets.iter().any(|p| p.len() > 14) {
                    2
                } else {
                    4
                };
                let flow = gtk::FlowBox::builder()
                    .selection_mode(gtk::SelectionMode::None)
                    .max_children_per_line(max_cols)
                    .column_spacing(4)
                    .row_spacing(4)
                    .build();
                for &p in presets {
                    let pb = gtk::Button::with_label(p);
                    let e_w = entry.downgrade();
                    pb.connect_clicked(move |_| {
                        if let Some(e) = e_w.upgrade() {
                            e.set_text(p);
                        }
                    });
                    flow.insert(&pb, -1);
                }
                pop_box.append(&flow);
            }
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
        pop_err.set_widget_name(&format!("gsa-error-{}", spec.id));
        pop_err.set_visible(false);
        pop_box.append(&pop_err);
        {
            let err_w = pop_err.downgrade();
            entry.connect_changed(move |_| {
                if let Some(l) = err_w.upgrade() {
                    l.set_visible(false);
                }
            });
        }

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
            let v_w = self.weak();
            let e_w = entry.downgrade();
            let err_w = pop_err.downgrade();
            let pop_w = popover.downgrade();
            stage_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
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
            let v_w = self.weak();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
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

    fn build_cascade_menu(
        &self,
        spec: &'static TweakSpec,
        widget_name: &str,
        row_title: &str,
    ) -> (gtk::Widget, CascadeMenuRefs) {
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
            let v_w = self.weak();
            let pop_w = popover.downgrade();
            revert_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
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
            let v_w = self.weak();
            let pop_w = popover.downgrade();
            unset_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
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
            let v_w = self.weak();
            let pop_w = popover.downgrade();
            let val_slot = global_val.clone();
            global_btn.connect_clicked(move |_| {
                let Some(v) = v_w.upgrade() else { return };
                let val = val_slot.borrow().clone();
                if !val.is_empty() && val != "0000:0000" {
                    let res = v.apply_set_value(spec, &val, true);
                    v.record_stage_result(res);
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
        menu.set_widget_name(widget_name);
        menu.update_property(&[Property::Label(&format!(
            "Inheritance options for {row_title}"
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
        let preview_g = draft.preview_global(saved_g.as_ref());
        match spec.target {
            TweakTarget::Env(key) => {
                let normalized = validate_control_value(spec, value)?;
                if to_global {
                    draft.stage_global_env(saved_g.as_ref(), key, StagedEnvAction::Set(normalized))
                } else if preview_g.enabled && preview_g.env.get(key) == Some(&normalized) {
                    draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Clear)
                } else {
                    draft.stage_game_env(saved_p.as_ref(), key, StagedEnvAction::Set(normalized))
                }
            }
            TweakTarget::Wrapper(w) => {
                if to_global {
                    draft.stage_global_wrapper(saved_g.as_ref(), w, StagedWrapperAction::Enable);
                } else if preview_g.enabled && preview_g.wrappers.contains(&w) {
                    draft.stage_game_wrapper(saved_p.as_ref(), w, StagedWrapperAction::Clear);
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

#[allow(clippy::too_many_arguments)]
fn build_tweak_tooltip_markup(
    title: &str,
    id: &str,
    description: &str,
    state_text: &str,
    external: Option<(&str, &str)>,
    recommended: Option<&str>,
    anti_cheat_caution: bool,
    host_binary_missing: bool,
) -> String {
    let mut sections = vec![
        format!(
            "<b>{}</b>  <tt><span alpha=\"65%\">{}</span></tt>",
            glib::markup_escape_text(title),
            glib::markup_escape_text(id),
        ),
        glib::markup_escape_text(description).to_string(),
    ];

    let mut meta_lines = vec![format!(
        "<span alpha=\"65%\">Current:</span>  <b>{}</b>",
        glib::markup_escape_text(state_text),
    )];
    if let Some((launcher, ext)) = external {
        meta_lines.push(format!(
            "<span alpha=\"65%\">Detected in {}:</span>  <tt>{}</tt>",
            glib::markup_escape_text(launcher),
            glib::markup_escape_text(ext),
        ));
    }
    if let Some(rec) = recommended {
        meta_lines.push(format!(
            "<span alpha=\"65%\">Recommended:</span>  <tt><b>{}</b></tt>",
            glib::markup_escape_text(rec),
        ));
    }
    sections.push(meta_lines.join("\n"));

    let mut warnings = Vec::new();
    if anti_cheat_caution {
        warnings.push("<b>Caution:</b> Anti-cheat games may reject this flag.".to_owned());
    }
    if host_binary_missing {
        warnings.push(format!(
            "<b>Missing binary:</b> <tt>{}</tt> was not found on PATH; gsa-run will skip it.",
            glib::markup_escape_text(id),
        ));
    }
    if !warnings.is_empty() {
        sections.push(warnings.join("\n"));
    }

    sections.push(
        "<span size=\"small\" alpha=\"60%\">Click ? for allowed values, full details &amp; inheritance rules</span>"
            .to_owned(),
    );
    sections.join("\n\n")
}

fn spec_grammar_description(spec: &TweakSpec) -> String {
    match spec.id {
        "DXVK_CONFIG" => {
            "Semicolon-separated DXVK key=value overrides (e.g. dxgi.syncInterval=0;dxvk.maxFrameRate=120)."
                .into()
        }
        "MANGOHUD_CONFIG" => {
            "Comma-separated MangoHud flags or key=value options (e.g. fps_only,preset=2,font_size=24)."
                .into()
        }
        "WINE_CPU_TOPOLOGY" => {
            "Logical CPU mask as <count>:<cpu_list> (e.g. 8:0-7 or 8:0,1,2,3,4,5,6,7).".into()
        }
        _ => grammar_description(spec.control),
    }
}

fn grammar_description(control: TweakControl) -> String {
    match control {
        TweakControl::Bool01 => "Boolean toggle: 1 (enabled) or 0 (disabled).".into(),
        TweakControl::BoolTrueFalse => "Boolean toggle: true or false.".into(),
        TweakControl::BoolOrVersionPin => {
            "Toggle (1 or 0) or version pin (latest, 310.2.1, v4.0.2).".into()
        }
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
        TweakControl::Text { grammar_hint, .. } => (*grammar_hint).to_owned(),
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

#[derive(Clone, Debug)]
pub(super) struct AggregatedGlobalItem {
    pub item: ProfileItem,
    pub game_count: usize,
    pub priority: FindingPriority,
    pub headline: String,
    pub reason: String,
}

#[derive(Clone, Default)]
pub(super) struct GlobalAdviceSummary {
    pub assessed_games: usize,
    pub total_games: usize,
    pub items: Vec<AggregatedGlobalItem>,
    pub advice_by_id: BTreeMap<String, AdviceOverlay>,
}

const fn priority_rank(priority: FindingPriority) -> u8 {
    match priority {
        FindingPriority::High => 3,
        FindingPriority::Medium => 2,
        FindingPriority::Low => 1,
        FindingPriority::None => 0,
    }
}

impl GlobalAdviceSummary {
    /// Returns aggregated global recommendations that are not yet satisfied by `saved_global`.
    pub fn unapplied_items<'a>(
        &'a self,
        saved_global: Option<&GsaLaunchProfile>,
    ) -> Vec<&'a AggregatedGlobalItem> {
        self.items
            .iter()
            .filter(|agg| !is_global_item_satisfied(&agg.item, saved_global))
            .collect()
    }
}

pub(super) fn is_global_item_satisfied(
    item: &ProfileItem,
    saved_global: Option<&GsaLaunchProfile>,
) -> bool {
    let Some(global) = saved_global else {
        return matches!(item.action, ProfileAction::Disable) && item.value.is_none();
    };
    let Some(spec) = tweak_catalog::find_spec(&item.name) else {
        return false;
    };
    let env_matches = |key: &str, val: &str| -> bool {
        if key == "VKD3D_CONFIG" {
            let saved_tokens = parse_csv_tokens(global.env.get(key).map(String::as_str));
            let expected_tokens = parse_csv_tokens(Some(val));
            let has_all_expected = expected_tokens
                .iter()
                .all(|exp| saved_tokens.iter().any(|t| t == exp));
            let has_disallowed_dh = saved_tokens.iter().any(|t| {
                (t == "descriptor_heap" || t == "no_descriptor_heap")
                    && !expected_tokens.iter().any(|exp| exp == t)
            });
            has_all_expected && !has_disallowed_dh
        } else {
            global.env.get(key).is_some_and(|v| v == val)
        }
    };
    match (spec.target, item.action) {
        (TweakTarget::Env(key), ProfileAction::Enable | ProfileAction::Keep) => {
            let expected = item
                .value
                .as_deref()
                .or_else(|| has_safe_default_on(spec).then_some(spec.default_on));
            match expected {
                Some(val) => env_matches(key, val),
                None => global.env.contains_key(key),
            }
        }
        (TweakTarget::Wrapper(w), ProfileAction::Enable | ProfileAction::Keep) => {
            global.wrappers.contains(&w)
        }
        (TweakTarget::Env(key), ProfileAction::Disable) => {
            if let Some(val) = item.value.as_deref() {
                env_matches(key, val)
            } else {
                !global.env.contains_key(key)
            }
        }
        (TweakTarget::Wrapper(w), ProfileAction::Disable) => !global.wrappers.contains(&w),
    }
}

/// True when `item` is satisfied in `saved_global` AND not shadowed by an active per-game
/// override (`unset`, `disable_wrappers`, or a conflicting per-game value).
pub(super) fn is_global_item_effective_for_game(
    item: &ProfileItem,
    saved_global: Option<&GsaLaunchProfile>,
    saved_game: Option<&GsaLaunchProfile>,
) -> bool {
    if !is_global_item_satisfied(item, saved_global) {
        return false;
    }
    let Some(game) = saved_game.filter(|p| p.enabled) else {
        return true;
    };
    let Some(spec) = tweak_catalog::find_spec(&item.name) else {
        return false;
    };
    let effective = gsa_launch::launch_profile::resolve(saved_global, Some(game));
    let env_matches = |key: &str, val: &str| -> bool {
        if key == "VKD3D_CONFIG" {
            let eff_tokens = parse_csv_tokens(effective.env.get(key).map(|e| e.value.as_str()));
            let expected_tokens = parse_csv_tokens(Some(val));
            let has_all_expected = expected_tokens
                .iter()
                .all(|exp| eff_tokens.iter().any(|t| t == exp));
            let has_disallowed_dh = eff_tokens.iter().any(|t| {
                (t == "descriptor_heap" || t == "no_descriptor_heap")
                    && !expected_tokens.iter().any(|exp| exp == t)
            });
            has_all_expected && !has_disallowed_dh
        } else {
            effective.env.get(key).is_some_and(|e| e.value == val)
        }
    };
    match (spec.target, item.action) {
        (TweakTarget::Env(key), ProfileAction::Enable | ProfileAction::Keep) => {
            let expected = item
                .value
                .as_deref()
                .or_else(|| has_safe_default_on(spec).then_some(spec.default_on));
            match expected {
                Some(val) => env_matches(key, val),
                None => effective.env.contains_key(key),
            }
        }
        (TweakTarget::Wrapper(w), ProfileAction::Enable | ProfileAction::Keep) => {
            effective.wrappers.iter().any(|rw| rw.wrapper == w)
        }
        (TweakTarget::Env(key), ProfileAction::Disable) => {
            if let Some(val) = item.value.as_deref() {
                env_matches(key, val)
            } else {
                !effective.env.contains_key(key) && !effective.custom_env.contains_key(key)
            }
        }
        (TweakTarget::Wrapper(w), ProfileAction::Disable) => {
            !effective.wrappers.iter().any(|rw| rw.wrapper == w)
        }
    }
}

/// Aggregate `GlobalDefault` recommendations across all finalized game reports in the session
/// (strictly read-only; zero extra probing).
pub(super) fn aggregate_global_recommendations<'a>(
    reports: impl IntoIterator<Item = &'a gsa_workspace::ReportView>,
    total_games: usize,
    ignored: &gsa_workspace::ignored_rules::IgnoredRules,
) -> GlobalAdviceSummary {
    let mut assessed_games = 0usize;
    let mut by_name: BTreeMap<String, AggregatedGlobalItem> = BTreeMap::new();
    let mut advice_by_id: BTreeMap<String, AdviceOverlay> = BTreeMap::new();

    for report in reports {
        if !report.finalizable() {
            continue;
        }
        assessed_games += 1;
        let Some(launch) = &report.suggested_launch else {
            continue;
        };
        let mut seen_in_report = std::collections::BTreeSet::new();
        for item in &launch.profile_items {
            if item.scope != ProfileScopeAdvice::GlobalDefault
                || !matches!(item.action, ProfileAction::Enable | ProfileAction::Disable)
            {
                continue;
            }
            if ignored.is_ignored_globally(
                &gsa_workspace::ignored_rules::rule_key_for_profile_item_name(&item.name),
            ) {
                continue;
            }
            if tweak_catalog::find_spec(&item.name).is_none() {
                continue;
            }
            if !seen_in_report.insert(item.name.clone()) {
                continue;
            }
            let matching_setting = report
                .settings
                .iter()
                .find(|s| s.control.as_ref().is_some_and(|c| c.name == item.name));
            let priority = matching_setting.map_or(FindingPriority::Medium, |s| s.priority);
            let headline = matching_setting
                .map(|s| s.headline(false).to_owned())
                .or_else(|| tweak_catalog::find_spec(&item.name).map(|s| s.title.to_owned()))
                .unwrap_or_else(|| item.name.clone());
            let reason = matching_setting
                .and_then(|s| s.change(false).map(|c| c.reason.clone()))
                .unwrap_or_else(|| item.scope_reason.to_owned());

            by_name
                .entry(item.name.clone())
                .and_modify(|existing| {
                    existing.game_count += 1;
                    if priority_rank(priority) > priority_rank(existing.priority) {
                        existing.priority = priority;
                    }
                    if existing.item.value.is_none() && item.value.is_some() {
                        existing.item.value = item.value.clone();
                    }
                })
                .or_insert_with(|| AggregatedGlobalItem {
                    item: item.clone(),
                    game_count: 1,
                    priority,
                    headline,
                    reason,
                });

            let rec_val = item.value.clone().or_else(|| {
                matching_setting
                    .and_then(|s| s.reviewed_change())
                    .and_then(|c| c.set_value.clone())
            });
            advice_by_id
                .entry(item.name.clone())
                .and_modify(|ov| {
                    if priority_rank(priority) > priority_rank(ov.priority) {
                        ov.priority = priority;
                    }
                    if ov.recommended_value.is_none() && rec_val.is_some() {
                        ov.recommended_value = rec_val.clone();
                    }
                })
                .or_insert_with(|| AdviceOverlay {
                    priority,
                    state: matching_setting.map_or(FindingState::Change, |s| s.state),
                    recommended_value: rec_val,
                    setting: matching_setting.cloned().map(Box::new),
                });
        }
    }

    let mut items: Vec<AggregatedGlobalItem> = by_name.into_values().collect();
    items.sort_by(|a, b| {
        priority_rank(b.priority)
            .cmp(&priority_rank(a.priority))
            .then_with(|| b.game_count.cmp(&a.game_count))
            .then_with(|| a.item.name.cmp(&b.item.name))
    });

    GlobalAdviceSummary {
        assessed_games,
        total_games,
        items,
        advice_by_id,
    }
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
            until(|| {
                let mapped = window
                    .visible_dialog()
                    .is_some_and(|d| d.widget_name() == "gsa-staged-apply-dialog" && d.is_mapped());
                mapped
                    && descendants(&window)
                        .into_iter()
                        .find(|w| w.widget_name() == "gsa-staged-confirm")
                        .is_some_and(|w| w.is_sensitive())
            });
            settle();

            // Confirm staged Review & Apply dialog -> enables Lutris gsa-run + writes profile
            let staged_confirm = descendants(&window)
                .into_iter()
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
            // After launcher enablement, gsa_wrapper_active flipped to true -> button reverts to "Apply Changes"
            assert_eq!(apply_btn.label().as_deref(), Some("Apply Changes"));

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
            global.env.insert("VKD3D_CONFIG".into(), "dxr".into());
            global.env.insert("DXVK_HUD".into(), "fps".into());
            global
                .env
                .insert("MESA_SHADER_CACHE_MAX_SIZE".into(), "12G".into());
            global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
            store.save_global(&global).unwrap();

            let mut per_game = GsaLaunchProfile::new_empty();
            per_game
                .env
                .insert("MANGOHUD_FPS_LIMIT".into(), "120".into());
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
                let clear = descendants(&pop)
                    .into_iter()
                    .filter_map(|w| w.downcast::<gtk::Button>().ok())
                    .find(|b| b.label().as_deref() == Some("Clear"))
                    .expect("Clear button in popover");
                clear.emit_clicked();
                settle();
                assert_eq!(
                    view.current_effective_for(tweak_catalog::find_spec(id).unwrap()),
                    EffectiveRowState::PerGameUnset,
                    "Clear on inherited Global {id} must stage PerGameUnset"
                );
            }

            // 2b. Dedicated VKD3D Descriptor Heap 3-way control (Auto | On | Off) stages cleanly,
            // marks the row with .gsa-tweak-staged, and preserves extra VKD3D_CONFIG flags.
            let vkd3d_spec = tweak_catalog::find_spec("VKD3D_CONFIG").unwrap();
            let dh_row = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-tweak-VKD3D_CONFIG-descriptor-heap")
                .expect("descriptor heap row");
            let dh_on = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-vkd3d-dh-on")
                .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
                .expect("descriptor heap On button");
            let dh_off = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-vkd3d-dh-off")
                .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
                .expect("descriptor heap Off button");
            dh_on.set_active(true);
            settle();
            assert!(dh_row.has_css_class("gsa-tweak-staged"));
            assert_eq!(
                view.current_effective_for(vkd3d_spec),
                EffectiveRowState::PerGameOverride("descriptor_heap".into())
            );
            dh_off.set_active(true);
            settle();
            assert_eq!(
                view.current_effective_for(vkd3d_spec),
                EffectiveRowState::PerGameOverride("no_descriptor_heap".into())
            );

            // 3. "Set globally" preserves per-game value (MANGOHUD_FPS_LIMIT=120, not default_on=60).
            let cascade_fps = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-cascade-MANGOHUD_FPS_LIMIT")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .unwrap();
            let pop_fps = cascade_fps.popover().unwrap();
            let global_labels = all_labels(&pop_fps);
            assert!(
                global_labels
                    .iter()
                    .any(|l| l == "Set globally (MANGOHUD_FPS_LIMIT=120)"),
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
            let stage_btn = descendants(&pop)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Stage"))
                .expect("Stage button in popover");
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

    #[test]
    fn global_recommendations_aggregate_disable_respect_ignored_and_check_applied() {
        use gsa_collect::collection::{
            ChainStatus, Gpu, HostCapabilities, Method, Observation, Wrapper, graphics_config,
            pacing::Selection,
        };
        use gsa_core::model::{FactKind, GpuVendor};
        use gsa_launch::launch_profile::GsaLaunchProfile;
        use gsa_workspace::ReportView;

        let mut report = crate::desktop::tests::rich_steam_report();
        report.launch.chain.status = ChainStatus::Supported;
        report.launch.chain.wrappers = vec![Wrapper::GsaRun];
        report.evidence.observations.push(Observation {
            source: "gsa.global".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        report.system.gpus = vec![Gpu {
            vendor: GpuVendor::Nvidia,
            pci_device: "2684".into(),
            name: None,
            driver: Some("nvidia".into()),
            driver_version: Some("570.124".into()),
        }];
        report.system.host_capabilities = Some(HostCapabilities {
            ntsync_device: true,
            ..Default::default()
        });
        graphics_config::record(
            &mut report.configuration.graphics,
            "MESA_SHADER_CACHE_MAX_SIZE",
            "12G",
            "gsa.global",
            Selection::Configured,
        );
        report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());

        let view = ReportView::project(report, gsa_workspace::AttemptToken(1)).unwrap();
        let empty_ignored = gsa_workspace::ignored_rules::IgnoredRules::default();
        let summary = aggregate_global_recommendations([&view], 1, &empty_ignored);
        assert!(
            summary
                .items
                .iter()
                .any(|a| a.item.name == "MESA_SHADER_CACHE_MAX_SIZE"
                    && a.item.action == ProfileAction::Disable),
            "expected global Disable recommendation for MESA_SHADER_CACHE_MAX_SIZE, got: {:?}",
            summary
                .items
                .iter()
                .map(|a| (&a.item.name, a.item.action))
                .collect::<Vec<_>>()
        );

        let mut global_with_mesa = GsaLaunchProfile::default();
        global_with_mesa
            .env
            .insert("MESA_SHADER_CACHE_MAX_SIZE".into(), "12G".into());
        assert!(
            summary
                .unapplied_items(Some(&global_with_mesa))
                .iter()
                .any(|a| a.item.name == "MESA_SHADER_CACHE_MAX_SIZE"),
            "should be unapplied while still present in global.json"
        );
        assert!(
            !summary
                .unapplied_items(Some(&GsaLaunchProfile::default()))
                .iter()
                .any(|a| a.item.name == "MESA_SHADER_CACHE_MAX_SIZE"),
            "should be considered applied once removed from global.json"
        );
        assert!(
            !summary
                .unapplied_items(None)
                .iter()
                .any(|a| a.item.name == "MESA_SHADER_CACHE_MAX_SIZE"),
            "should be considered applied when no global.json exists"
        );

        let mut ignored = gsa_workspace::ignored_rules::IgnoredRules::default();
        ignored.ignore_global("env:MESA_SHADER_CACHE_MAX_SIZE");
        let filtered = aggregate_global_recommendations([&view], 1, &ignored);
        assert!(
            !filtered
                .items
                .iter()
                .any(|a| a.item.name == "MESA_SHADER_CACHE_MAX_SIZE"),
            "globally ignored rule must be excluded from global recommendations"
        );
    }

    #[test]
    fn is_global_item_satisfied_handles_disable_with_some_value_and_vkd3d_tokens() {
        let disable_vkd3d_keep_dxr = ProfileItem {
            name: "VKD3D_CONFIG".into(),
            value: Some("dxr".into()),
            action: ProfileAction::Disable,
            scope: ProfileScopeAdvice::GlobalDefault,
            scope_reason: "",
        };
        let disable_clear_only = ProfileItem {
            name: "MESA_SHADER_CACHE_MAX_SIZE".into(),
            value: None,
            action: ProfileAction::Disable,
            scope: ProfileScopeAdvice::GlobalDefault,
            scope_reason: "",
        };
        let disable_zero = ProfileItem {
            name: "PROTON_USE_NTSYNC".into(),
            value: Some("0".into()),
            action: ProfileAction::Disable,
            scope: ProfileScopeAdvice::GlobalDefault,
            scope_reason: "",
        };

        // When saved_global is None: only value == None Disable is satisfied.
        assert!(!is_global_item_satisfied(&disable_vkd3d_keep_dxr, None));
        assert!(!is_global_item_satisfied(&disable_zero, None));
        assert!(is_global_item_satisfied(&disable_clear_only, None));

        let mut profile = GsaLaunchProfile::new_empty();
        profile
            .env
            .insert("VKD3D_CONFIG".into(), "descriptor_heap,dxr".into());
        assert!(!is_global_item_satisfied(
            &disable_vkd3d_keep_dxr,
            Some(&profile)
        ));

        profile
            .env
            .insert("VKD3D_CONFIG".into(), "dxr,force_static_cbv".into());
        assert!(is_global_item_satisfied(
            &disable_vkd3d_keep_dxr,
            Some(&profile)
        ));

        profile.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
        assert!(!is_global_item_satisfied(&disable_zero, Some(&profile)));
        profile.env.insert("PROTON_USE_NTSYNC".into(), "0".into());
        assert!(is_global_item_satisfied(&disable_zero, Some(&profile)));
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn stage_recommended_disable_with_some_value_stages_set_and_preserves_vkd3d_extra_tokens() {
        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let mut global = GsaLaunchProfile::new_empty();
            global.env.insert(
                "VKD3D_CONFIG".into(),
                "descriptor_heap,force_static_cbv".into(),
            );
            global
                .env
                .insert("MESA_SHADER_CACHE_MAX_SIZE".into(), "12G".into());
            store.save_global(&global).unwrap();

            let view = TweaksView::new(
                Some(store),
                TweaksContext {
                    is_global_page: true,
                    initial_filter: CatalogFilter::All,
                    ..Default::default()
                },
                |_| {},
                |_| {},
            );

            // Disable with Some("dxr") on VKD3D_CONFIG -> stages Set("dxr,force_static_cbv")
            // without emitting Clear and without re-adding descriptor_heap.
            let staged = view.stage_recommended(&[
                ProfileItem {
                    name: "VKD3D_CONFIG".into(),
                    value: Some("dxr".into()),
                    action: ProfileAction::Disable,
                    scope: ProfileScopeAdvice::GlobalDefault,
                    scope_reason: "",
                },
                ProfileItem {
                    name: "MESA_SHADER_CACHE_MAX_SIZE".into(),
                    value: None,
                    action: ProfileAction::Disable,
                    scope: ProfileScopeAdvice::GlobalDefault,
                    scope_reason: "",
                },
            ]);
            assert_eq!(staged, 2);

            let draft = view.draft.borrow();
            assert_eq!(
                draft.global_env.get("VKD3D_CONFIG"),
                Some(&StagedEnvAction::Set("dxr,force_static_cbv".into()))
            );
            assert_eq!(
                draft.global_env.get("MESA_SHADER_CACHE_MAX_SIZE"),
                Some(&StagedEnvAction::Clear)
            );
            drop(draft);

            // Per-game Disable with Some("0") stages Set("0"), while value: None stages Unset.
            let game_view = TweaksView::new_with_profiles(
                None,
                TweaksContext {
                    is_global_page: false,
                    initial_filter: CatalogFilter::All,
                    launcher: "Steam".into(),
                    game_key: Some("steam-native-100-0123456789ab".into()),
                    ..Default::default()
                },
                Some((Some(global), None)),
                |_| {},
                |_| {},
            );
            let game_staged = game_view.stage_recommended(&[
                ProfileItem {
                    name: "PROTON_USE_NTSYNC".into(),
                    value: Some("0".into()),
                    action: ProfileAction::Disable,
                    scope: ProfileScopeAdvice::PerGameOnly,
                    scope_reason: "",
                },
                ProfileItem {
                    name: "MESA_SHADER_CACHE_MAX_SIZE".into(),
                    value: None,
                    action: ProfileAction::Disable,
                    scope: ProfileScopeAdvice::PerGameOnly,
                    scope_reason: "",
                },
            ]);
            assert_eq!(game_staged, 2);
            let gdraft = game_view.draft.borrow();
            assert_eq!(
                gdraft.game_env.get("PROTON_USE_NTSYNC"),
                Some(&StagedEnvAction::Set("0".into()))
            );
            assert_eq!(
                gdraft.game_env.get("MESA_SHADER_CACHE_MAX_SIZE"),
                Some(&StagedEnvAction::Unset)
            );
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn undo_fires_on_saved_after_original_tweaks_view_is_dropped() {
        use crate::desktop::tests::{descendants, on_gtk_thread, settle, until};
        use gsa_actions::launcher_setup::LauncherTarget;

        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let game_yaml = tmp.path().join("lutris_game.yml");
            std::fs::write(&game_yaml, "slug: undo-drop\ngame:\n  exe: /bin/true\n").unwrap();
            let game_id = "lutris-native-undo-drop";

            let overlay = adw::ToastOverlay::new();
            let host_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
            overlay.set_child(Some(&host_box));

            let window = adw::Window::builder()
                .default_width(800)
                .default_height(650)
                .content(&overlay)
                .build();
            window.add_css_class("gsa-workspace");
            window.present();
            until(|| window.is_mapped());
            settle();

            let outcomes: Rc<RefCell<Vec<apply_profile_dialog::ApplyDialogOutcome>>> =
                Rc::new(RefCell::new(Vec::new()));
            let view_slot: Rc<RefCell<Option<TweaksView>>> = Rc::new(RefCell::new(None));

            let outcomes_cb = outcomes.clone();
            let host_cb = host_box.clone();
            let slot_cb = view_slot.clone();
            let view = TweaksView::new_with_profiles(
                Some(store.clone()),
                TweaksContext {
                    is_global_page: false,
                    initial_filter: CatalogFilter::All,
                    launcher: "Lutris".into(),
                    game_title: Some("Undo Drop".into()),
                    game_key: Some(game_id.into()),
                    launcher_target: Some(LauncherTarget::Lutris {
                        game_yaml,
                        system_yaml: tmp.path().join("system.yml"),
                    }),
                    gsa_wrapper_active: false,
                    ..Default::default()
                },
                Some((None, None)),
                |_| {},
                move |outcome| {
                    outcomes_cb.borrow_mut().push(outcome);
                    // Simulate reassessment dropping the old TweaksView on initial apply.
                    if slot_cb.borrow().is_some() {
                        crate::desktop::clear(&host_cb);
                        *slot_cb.borrow_mut() = None;
                    }
                },
            );
            host_box.append(&view.root);
            host_box.append(&view.pending_bar);
            let weak_check = view.weak();
            *view_slot.borrow_mut() = Some(view);
            settle();

            // Stage a tweak and click Apply -> Review & Apply dialog -> Confirm.
            let staged = view_slot
                .borrow()
                .as_ref()
                .expect("TweaksView alive")
                .stage_recommended(&[ProfileItem {
                    name: "PROTON_USE_NTSYNC".into(),
                    value: Some("1".into()),
                    action: ProfileAction::Enable,
                    scope: ProfileScopeAdvice::PerGameOnly,
                    scope_reason: "",
                }]);
            assert_eq!(staged, 1);

            let apply_btn = descendants(&host_box)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-pending-review-apply")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("pending Apply button");
            apply_btn.emit_clicked();
            until(|| {
                let mapped = window
                    .visible_dialog()
                    .is_some_and(|d| d.widget_name() == "gsa-staged-apply-dialog" && d.is_mapped());
                mapped
                    && descendants(&window)
                        .into_iter()
                        .find(|w| w.widget_name() == "gsa-staged-confirm")
                        .is_some_and(|w| w.is_sensitive())
            });
            settle();

            let confirm_btn = descendants(&window)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-staged-confirm")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("staged confirm");
            confirm_btn.emit_clicked();
            until(|| outcomes.borrow().len() == 1 && weak_check.upgrade().is_none());
            settle();

            assert!(outcomes.borrow()[0].profile.is_some());
            assert!(outcomes.borrow()[0].launcher.is_some());
            assert!(store.load_game(game_id).unwrap().is_some());
            assert!(weak_check.upgrade().is_none());

            // Click Undo after original TweaksView has been dropped -> on_saved still fires.
            let undo_btn = descendants(&overlay)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Undo"))
                .expect("Undo button inside ToastOverlay");
            undo_btn.emit_clicked();
            until(|| outcomes.borrow().len() == 2);
            settle();

            assert!(outcomes.borrow()[1].launcher_reverted);
            assert!(store.load_game(game_id).unwrap().is_none());

            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "requires GTK display (run under xvfb-run)"]
    fn inherited_global_switch_toggles_cleanly_off_on_off_and_syncs_state() {
        on_gtk_thread(|| {
            let mut global = GsaLaunchProfile::default();
            global.wrappers.push(GsaWrapper::GamePerformance);
            global.env.insert("PROTON_USE_PIPEWIRE".into(), "1".into());

            let ctx = TweaksContext {
                is_global_page: false,
                initial_filter: CatalogFilter::All,
                launcher: "Steam".into(),
                game_title: Some("Switch Test Game".into()),
                game_key: Some("steam-native-777-abcd1234ef56".into()),
                gsa_wrapper_active: true,
                ..Default::default()
            };
            let view = TweaksView::new_with_profiles(
                None,
                ctx,
                Some((Some(global), None)),
                |_| {},
                |_| {},
            );
            let spec_w = tweak_catalog::find_spec("game-performance").unwrap();
            let sw = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-ctrl-game-performance")
                .and_then(|w| w.downcast::<gtk::Switch>().ok())
                .expect("game-performance switch");

            // Initial: Inherited ON from Global.
            assert!(sw.is_active());
            assert!(sw.state());
            assert_eq!(
                view.current_effective_for(spec_w),
                EffectiveRowState::GlobalOnly("on".into())
            );
            assert!(view.draft.borrow().is_empty());

            // 1. Toggle OFF -> explicitly disabled for this game.
            sw.set_active(false);
            assert!(!sw.is_active());
            assert!(!sw.state());
            assert_eq!(
                view.current_effective_for(spec_w),
                EffectiveRowState::PerGameUnset
            );
            assert!(!view.draft.borrow().is_empty());

            // 2. Toggle back ON -> reverts cleanly to Inherited Global (no redundant override).
            sw.set_active(true);
            assert!(sw.is_active());
            assert!(sw.state());
            assert_eq!(
                view.current_effective_for(spec_w),
                EffectiveRowState::GlobalOnly("on".into())
            );
            assert!(view.draft.borrow().is_empty());

            // 3. Toggle OFF again -> goes straight to PerGameUnset (never snaps back to Global).
            sw.set_active(false);
            assert!(!sw.is_active());
            assert!(!sw.state());
            assert_eq!(
                view.current_effective_for(spec_w),
                EffectiveRowState::PerGameUnset
            );
        });
    }

    #[test]
    fn is_global_item_effective_for_game_detects_per_game_shadowing() {
        let mut global = GsaLaunchProfile::default();
        global
            .env
            .insert("PROTON_LOCAL_SHADER_CACHE".into(), "1".into());
        global.wrappers.push(GsaWrapper::GamePerformance);

        let env_item = ProfileItem {
            name: "PROTON_LOCAL_SHADER_CACHE".into(),
            value: Some("1".into()),
            action: ProfileAction::Enable,
            scope: ProfileScopeAdvice::GlobalDefault,
            scope_reason: "",
        };
        let wrap_item = ProfileItem {
            name: "game-performance".into(),
            value: None,
            action: ProfileAction::Enable,
            scope: ProfileScopeAdvice::GlobalDefault,
            scope_reason: "",
        };

        assert!(is_global_item_effective_for_game(
            &env_item,
            Some(&global),
            None
        ));
        assert!(is_global_item_effective_for_game(
            &wrap_item,
            Some(&global),
            None
        ));

        let mut game = GsaLaunchProfile::default();
        game.unset.insert("PROTON_LOCAL_SHADER_CACHE".into());
        game.disable_wrappers.insert(GsaWrapper::GamePerformance);
        assert!(!is_global_item_effective_for_game(
            &env_item,
            Some(&global),
            Some(&game)
        ));
        assert!(!is_global_item_effective_for_game(
            &wrap_item,
            Some(&global),
            Some(&game)
        ));

        // Paused per-game profile does not shadow Global.
        game.enabled = false;
        assert!(is_global_item_effective_for_game(
            &env_item,
            Some(&global),
            Some(&game)
        ));
        assert!(is_global_item_effective_for_game(
            &wrap_item,
            Some(&global),
            Some(&game)
        ));
    }

    #[test]
    #[ignore = "requires GTK display (run under xvfb-run)"]
    fn stage_recommended_clears_per_game_shadow_for_already_saved_global() {
        on_gtk_thread(|| {
            let mut global = GsaLaunchProfile::default();
            global
                .env
                .insert("PROTON_LOCAL_SHADER_CACHE".into(), "1".into());
            global
                .env
                .insert("__GL_SHADER_DISK_CACHE_SIZE".into(), "12884901888".into());
            global.wrappers.push(GsaWrapper::GamePerformance);

            let mut game = GsaLaunchProfile::default();
            game.unset.insert("PROTON_LOCAL_SHADER_CACHE".into());
            game.unset.insert("__GL_SHADER_DISK_CACHE_SIZE".into());
            game.disable_wrappers.insert(GsaWrapper::GamePerformance);

            let ctx = TweaksContext {
                is_global_page: false,
                game_key: Some("steam-native-2406770-9f2e07348c95".into()),
                game_title: Some("Bodycam".into()),
                launcher: "Steam".into(),
                gsa_wrapper_active: true,
                ..Default::default()
            };
            let view = TweaksView::new_with_profiles(
                None,
                ctx,
                Some((Some(global), Some(game))),
                |_| {},
                |_| {},
            );
            let items = vec![
                ProfileItem {
                    name: "PROTON_LOCAL_SHADER_CACHE".into(),
                    value: Some("1".into()),
                    action: ProfileAction::Enable,
                    scope: ProfileScopeAdvice::GlobalDefault,
                    scope_reason: "",
                },
                ProfileItem {
                    name: "__GL_SHADER_DISK_CACHE_SIZE".into(),
                    value: Some("12884901888".into()),
                    action: ProfileAction::Enable,
                    scope: ProfileScopeAdvice::GlobalDefault,
                    scope_reason: "",
                },
                ProfileItem {
                    name: "game-performance".into(),
                    value: None,
                    action: ProfileAction::Enable,
                    scope: ProfileScopeAdvice::GlobalDefault,
                    scope_reason: "",
                },
            ];
            let staged = view.stage_recommended(&items);
            assert_eq!(
                staged, 3,
                "stage_recommended must stage per-game clears for shadowed Global defaults"
            );
            let (g_ops, p_ops) = view.draft.borrow().to_apply_operations();
            assert!(g_ops.is_empty());
            assert_eq!(p_ops.len(), 3);
            assert!(
                p_ops.contains(&gsa_launch::launch_profile::ApplyOperation::ClearEnv {
                    key: "PROTON_LOCAL_SHADER_CACHE".into()
                })
            );
            assert!(
                p_ops.contains(&gsa_launch::launch_profile::ApplyOperation::ClearEnv {
                    key: "__GL_SHADER_DISK_CACHE_SIZE".into()
                })
            );
            assert!(
                p_ops.contains(&gsa_launch::launch_profile::ApplyOperation::ClearWrapper {
                    wrapper: GsaWrapper::GamePerformance
                })
            );
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn unassessed_tweaks_initial_load_does_not_overwrite_newer_reload() {
        use crate::desktop::settings_view::{SettingsView, UnassessedContext};
        use crate::desktop::tests::{descendants, on_gtk_thread, settle, until};

        const SUBPROC_ENV: &str = "GSA_TEST_UNASSESSED_LOAD_SUBPROC";
        if std::env::var_os(SUBPROC_ENV).is_none() {
            let tmp = tempfile::tempdir().unwrap();
            let exe = std::env::current_exe().expect("current test exe");
            let out = std::process::Command::new(exe)
                .env("XDG_CONFIG_HOME", tmp.path())
                .env("GSA_CONFIG_DIR", tmp.path())
                .env(SUBPROC_ENV, "1")
                .args([
                    "--exact",
                    "--ignored",
                    "desktop::tweaks_view::tests::unassessed_tweaks_initial_load_does_not_overwrite_newer_reload",
                    "--nocapture",
                ])
                .output()
                .expect("spawn isolated XDG subprocess");
            assert!(
                out.status.success(),
                "subprocess failed: stdout={}, stderr={}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            return;
        }

        on_gtk_thread(|| {
            let store = GsaProfileStore::from_environment().expect("isolated GsaProfileStore");
            let game_key = "steam-native-2183900-0123456789ab";

            let mut newer_global = GsaLaunchProfile::default();
            newer_global
                .env
                .insert("PROTON_USE_NTSYNC".into(), "1".into());
            newer_global
                .env
                .insert("PROTON_ENABLE_WAYLAND".into(), "1".into());
            let mut newer_game = GsaLaunchProfile::default();
            newer_game.env.insert("DXVK_HUD".into(), "fps".into());
            store.save_global(&newer_global).unwrap();
            store.save_game(game_key, &newer_game).unwrap();

            let view = TweaksView::new_with_profiles(
                Some(store.clone()),
                TweaksContext {
                    is_global_page: false,
                    initial_filter: CatalogFilter::All,
                    launcher: "Steam".into(),
                    game_title: Some("Space Marine 2".into()),
                    game_key: Some(game_key.into()),
                    ..Default::default()
                },
                Some((None, None)),
                |_| {},
                |_| {},
            );

            // 1. Simulate clear_report_with_context capturing an external load token, then
            //    immediately calling reload_from_store_async -> newer reload wins, stale
            //    initial payload is dropped by RequestGate, and on_done still executes.
            let stale_token = view.begin_external_load();
            let reload_done = Rc::new(Cell::new(false));
            let reload_done_cb = reload_done.clone();
            view.reload_from_store_async(false, Some(Box::new(move || reload_done_cb.set(true))));
            until(|| reload_done.get());

            assert_eq!(
                view.saved_global.borrow().as_ref().map(|p| &p.env),
                Some(&newer_global.env)
            );
            assert_eq!(
                view.saved_game.borrow().as_ref().map(|p| &p.env),
                Some(&newer_game.env)
            );

            let mut stale_global = GsaLaunchProfile::default();
            stale_global.env.insert("PROTON_USE_SDL".into(), "1".into());
            let mut stale_game = GsaLaunchProfile::default();
            stale_game
                .env
                .insert("MESA_SHADER_CACHE_DISABLE".into(), "true".into());
            view.apply_loaded_profiles_if_current(
                stale_token,
                Some(stale_global),
                Some(stale_game),
            );
            assert_eq!(
                view.saved_global.borrow().as_ref().map(|p| &p.env),
                Some(&newer_global.env),
                "stale external load token must not overwrite newer reload"
            );
            assert_eq!(
                view.saved_game.borrow().as_ref().map(|p| &p.env),
                Some(&newer_game.env),
                "stale external load token must not overwrite newer game reload"
            );

            // 2. When reload_from_store_async is itself superseded before completion, its
            //    stale payload is dropped while its on_done callback STILL executes.
            let superseded_done = Rc::new(Cell::new(false));
            let superseded_done_cb = superseded_done.clone();
            view.reload_from_store_async(
                false,
                Some(Box::new(move || superseded_done_cb.set(true))),
            );
            view.apply_loaded_profiles(None, None);
            until(|| superseded_done.get());
            settle();
            assert!(view.saved_global.borrow().is_none());
            assert!(view.saved_game.borrow().is_none());

            // 3. Full SettingsView::clear_report_with_context followed immediately by
            //    SettingsView::reload_active_tweaks() settles cleanly with disk state.
            let settings = SettingsView::new();
            let steam_inst = gsa_workspace::InstallationView {
                key: game_key.into(),
                title: "Space Marine 2".into(),
                launcher: "Steam",
                kind: "Native Steam",
                manual_profile: None,
                cover: None,
            };
            settings.clear_report_with_context(UnassessedContext {
                installation: steam_inst,
                lookup: None,
                launcher_target: None,
                on_assess: None,
                on_detail: None,
                on_saved: None,
            });
            settings.reload_active_tweaks();
            until(|| {
                descendants(&settings.root)
                    .into_iter()
                    .find(|w| w.widget_name() == "gsa-entries-counter")
                    .and_then(|w| w.downcast::<gtk::Label>().ok())
                    .is_some_and(|lbl| lbl.text() == "1 / 64 env")
            });
            settle();
            let counter = descendants(&settings.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-entries-counter")
                .and_then(|w| w.downcast::<gtk::Label>().ok())
                .expect("gsa-entries-counter pill");
            assert_eq!(counter.text(), "1 / 64 env");
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn dxvk_config_semicolon_sync_and_freeform_validation() {
        on_gtk_thread(|| {
            let mut global = GsaLaunchProfile::new_empty();
            global.env.insert(
                "DXVK_CONFIG".into(),
                "dxgi.syncInterval=0;dxvk.tearFree=True".into(),
            );
            let window = adw::Window::builder()
                .default_width(960)
                .default_height(780)
                .build();
            window.add_css_class("gsa-workspace");
            let view = TweaksView::new_with_profiles(
                None,
                TweaksContext {
                    is_global_page: true,
                    initial_filter: CatalogFilter::All,
                    ..Default::default()
                },
                Some((Some(global), None)),
                |_| {},
                |_| {},
            );
            window.set_content(Some(&crate::desktop::scroll(&view.root)));
            window.present();
            until(|| window.is_mapped());
            settle();

            let dxvk_btn = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-ctrl-DXVK_CONFIG")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .expect("DXVK_CONFIG MenuButton");
            let pop = dxvk_btn.popover().expect("DXVK_CONFIG popover");
            let checks: Vec<gtk::CheckButton> = descendants(&pop)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
                .collect();
            let sync0 = checks
                .iter()
                .find(|c| c.label().as_deref() == Some("dxgi.syncInterval=0"))
                .expect("dxgi.syncInterval=0 check");
            let tear_free = checks
                .iter()
                .find(|c| c.label().as_deref() == Some("dxvk.tearFree=True"))
                .expect("dxvk.tearFree=True check");
            let max_fps = checks
                .iter()
                .find(|c| c.label().as_deref() == Some("dxvk.maxFrameRate=120"))
                .expect("dxvk.maxFrameRate=120 check");
            assert!(
                sync0.is_active() && tear_free.is_active(),
                "DXVK_CONFIG checkboxes must sync from semicolon-separated value"
            );
            assert!(!max_fps.is_active());

            let entry = descendants(&pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-entry-DXVK_CONFIG")
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
                .expect("DXVK_CONFIG freeform entry");
            assert_eq!(entry.text(), "dxgi.syncInterval=0;dxvk.tearFree=True");

            dxvk_btn.popup();
            settle();
            // Toggle preset checkbox -> updates entry with `;` delimiter.
            max_fps.set_active(true);
            settle();
            assert_eq!(
                entry.text(),
                "dxgi.syncInterval=0;dxvk.tearFree=True;dxvk.maxFrameRate=120"
            );

            // Invalid freeform entry displays inline error and keeps popover open.
            let stage_btn = descendants(&pop)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Stage"))
                .expect("Stage button");
            let err_lbl = descendants(&pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-error-DXVK_CONFIG")
                .and_then(|w| w.downcast::<gtk::Label>().ok())
                .expect("DXVK_CONFIG error label");
            entry.set_text("not_a_key_value");
            stage_btn.emit_clicked();
            settle();
            assert!(err_lbl.property::<bool>("visible"));
            assert!(err_lbl.label().contains("key=value"));

            // Valid freeform + preset normalizes to `;`-separated value.
            entry.set_text("dxgi.syncInterval=0,d3d11.invariantPosition=True");
            assert!(sync0.is_active());
            stage_btn.emit_clicked();
            settle();
            let spec = tweak_catalog::find_spec("DXVK_CONFIG").unwrap();
            assert_eq!(
                view.current_effective_for(spec),
                EffectiveRowState::GlobalOnly(
                    "dxgi.syncInterval=0;d3d11.invariantPosition=True".into()
                )
            );
            assert!(sync0.is_active());
            assert!(!tear_free.is_active());

            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn bool_or_version_pin_supports_toggles_latest_and_custom_pins() {
        on_gtk_thread(|| {
            let window = adw::Window::builder()
                .default_width(960)
                .default_height(780)
                .build();
            window.add_css_class("gsa-workspace");
            let view = TweaksView::new_with_profiles(
                None,
                TweaksContext {
                    is_global_page: true,
                    initial_filter: CatalogFilter::All,
                    ..Default::default()
                },
                Some((None, None)),
                |_| {},
                |_| {},
            );
            window.set_content(Some(&crate::desktop::scroll(&view.root)));
            window.present();
            until(|| window.is_mapped());
            settle();

            for var_id in [
                "PROTON_DLSS_UPGRADE",
                "PROTON_FSR4_UPGRADE",
                "PROTON_FSR4_RDNA3_UPGRADE",
                "PROTON_XESS_UPGRADE",
                "PROTON_MLFG_UPGRADE",
            ] {
                assert!(
                    descendants(&view.root)
                        .into_iter()
                        .any(|w| w.widget_name() == format!("gsa-ctrl-{var_id}")),
                    "missing BoolOrVersionPin control for {var_id}"
                );
            }

            let spec = tweak_catalog::find_spec("PROTON_DLSS_UPGRADE").unwrap();
            let btn_0 = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-pin-PROTON_DLSS_UPGRADE-0")
                .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
                .expect("0 toggle");
            let btn_1 = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-pin-PROTON_DLSS_UPGRADE-1")
                .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
                .expect("1 toggle");
            let btn_latest = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-pin-PROTON_DLSS_UPGRADE-latest")
                .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
                .expect("latest toggle");
            let pin_btn = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-pin-PROTON_DLSS_UPGRADE-custom")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .expect("Pin menu button");

            btn_1.set_active(true);
            settle();
            assert_eq!(
                view.current_effective_for(spec),
                EffectiveRowState::GlobalOnly("1".into())
            );
            assert!(btn_1.is_active() && !btn_0.is_active() && !btn_latest.is_active());

            btn_latest.set_active(true);
            settle();
            assert_eq!(
                view.current_effective_for(spec),
                EffectiveRowState::GlobalOnly("latest".into())
            );
            assert!(btn_latest.is_active() && !btn_1.is_active());

            btn_0.set_active(true);
            settle();
            assert_eq!(
                view.current_effective_for(spec),
                EffectiveRowState::GlobalOnly("0".into())
            );
            assert!(btn_0.is_active() && !btn_latest.is_active());

            let pop = pin_btn.popover().expect("pin popover");
            let entry = descendants(&pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-entry-PROTON_DLSS_UPGRADE")
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
                .expect("pin entry");
            let err_lbl = descendants(&pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-error-PROTON_DLSS_UPGRADE")
                .and_then(|w| w.downcast::<gtk::Label>().ok())
                .expect("pin error label");
            let stage_btn = descendants(&pop)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Stage"))
                .expect("Stage button");

            pin_btn.popup();
            settle();
            entry.set_text("bad_pin!!");
            stage_btn.emit_clicked();
            settle();
            assert!(err_lbl.property::<bool>("visible"));
            assert!(!err_lbl.label().is_empty());

            entry.set_text("310.2.1");
            stage_btn.emit_clicked();
            settle();
            assert_eq!(
                view.current_effective_for(spec),
                EffectiveRowState::GlobalOnly("310.2.1".into())
            );
            assert_eq!(pin_btn.label().as_deref(), Some("310.2.1"));
            assert!(!btn_0.is_active() && !btn_1.is_active() && !btn_latest.is_active());

            // Also verify FSR4 custom pin (4.0.2).
            let fsr_spec = tweak_catalog::find_spec("PROTON_FSR4_UPGRADE").unwrap();
            let fsr_pin = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-pin-PROTON_FSR4_UPGRADE-custom")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .expect("FSR4 pin button");
            let fsr_pop = fsr_pin.popover().unwrap();
            let fsr_entry = descendants(&fsr_pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-entry-PROTON_FSR4_UPGRADE")
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
                .unwrap();
            let fsr_stage = descendants(&fsr_pop)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Stage"))
                .unwrap();
            fsr_pin.popup();
            settle();
            fsr_entry.set_text("4.0.2");
            fsr_stage.emit_clicked();
            settle();
            assert_eq!(
                view.current_effective_for(fsr_spec),
                EffectiveRowState::GlobalOnly("4.0.2".into())
            );

            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn freeform_inputs_and_track4_text_controls_validate_and_stage_cleanly() {
        on_gtk_thread(|| {
            let window = adw::Window::builder()
                .default_width(960)
                .default_height(780)
                .build();
            window.add_css_class("gsa-workspace");
            let view = TweaksView::new_with_profiles(
                None,
                TweaksContext {
                    is_global_page: true,
                    initial_filter: CatalogFilter::All,
                    ..Default::default()
                },
                Some((None, None)),
                |_| {},
                |_| {},
            );
            window.set_content(Some(&crate::desktop::scroll(&view.root)));
            window.present();
            until(|| window.is_mapped());
            settle();

            // 1. MANGOHUD_CONFIG freeform alongside presets + safety error.
            let mh_btn = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-ctrl-MANGOHUD_CONFIG")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .expect("MANGOHUD_CONFIG MenuButton");
            let mh_pop = mh_btn.popover().unwrap();
            let mh_entry = descendants(&mh_pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-entry-MANGOHUD_CONFIG")
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
                .unwrap();
            let mh_err = descendants(&mh_pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-error-MANGOHUD_CONFIG")
                .and_then(|w| w.downcast::<gtk::Label>().ok())
                .unwrap();
            let mh_stage = descendants(&mh_pop)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Stage"))
                .unwrap();
            mh_btn.popup();
            settle();
            mh_entry.set_text("output_folder=/tmp");
            mh_stage.emit_clicked();
            settle();
            assert!(mh_err.property::<bool>("visible"));
            assert!(!mh_err.label().is_empty());

            mh_entry.set_text("fps_only,font_size=24");
            mh_stage.emit_clicked();
            settle();
            assert_eq!(
                view.current_effective_for(tweak_catalog::find_spec("MANGOHUD_CONFIG").unwrap()),
                EffectiveRowState::GlobalOnly("fps_only,font_size=24".into())
            );

            // 2. WINE_CPU_TOPOLOGY freeform range + preset + inline error.
            let cpu_btn = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-ctrl-WINE_CPU_TOPOLOGY")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .expect("WINE_CPU_TOPOLOGY MenuButton");
            let cpu_pop = cpu_btn.popover().unwrap();
            let cpu_entry = descendants(&cpu_pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-entry-WINE_CPU_TOPOLOGY")
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
                .unwrap();
            let cpu_err = descendants(&cpu_pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-error-WINE_CPU_TOPOLOGY")
                .and_then(|w| w.downcast::<gtk::Label>().ok())
                .unwrap();
            let cpu_stage = descendants(&cpu_pop)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Stage"))
                .unwrap();
            cpu_btn.popup();
            settle();
            cpu_entry.set_text("4:0,1");
            cpu_stage.emit_clicked();
            settle();
            assert!(cpu_err.property::<bool>("visible"));
            assert!(!cpu_err.label().is_empty());

            cpu_entry.set_text("8:0-7");
            cpu_stage.emit_clicked();
            settle();
            assert_eq!(
                view.current_effective_for(tweak_catalog::find_spec("WINE_CPU_TOPOLOGY").unwrap()),
                EffectiveRowState::GlobalOnly("8:0,1,2,3,4,5,6,7".into())
            );

            // 3. Track 4 Text & Enum options render cleanly with non-GPU placeholders.
            for text_id in [
                "WAYLANDDRV_PRIMARY_MONITOR",
                "PROTON_WAYLAND_MONITOR",
                "WINEDEBUG",
                "NVPRESENT_QUEUE_FAMILY",
                "DXVK_NVAPI_DRS_SETTINGS",
                "DXVK_FILTER_DEVICE_NAME",
                "VKD3D_DISABLE_EXTENSIONS",
            ] {
                let btn = descendants(&view.root)
                    .into_iter()
                    .find(|w| w.widget_name() == format!("gsa-ctrl-{text_id}"))
                    .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                    .unwrap_or_else(|| panic!("missing Text MenuButton for {text_id}"));
                let pop = btn.popover().unwrap();
                let entry = descendants(&pop)
                    .into_iter()
                    .find(|w| w.widget_name() == format!("gsa-entry-{text_id}"))
                    .and_then(|w| w.downcast::<gtk::Entry>().ok())
                    .unwrap_or_else(|| panic!("missing Entry for {text_id}"));
                assert_ne!(
                    entry.placeholder_text().as_deref(),
                    Some("e.g. 1002:744c or 10de:2684"),
                    "{text_id} must not show GPU PCI placeholder"
                );
            }
            for enum_or_range_id in [
                "PROTON_FSR4_MODEL",
                "WINE_AUDIO_DRIVER",
                "VKD3D_FEATURE_LEVEL",
                "SDL_VIDEO_DRIVER",
                "SDL_AUDIO_DRIVER",
                "PULSE_LATENCY_MSEC",
            ] {
                assert!(
                    descendants(&view.root)
                        .into_iter()
                        .any(|w| w.widget_name() == format!("gsa-ctrl-{enum_or_range_id}")),
                    "missing Track 4 control for {enum_or_range_id}"
                );
            }

            // Stage a Track 4 Text option (WAYLANDDRV_PRIMARY_MONITOR=DP-1).
            let mon_btn = descendants(&view.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-ctrl-WAYLANDDRV_PRIMARY_MONITOR")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .unwrap();
            let mon_pop = mon_btn.popover().unwrap();
            let mon_entry = descendants(&mon_pop)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-entry-WAYLANDDRV_PRIMARY_MONITOR")
                .and_then(|w| w.downcast::<gtk::Entry>().ok())
                .unwrap();
            let mon_stage = descendants(&mon_pop)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Stage"))
                .unwrap();
            mon_btn.popup();
            settle();
            mon_entry.set_text("DP-1");
            mon_stage.emit_clicked();
            settle();
            assert_eq!(
                view.current_effective_for(
                    tweak_catalog::find_spec("WAYLANDDRV_PRIMARY_MONITOR").unwrap()
                ),
                EffectiveRowState::GlobalOnly("DP-1".into())
            );

            window.close();
            settle();
        });
    }
}
