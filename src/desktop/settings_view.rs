//! Visual results workspace. Widgets receive only the safe, structured projection.
use super::{clear, detail_view::DetailContent, label};
use crate::workspace::*;
use adw::prelude::*;
use gtk::accessible::Property;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};
mod overview;
mod workspace_view;

#[cfg(test)]
use workspace_view::suggested_launch_card;

type Filters = Rc<RefCell<BTreeMap<String, ViewFilters>>>;
type OpenDetail = Rc<dyn Fn(DetailContent)>;
pub(super) type RecheckAction = Rc<dyn Fn(AttemptToken, String)>;
pub(super) type RemediateAction = Rc<
    dyn Fn(
        crate::remediation::RemediationAction,
        Vec<String>,
    ) -> Result<crate::remediation::RemediationOutcome, String>,
>;

// Temporarily paused: the desktop focuses on configuration guidance. Retain
// the overview implementation and core/CLI support for a later scope decision.
const FRAME_OVERVIEW_ENABLED: bool = false;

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

const TAB_NAMES: [&str; 3] = ["diagnostics", "settings", "evidence"];

fn collect_toggle_buttons(root: &gtk::Widget, out: &mut Vec<gtk::ToggleButton>) {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Ok(button) = widget.clone().downcast::<gtk::ToggleButton>() {
            out.push(button);
        } else {
            collect_toggle_buttons(&widget, out);
        }
        child = widget.next_sibling();
    }
}

pub(super) fn wire_instant_switcher(switcher: &impl IsA<gtk::Widget>, stack: &adw::ViewStack) {
    let mut buttons = Vec::new();
    collect_toggle_buttons(switcher.as_ref(), &mut buttons);
    for (button, name) in buttons.into_iter().zip(TAB_NAMES) {
        let weak = stack.downgrade();
        button.connect_local("activate", false, move |_| {
            if let Some(stack) = weak.upgrade() {
                stack.set_visible_child_name(name);
            }
            None
        });
    }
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

type ModeCallbacks = Rc<RefCell<Vec<Rc<dyn Fn(bool)>>>>;

fn switch_mode(mode_stack: &gtk::Stack, callbacks: &ModeCallbacks, inspect: bool) {
    let target = if inspect { "inspect" } else { "advice" };
    let changed = (mode_stack.visible_child_name().as_deref() == Some("inspect")) != inspect;
    mode_stack.set_visible_child_name(target);
    if changed {
        let snapshot = callbacks.borrow().clone();
        for cb in snapshot {
            cb(inspect);
        }
    }
}

pub(super) type QuickApplyModes = Rc<RefCell<BTreeMap<String, bool>>>;

pub(super) struct SettingsView {
    pub root: gtk::Box,
    pub stack: adw::ViewStack,
    mode_stack: gtk::Stack,
    advice_page: gtk::Box,
    settings_page: gtk::Box,
    evidence_page: gtk::Box,
    diagnostics_page: gtk::Box,
    filters: Filters,
    targets: overview::Targets,
    quick_apply_goverlay: QuickApplyModes,
    advice_view: Rc<RefCell<Option<workspace_view::WorkspaceAdvice>>>,
    mode_callbacks: ModeCallbacks,
    narrow_diagnostics: Rc<Cell<bool>>,
    online: Rc<super::online_panel::OnlineController>,
}
impl SettingsView {
    pub fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_vexpand(true);
        root.set_hexpand(true);

        let mode_stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::None)
            .hhomogeneous(false)
            .vhomogeneous(false)
            .vexpand(true)
            .hexpand(true)
            .build();
        mode_stack.set_widget_name("settings-mode-stack");

        let stack = adw::ViewStack::builder()
            .hhomogeneous(false)
            .vhomogeneous(false)
            .build();
        stack.set_widget_name("result-views");

        let advice_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        advice_page.set_vexpand(true);
        advice_page.set_hexpand(true);
        let diagnostics_page = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let settings_page = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let evidence_page = gtk::Box::new(gtk::Orientation::Vertical, 12);

        stack.add_titled_with_icon(
            &diagnostics_page,
            Some("diagnostics"),
            "Diagnostics",
            "computer-symbolic",
        );
        stack.add_titled_with_icon(
            &settings_page,
            Some("settings"),
            "Settings",
            "preferences-other-symbolic",
        );
        stack.add_titled_with_icon(
            &evidence_page,
            Some("evidence"),
            "Evidence",
            "text-x-generic-symbolic",
        );

        let inspect_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        inspect_page.set_vexpand(true);
        inspect_page.set_hexpand(true);

        let inspect_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inspect_bar.set_margin_top(12);
        inspect_bar.set_margin_bottom(4);
        inspect_bar.set_margin_start(16);
        inspect_bar.set_margin_end(16);

        let back_to_advice = gtk::Button::with_label("Back to Advice");
        back_to_advice.set_widget_name("back-to-advice");
        back_to_advice.set_valign(gtk::Align::Center);
        back_to_advice.set_tooltip_text(Some("Return to the split Advice workspace"));
        inspect_bar.append(&back_to_advice);

        let inspect_body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        inspect_body.set_margin_top(12);
        inspect_body.set_margin_bottom(24);
        inspect_body.set_margin_start(16);
        inspect_body.set_margin_end(16);
        inspect_body.append(&stack);
        let inspect_scroll = super::scroll(&super::clamp(&inspect_body));
        inspect_scroll.set_min_content_height(80);
        inspect_scroll.set_vexpand(true);

        inspect_page.append(&inspect_bar);
        inspect_page.append(&inspect_scroll);

        let mode_callbacks: ModeCallbacks = Rc::default();
        let weak_mode_stack = mode_stack.downgrade();
        let weak_callbacks = Rc::downgrade(&mode_callbacks);
        back_to_advice.connect_clicked(move |_| {
            if let (Some(ms), Some(cbs)) = (weak_mode_stack.upgrade(), weak_callbacks.upgrade()) {
                switch_mode(&ms, &cbs, false);
            }
        });

        let inspect_bin = adw::BreakpointBin::builder()
            .width_request(280)
            .height_request(120)
            .hexpand(true)
            .vexpand(true)
            .child(&inspect_page)
            .build();

        let narrow_diagnostics = Rc::new(Cell::new(false));
        let narrow_grid = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            720.0,
            adw::LengthUnit::Sp,
        ));
        inspect_bin.add_breakpoint(narrow_grid);

        mode_stack.add_named(&advice_page, Some("advice"));
        let switcher = adw::ViewSwitcher::builder()
            .stack(&stack)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .halign(gtk::Align::Center)
            .hexpand(true)
            .build();
        switcher.add_css_class("gsa-view-switcher");
        wire_instant_switcher(&switcher, &stack);
        inspect_bar.append(&switcher);

        let switcher_bar = adw::ViewSwitcherBar::builder()
            .stack(&stack)
            .reveal(false)
            .visible(false)
            .build();
        wire_instant_switcher(&switcher_bar, &stack);
        inspect_page.append(&switcher_bar);

        let narrow_switcher = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            560.0,
            adw::LengthUnit::Sp,
        ));
        narrow_switcher.add_setter(&switcher, "visible", Some(&false.to_value()));
        narrow_switcher.add_setter(
            &switcher,
            "policy",
            Some(&adw::ViewSwitcherPolicy::Narrow.to_value()),
        );
        narrow_switcher.add_setter(&switcher_bar, "visible", Some(&true.to_value()));
        narrow_switcher.add_setter(&switcher_bar, "reveal", Some(&true.to_value()));
        inspect_bin.add_breakpoint(narrow_switcher);

        let weak_diag_page = diagnostics_page.downgrade();
        let narrow_flag = narrow_diagnostics.clone();
        inspect_bin.connect_current_breakpoint_notify(move |bin| {
            let narrow = bin.current_breakpoint().is_some();
            narrow_flag.set(narrow);
            if let Some(page) = weak_diag_page.upgrade() {
                set_diagnostics_columns(&page, if narrow { 1 } else { 2 });
            }
        });
        mode_stack.add_named(&inspect_bin, Some("inspect"));
        root.append(&mode_stack);

        let view = Self {
            root,
            stack,
            mode_stack,
            advice_page,
            settings_page,
            evidence_page,
            diagnostics_page,
            filters: Rc::default(),
            targets: Rc::default(),
            quick_apply_goverlay: Rc::default(),
            advice_view: Rc::default(),
            mode_callbacks,
            narrow_diagnostics,
            online: super::online_panel::OnlineController::new(),
        };
        view.clear_report();
        view
    }

    pub fn set_inspect_mode(&self, inspect: bool) {
        switch_mode(&self.mode_stack, &self.mode_callbacks, inspect);
    }

    pub fn is_inspect_mode(&self) -> bool {
        self.mode_stack.visible_child_name().as_deref() == Some("inspect")
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn show_inspect_tab(&self, tab: &str) {
        self.stack.set_visible_child_name(tab);
        self.set_inspect_mode(true);
    }

    pub fn connect_mode_changed(&self, f: impl Fn(bool) + 'static) {
        self.mode_callbacks.borrow_mut().push(Rc::new(f));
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
        self.advice_view
            .borrow()
            .as_ref()
            .is_some_and(workspace_view::WorkspaceAdvice::has_unsaved_edits)
    }

    pub fn discard_unsaved_edits(&self) {
        if let Some(view) = self.advice_view.borrow().as_ref() {
            view.discard_unsaved_edits();
        }
    }

    pub fn poll_online(&self) {
        self.online.poll();
    }

    pub fn clear_online_active(&self) {
        self.online.set_active_game(None);
    }

    pub fn clear_report(&self) {
        self.online.set_active_game(None);
        clear(&self.advice_page);
        clear(&self.settings_page);
        clear(&self.evidence_page);
        clear(&self.diagnostics_page);
        self.advice_view.borrow_mut().take();
        self.diagnostics_page.append(&super::empty_state(
            "computer-symbolic",
            "Diagnostics unavailable until assessed",
            "Choose Assess to inspect game binaries, runner capabilities, and host diagnostics.",
            gtk::Widget::NONE,
        ));
        self.advice_page.append(&super::empty_state(
            "emblem-default-symbolic",
            "Ready to assess",
            "Run an assessment to review setup advice and copy-ready launch options.",
            gtk::Widget::NONE,
        ));
        self.settings_page.append(&super::empty_state(
            "preferences-other-symbolic",
            "No collected settings yet",
            "Run an assessment to browse collected game, launcher, runner, and system settings.",
            gtk::Widget::NONE,
        ));
        self.evidence_page.append(&super::empty_state(
            "text-x-generic-symbolic",
            "No evidence collected yet",
            "Run an assessment to inspect file checks, observations, and coverage limits.",
            gtk::Widget::NONE,
        ));
        self.stack.set_visible_child_name("diagnostics");
        self.set_inspect_mode(false);
    }

    pub fn clear_report_for(&self, installation: &InstallationView) {
        self.clear_report();
        clear(&self.advice_page);
        let links = installation.links();

        let left_content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        left_content.set_margin_top(16);
        left_content.set_margin_bottom(20);
        left_content.set_margin_start(16);
        left_content.set_margin_end(16);
        left_content.append(&super::online_panel::build_panel(
            &self.online,
            &installation.key,
            installation.steam_app_id(),
            &links,
            &[],
            true,
        ));

        let left_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .hexpand(false)
            .width_request(380)
            .child(&left_content)
            .build();
        left_scroll.add_css_class("gsa-master-pane");

        let divider = gtk::Separator::new(gtk::Orientation::Vertical);
        divider.add_css_class("gsa-pane-divider");
        divider.set_focusable(false);
        divider.set_can_focus(false);

        let right_pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
        right_pane.set_hexpand(true);
        right_pane.set_vexpand(true);
        right_pane.append(&super::empty_state(
            "emblem-default-symbolic",
            "Ready to assess",
            "Run an assessment to review setup advice and copy-ready launch options.",
            gtk::Widget::NONE,
        ));

        let split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        split.set_hexpand(true);
        split.set_vexpand(true);
        split.append(&left_scroll);
        split.append(&divider);
        split.append(&right_pane);

        let bin = adw::BreakpointBin::builder()
            .width_request(280)
            .height_request(240)
            .hexpand(true)
            .vexpand(true)
            .child(&split)
            .build();
        let compact = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            820.0,
            adw::LengthUnit::Sp,
        ));
        compact.add_setter(
            &split,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact.add_setter(&divider, "visible", Some(&false.to_value()));
        compact.add_setter(&left_scroll, "hexpand", Some(&true.to_value()));
        compact.add_setter(&left_scroll, "width-request", Some(&(-1i32).to_value()));
        bin.add_breakpoint(compact);

        self.advice_page.append(&bin);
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
        lookup: Option<crate::launch_profile::GsaLookupEntry>,
        launcher_target: Option<crate::launcher_setup::LauncherTarget>,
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
        lookup: Option<crate::launch_profile::GsaLookupEntry>,
        launcher_target: Option<crate::launcher_setup::LauncherTarget>,
        on_remediate: Option<RemediateAction>,
        remediation_inventory: Option<crate::remediation::RemediationInventory>,
    ) {
        clear(&self.advice_page);
        clear(&self.settings_page);
        clear(&self.evidence_page);
        clear(&self.diagnostics_page);
        self.stack.set_visible_child_name("diagnostics");
        self.set_inspect_mode(false);

        let open: OpenDetail = Rc::new(open);
        let weak_mode_stack = self.mode_stack.downgrade();
        let weak_callbacks = Rc::downgrade(&self.mode_callbacks);
        let on_open_inspect: Rc<dyn Fn()> = Rc::new(move || {
            if let (Some(ms), Some(cbs)) = (weak_mode_stack.upgrade(), weak_callbacks.upgrade()) {
                switch_mode(&ms, &cbs, true);
            }
        });
        let advice = workspace_view::build(
            view,
            open.clone(),
            recheck,
            on_open_inspect,
            on_reassess,
            lookup,
            launcher_target,
            self.quick_apply_goverlay.clone(),
            on_remediate,
            remediation_inventory,
            &self.online,
        );
        self.advice_page.append(&advice.root);
        *self.advice_view.borrow_mut() = Some(advice);
        let inventory = &self.settings_page;
        let evidence = &self.evidence_page;
        self.diagnostics_page
            .append(&overview::diagnostics_panel(view));
        if self.narrow_diagnostics.get() {
            set_diagnostics_columns(&self.diagnostics_page, 1);
        }

        if FRAME_OVERVIEW_ENABLED && view.finalizable() {
            inventory.append(&overview::frame_panel(
                view,
                self.targets.clone(),
                open.clone(),
            ));
        }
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
    for (caption, value, role, symbol) in [
        ("Current", current, "gsa-current", None),
        (target, suggested, "gsa-recommended", Some(icon)),
    ] {
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 4);
        cell.add_css_class("gsa-value-cell");
        cell.add_css_class(role);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        if let Some(symbol) = symbol {
            let marker = gtk::Image::from_icon_name(symbol);
            marker.set_pixel_size(14);
            header.append(&marker);
        }
        header.append(&label(caption, "gsa-value-caption"));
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
    for (index, (name, value)) in [
        (setting.current_caption(), setting.current.as_str()),
        (suggested_label, suggested),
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
        cell.append(&label(name, "metadata"));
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
