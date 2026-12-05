//! Responsive split two-pane master-detail Advice workspace.
use super::{OpenDetail, RecheckAction, priority_badge, priority_style, value_comparison};
use crate::desktop::{clear, detail_view::DetailContent, expander, heading, label, show_toast};
use crate::workspace::*;
use adw::prelude::*;
use gtk::accessible::Property;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone)]
struct InspectorItem {
    setting: SettingView,
    scope: Option<GoverlayScopeAdvice>,
    can_recheck: bool,
    token: AttemptToken,
}

pub(super) struct WorkspaceAdvice {
    pub root: adw::BreakpointBin,
    selected: Rc<RefCell<Option<String>>>,
    lists: Vec<(gtk::ListBox, Vec<String>, Option<gtk::Expander>)>,
}

impl WorkspaceAdvice {
    pub(super) fn selected_id(&self) -> Option<String> {
        self.selected.borrow().clone()
    }

    pub(super) fn select_id(&self, id: &str) -> bool {
        for (list, ids, exp) in &self.lists {
            if let Some(index) = ids.iter().position(|item| item == id) {
                if let Some(exp) = exp {
                    exp.set_expanded(true);
                }
                if let Some(row) = list.row_at_index(index as i32) {
                    list.select_row(Some(&row));
                    return true;
                }
            }
        }
        false
    }
}

pub(super) fn build(
    view: &ReportView,
    open: OpenDetail,
    recheck: Option<(RecheckAction, &gtk::Button)>,
    on_open_inspect: Rc<dyn Fn()>,
    quick_apply_modes: super::QuickApplyModes,
) -> WorkspaceAdvice {
    let left_content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    left_content.set_margin_top(16);
    left_content.set_margin_bottom(20);
    left_content.set_margin_start(16);
    left_content.set_margin_end(16);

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

    let right_content = gtk::Box::new(gtk::Orientation::Vertical, 16);
    right_content.set_margin_top(20);
    right_content.set_margin_bottom(24);
    right_content.set_margin_start(24);
    right_content.set_margin_end(24);

    let right_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .child(&right_content)
        .build();
    right_scroll.add_css_class("gsa-detail-pane");

    let split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    split.set_hexpand(true);
    split.set_vexpand(true);
    split.append(&left_scroll);
    split.append(&divider);
    split.append(&right_scroll);

    let bin = adw::BreakpointBin::builder()
        .width_request(300)
        .height_request(120)
        .hexpand(true)
        .vexpand(true)
        .child(&split)
        .build();
    let compact = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        820.0,
        adw::LengthUnit::Sp,
    ));
    compact.add_setter(&right_scroll, "visible", Some(&false.to_value()));
    compact.add_setter(&divider, "visible", Some(&false.to_value()));
    compact.add_setter(&left_scroll, "hexpand", Some(&true.to_value()));
    compact.add_setter(&left_scroll, "width-request", Some(&(-1i32).to_value()));

    if let Some(launch) = &view.suggested_launch {
        left_content.append(&quick_apply_card(
            launch,
            view.installation.launcher,
            &view.installation.title,
            &view.installation.key,
            view.goverlay_wrapper_active(),
            view.goverlay_active_scope(),
            Some(quick_apply_modes),
        ));
    }

    let finalizable = view.finalizable();
    let recommended: Vec<SettingView> = if finalizable {
        view.settings
            .iter()
            .filter(|s| s.state != FindingState::Keep && s.reviewed_change().is_some())
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let overlaps: Vec<SettingView> = if finalizable {
        view.settings
            .iter()
            .filter(|s| s.state == FindingState::Overlap)
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let keeps: Vec<SettingView> = if finalizable {
        view.settings
            .iter()
            .filter(|s| s.state == FindingState::Keep && s.reviewed_change().is_some())
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    let selected = Rc::new(RefCell::new(None));
    let updating = Rc::new(Cell::new(false));
    let mut lists: Vec<(gtk::ListBox, Vec<String>, Option<gtk::Expander>)> = Vec::new();
    let mut list_data: Vec<(gtk::ListBox, Vec<InspectorItem>)> = Vec::new();
    let to_item = |setting: &SettingView| InspectorItem {
        setting: setting.clone(),
        scope: matching_goverlay_scope(view, setting),
        can_recheck: setting.state != FindingState::Keep && view.can_recheck(&setting.detail.id),
        token: view.token,
    };

    if !recommended.is_empty() {
        let header = heading(
            &format!("RECOMMENDED CHANGES ({})", recommended.len()),
            "caption-heading",
            3,
        );
        header.add_css_class("dim-label");
        left_content.append(&header);

        let rec_list = checklist_box();
        let mut items = Vec::with_capacity(recommended.len());
        for setting in &recommended {
            let item = to_item(setting);
            rec_list.append(&check_row(&item));
            items.push(item);
        }
        left_content.append(&rec_list);
        let ids = recommended.iter().map(|s| s.detail.id.clone()).collect();
        lists.push((rec_list.clone(), ids, None));
        list_data.push((rec_list, items));
    }

    if !overlaps.is_empty() {
        let header = heading("Overlapping settings", "title-4", 3);
        left_content.append(&header);

        let overlap_list = checklist_box();
        let mut items = Vec::with_capacity(overlaps.len());
        for setting in &overlaps {
            let item = to_item(setting);
            overlap_list.append(&check_row(&item));
            items.push(item);
        }
        left_content.append(&overlap_list);
        let ids = overlaps.iter().map(|s| s.detail.id.clone()).collect();
        lists.push((overlap_list.clone(), ids, None));
        list_data.push((overlap_list, items));
    }

    if !keeps.is_empty() {
        let keep_exp = expander(&format!("Already good ({})", keeps.len()));
        keep_exp.set_widget_name("already-good-expander");
        let keep_list = checklist_box();
        let mut items = Vec::with_capacity(keeps.len());
        for setting in &keeps {
            let item = to_item(setting);
            keep_list.append(&check_row(&item));
            items.push(item);
        }
        let keep_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
        keep_body.set_margin_top(8);
        keep_body.append(&keep_list);
        keep_exp.set_child(Some(&keep_body));
        left_content.append(&keep_exp);
        let ids = keeps.iter().map(|s| s.detail.id.clone()).collect();
        lists.push((keep_list.clone(), ids, Some(keep_exp)));
        list_data.push((keep_list, items));
    }

    let empty_summary = if !finalizable {
        (
            "Recommendations unavailable".to_owned(),
            "Retry to check which changes apply. Evidence holds the details of this attempt."
                .to_owned(),
        )
    } else if recommended.is_empty() && overlaps.is_empty() && !keeps.is_empty() {
        let title = if keeps.len() == 1 {
            "Already good · 1 setting".to_owned()
        } else {
            format!("Already good · {} settings", keeps.len())
        };
        (
            title,
            "These saved settings already match the guidance for this game. Select any item under Already good to inspect why it is kept.".to_owned(),
        )
    } else {
        let (title, detail) = view.unmatched_advice();
        (title.to_owned(), detail.to_owned())
    };

    let left_is_empty = view.suggested_launch.is_none()
        && recommended.is_empty()
        && overlaps.is_empty()
        && keeps.is_empty();
    if left_is_empty {
        // Avoid leaving an empty 380px sidebar column on wide viewports; in narrow
        // mode the breakpoint shows `left_scroll` with `compact_empty`.
        left_scroll.set_visible(false);
        divider.set_visible(false);
        compact.add_setter(&left_scroll, "visible", Some(&true.to_value()));
    }

    if recommended.is_empty() && overlaps.is_empty() {
        let compact_empty =
            build_empty_card(&empty_summary.0, &empty_summary.1, on_open_inspect.clone());
        compact_empty.set_visible(false);
        compact.add_setter(&compact_empty, "visible", Some(&true.to_value()));
        left_content.append(&compact_empty);
    }

    bin.add_breakpoint(compact);

    let all_listboxes: Vec<gtk::ListBox> = list_data.iter().map(|(l, _)| l.clone()).collect();
    let recheck_action = recheck.as_ref().map(|(action, _)| action.clone());
    let weak_assess = recheck.as_ref().map(|(_, btn)| (*btn).downgrade());

    for (list, items) in &list_data {
        let siblings: Vec<gtk::glib::WeakRef<gtk::ListBox>> = all_listboxes
            .iter()
            .filter(|other| *other != list)
            .map(|other| other.downgrade())
            .collect();
        let items_sel = items.clone();
        let updating_sel = updating.clone();
        let selected_sel = selected.clone();
        let weak_right = right_content.downgrade();
        let weak_right_scroll = right_scroll.downgrade();
        let recheck_sel = recheck_action.clone();
        let weak_assess_sel = weak_assess.clone();

        list.connect_selected_rows_changed(move |lb| {
            if updating_sel.get() {
                return;
            }
            let Some(row) = lb.selected_row() else {
                return;
            };
            let idx = row.index();
            if idx < 0 {
                return;
            }
            let Some(item) = items_sel.get(idx as usize) else {
                return;
            };
            updating_sel.set(true);
            for weak_other in &siblings {
                if let Some(other) = weak_other.upgrade() {
                    other.unselect_all();
                }
            }
            updating_sel.set(false);
            *selected_sel.borrow_mut() = Some(item.setting.detail.id.clone());
            if let Some(right_sel) = weak_right.upgrade() {
                let assess_sel = weak_assess_sel
                    .as_ref()
                    .and_then(gtk::glib::WeakRef::upgrade);
                render_inspector(&right_sel, item, recheck_sel.as_ref(), assess_sel.as_ref());
            }
            if let Some(scroll) = weak_right_scroll.upgrade() {
                scroll.vadjustment().set_value(0.0);
            }
        });

        let items_act = items.clone();
        let weak_right_scroll_act = right_scroll.downgrade();
        let open_act = open.clone();
        list.connect_row_activated(move |lb, row| {
            let idx = row.index();
            if idx < 0 {
                return;
            }
            let Some(item) = items_act.get(idx as usize) else {
                return;
            };
            lb.select_row(Some(row));
            if weak_right_scroll_act
                .upgrade()
                .is_some_and(|scroll| !scroll.is_visible())
            {
                open_act(DetailContent::Setting {
                    setting: Box::new(item.setting.clone()),
                    preview: false,
                });
            }
        });
    }

    if !recommended.is_empty() || !overlaps.is_empty() {
        if let Some((first_list, _)) = list_data.first()
            && let Some(row) = first_list.row_at_index(0)
        {
            first_list.select_row(Some(&row));
        }
    } else {
        render_empty_right(
            &right_content,
            &empty_summary.0,
            &empty_summary.1,
            on_open_inspect,
        );
    }

    WorkspaceAdvice {
        root: bin,
        selected,
        lists,
    }
}

fn checklist_box() -> gtk::ListBox {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_activate_on_single_click(true);
    list.add_css_class("boxed-list");
    list
}

fn matching_goverlay_scope(
    view: &ReportView,
    setting: &SettingView,
) -> Option<GoverlayScopeAdvice> {
    let launch = view.suggested_launch.as_ref()?;
    let control_name = setting.control.as_ref().map(|c| c.name);
    let targets = setting
        .change(false)
        .map(|c| c.targets.as_slice())
        .unwrap_or(&[]);
    launch
        .goverlay_items
        .iter()
        .find(|item| {
            control_name == Some(item.name.as_str())
                || targets
                    .iter()
                    .any(|t| t == &item.name || t.contains(&item.name))
        })
        .map(|item| item.scope)
}

fn check_row(item: &InspectorItem) -> gtk::ListBoxRow {
    let setting = &item.setting;
    let row = gtk::ListBoxRow::new();
    row.set_widget_name(&format!("decision-{}", setting.detail.id));
    let (tone, _) = priority_style(setting);
    row.add_css_class("gsa-check-row");
    row.add_css_class(tone);

    let outer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    outer.set_valign(gtk::Align::Center);

    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("gsa-priority-dot");
    dot.add_css_class(tone);
    dot.set_valign(gtk::Align::Center);
    outer.append(&dot);

    let text_col = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text_col.set_hexpand(true);

    let headline_text = setting.headline(false);
    let headline = gtk::Label::builder()
        .label(headline_text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .lines(2)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .hexpand(true)
        .build();
    headline.add_css_class("gsa-check-title");
    text_col.append(&headline);

    let scope_short = match item.scope {
        Some(GoverlayScopeAdvice::GlobalDefault) => "All games",
        Some(GoverlayScopeAdvice::PerGameOnly) => "This game",
        None => setting.area.title(),
    };
    let target_text = setting
        .control
        .as_ref()
        .map(ControlView::assignment)
        .or_else(|| {
            setting
                .change(false)
                .and_then(|c| c.targets.first().cloned())
        })
        .unwrap_or_else(|| setting.current.clone());
    let sub_text = format!("{scope_short} · {target_text}");
    let subtitle = gtk::Label::builder()
        .label(&sub_text)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .single_line_mode(true)
        .hexpand(true)
        .build();
    subtitle.add_css_class("gsa-check-subtitle");
    text_col.append(&subtitle);

    outer.append(&text_col);

    let chevron = gtk::Image::from_icon_name("go-next-symbolic");
    chevron.add_css_class("dim-label");
    chevron.set_valign(gtk::Align::Center);
    outer.append(&chevron);

    row.set_child(Some(&outer));
    row.update_property(&[
        Property::Label(headline_text),
        Property::Description(&sub_text),
    ]);
    row
}

fn render_inspector(
    right: &gtk::Box,
    item: &InspectorItem,
    recheck: Option<&RecheckAction>,
    assess: Option<&gtk::Button>,
) {
    clear(right);
    let setting = &item.setting;

    let keep = setting.state == FindingState::Keep;
    let (tone, icon) = priority_style(setting);
    let badge_text = if keep {
        "Keep"
    } else if setting.priority != FindingPriority::None {
        setting.priority.label()
    } else {
        setting.state.label()
    };

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.append(&priority_badge(badge_text, tone, icon));
    if let Some(scope) = item.scope {
        let scope_pill = label(scope.label(), "gsa-scope-pill");
        scope_pill.add_css_class(if scope == GoverlayScopeAdvice::GlobalDefault {
            "gsa-accent"
        } else {
            "gsa-neutral"
        });
        scope_pill.set_valign(gtk::Align::Center);
        scope_pill.set_wrap(false);
        bar.append(&scope_pill);
    }
    let area = label(setting.area.title(), "caption");
    area.add_css_class("dim-label");
    area.set_hexpand(true);
    area.set_xalign(1.0);
    bar.append(&area);
    right.append(&bar);

    right.append(&heading(setting.headline(false), "title-2", 2));

    let change_opt = setting.change(false);
    if let Some(change) = change_opt {
        right.append(&label(&change.reason, "body"));
    } else {
        right.append(&label(&setting.card_summary(false).description, "body"));
    }

    right.append(&value_comparison(setting, false));

    let location = setting
        .control
        .as_ref()
        .and_then(|c| c.location)
        .or_else(|| {
            change_opt.and_then(|c| match c.targets.as_slice() {
                [loc] if loc.contains(" → ") => Some(loc.as_str()),
                _ => None,
            })
        })
        .unwrap_or(setting.area.title());

    let where_card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    where_card.add_css_class("card");
    where_card.add_css_class("gsa-detail-section");
    let where_inner = gtk::Box::new(gtk::Orientation::Vertical, 4);
    where_inner.set_margin_top(12);
    where_inner.set_margin_bottom(12);
    where_inner.set_margin_start(14);
    where_inner.set_margin_end(14);
    where_inner.set_hexpand(true);
    where_inner.append(&label("Where to change", "gsa-value-caption"));
    where_inner.append(&label(location, "body"));
    where_card.append(&where_inner);

    if let (Some(run), Some(assess_btn)) = (recheck.filter(|_| item.can_recheck), assess) {
        let recheck_btn = gtk::Button::with_label("Recheck this change");
        recheck_btn.set_widget_name("recheck-this-change");
        recheck_btn.add_css_class("flat");
        recheck_btn.add_css_class("gsa-goverlay-copy");
        recheck_btn.set_valign(gtk::Align::Center);
        recheck_btn.set_margin_end(12);
        assess_btn
            .bind_property("sensitive", &recheck_btn, "sensitive")
            .sync_create()
            .build();
        recheck_btn.set_tooltip_text(Some(
            "Read this game's current settings and verify the suggested edit",
        ));
        if let Some(change) = change_opt {
            recheck_btn.update_property(&[Property::Description(&change.headline)]);
        }
        let (token, id, run) = (item.token, setting.detail.id.clone(), run.clone());
        recheck_btn.connect_clicked(move |_| run(token, id.clone()));
        where_card.append(&recheck_btn);
    }
    right.append(&where_card);

    if let Some(steps) = change_opt.and_then(|c| c.steps.as_ref()) {
        let steps_exp = expander(if keep {
            "When this applies & setup"
        } else {
            "Before you change & undo"
        });
        steps_exp.add_css_class("card");
        steps_exp.add_css_class("gsa-evidence");
        let steps_body = gtk::Box::new(gtk::Orientation::Vertical, 10);
        steps_body.set_margin_top(10);

        if !steps.conditions.is_empty() {
            steps_body.append(&label(
                if keep {
                    "When this applies"
                } else {
                    "Before you change"
                },
                "gsa-value-caption",
            ));
            for cond in &steps.conditions {
                steps_body.append(&label(&format!("• {cond}"), "body"));
            }
        }

        steps_body.append(&label(
            if keep {
                "Recommended setup"
            } else {
                "Manual change"
            },
            "gsa-value-caption",
        ));
        steps_body.append(&label(&steps.instruction, "body"));

        if let Some(undo) = &steps.undo {
            steps_body.append(&label("Undo if needed", "gsa-value-caption"));
            steps_body.append(&label(undo, "body"));
        }

        steps_exp.set_child(Some(&steps_body));
        right.append(&steps_exp);
    }

    let ev_exp = expander("Technical evidence & sources");
    ev_exp.add_css_class("card");
    ev_exp.add_css_class("gsa-evidence");
    let ev_body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    ev_body.set_margin_top(10);
    crate::desktop::detail_view::append_text(
        &ev_body,
        &setting.details(false).facts.join("\n\n"),
        "evidence",
    );
    ev_exp.set_child(Some(&ev_body));
    right.append(&ev_exp);
}

fn build_empty_card(title: &str, description: &str, on_open_inspect: Rc<dyn Fn()>) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("card");
    card.add_css_class("gsa-notice-card");
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 8);
    inner.set_margin_top(16);
    inner.set_margin_bottom(16);
    inner.set_margin_start(16);
    inner.set_margin_end(16);
    inner.append(&heading(title, "title-2", 2));
    inner.append(&label(description, "dim-label"));
    let inspect_btn = gtk::Button::with_label("Open Inspect");
    inspect_btn.set_widget_name("open-inspect-button");
    inspect_btn.set_halign(gtk::Align::Start);
    inspect_btn.connect_clicked(move |_| on_open_inspect());
    inner.append(&inspect_btn);
    card.append(&inner);
    card
}

fn render_empty_right(
    right: &gtk::Box,
    title: &str,
    description: &str,
    on_open_inspect: Rc<dyn Fn()>,
) {
    clear(right);
    right.append(&build_empty_card(title, description, on_open_inspect));
}

#[cfg(test)]
pub(super) fn suggested_launch_card(launch: &SuggestedLaunch, launcher: &str) -> gtk::Box {
    quick_apply_card(launch, launcher, "Game", "", false, None, None)
}

fn quick_apply_card(
    launch: &SuggestedLaunch,
    launcher: &str,
    game_title: &str,
    game_key: &str,
    goverlay_wrapper_active: bool,
    goverlay_active_scope: Option<crate::collection::environment::GoverlayScope>,
    saved_modes: Option<super::QuickApplyModes>,
) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.set_widget_name("suggested-launch-options");
    card.add_css_class("card");
    card.add_css_class("gsa-launch-card");

    let is_env_only_launcher = matches!(launcher, "Lutris" | "Heroic")
        || matches!(
            launch.launcher_label.as_deref(),
            Some("Lutris Environment Variables" | "Heroic Environment Variables")
        );
    let show_launcher_env = is_env_only_launcher && launch.launcher_command.is_some();
    let show_launcher_args = launch.launcher_command.is_some()
        && launch.launcher_label.as_deref() != Some("Steam Launch Options")
        && !is_env_only_launcher;
    let is_steam_or_manual = matches!(launcher, "Steam" | "Manual");
    let show_steam = launch.steam_command.is_some()
        && (launch.launcher_label.as_deref() == Some("Steam Launch Options")
            || (launch.launcher_command.is_none() && is_steam_or_manual));
    let show_wrapper_fallback = !show_steam
        && !show_launcher_args
        && !show_launcher_env
        && launch.goverlay_env.is_none()
        && launch.steam_command.is_some();

    let has_primary =
        show_steam || show_launcher_args || show_launcher_env || show_wrapper_fallback;
    let has_goverlay = (!is_env_only_launcher || goverlay_wrapper_active)
        && (!launch.goverlay_items.is_empty() || launch.goverlay_env.is_some());
    let default_goverlay = if has_primary && has_goverlay {
        saved_modes
            .as_ref()
            .and_then(|modes| modes.borrow().get(game_key).copied())
            .unwrap_or(goverlay_wrapper_active)
    } else {
        has_goverlay
    };

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = heading("Quick apply", "title-4", 3);
    title.set_hexpand(true);
    title.set_valign(gtk::Align::Center);
    header.append(&title);

    let mut mode_buttons = None;
    if has_primary && has_goverlay {
        let toggle_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        toggle_box.add_css_class("linked");
        toggle_box.add_css_class("gsa-mode-toggle");
        toggle_box.set_valign(gtk::Align::Center);

        let primary_label = if show_steam {
            "Steam"
        } else if show_launcher_args || show_launcher_env {
            launcher
        } else {
            "Launch"
        };
        let primary_btn = gtk::ToggleButton::with_label(primary_label);
        primary_btn.set_widget_name("quick-apply-primary-mode");
        let goverlay_btn = gtk::ToggleButton::with_label("GOverlay");
        goverlay_btn.set_widget_name("quick-apply-goverlay-mode");
        goverlay_btn.set_group(Some(&primary_btn));

        toggle_box.append(&primary_btn);
        toggle_box.append(&goverlay_btn);
        header.append(&toggle_box);
        mode_buttons = Some((primary_btn, goverlay_btn));
    }
    card.append(&header);

    let mut primary_box_opt = None;
    if has_primary {
        let primary_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let mut preview_block = None;
        let mut preview_expander_label = "View launch command";

        if show_steam && let Some(cmd) = &launch.steam_command {
            let section_title = launch
                .launcher_label
                .as_deref()
                .unwrap_or("Steam Launch Options");
            let btn = copy_button_with_feedback(
                "Copy Steam launch options",
                "copy-steam-launch-options",
                cmd.clone(),
                "Copied Steam launch options",
                true,
            );
            btn.set_hexpand(true);
            primary_box.append(&btn);
            preview_block = Some(code_preview_block(section_title, cmd));
        } else if show_launcher_env && let Some(env_text) = &launch.launcher_command {
            let section_title = launch
                .launcher_label
                .as_deref()
                .unwrap_or("Launcher Environment Variables");
            let (btn_label, toast_text) = match launcher {
                "Lutris" => (
                    "Copy Lutris environment variables",
                    "Copied Lutris environment variables",
                ),
                "Heroic" => (
                    "Copy Heroic environment variables",
                    "Copied Heroic environment variables",
                ),
                _ => ("Copy environment variables", "Copied environment variables"),
            };
            let btn = copy_button_with_feedback(
                btn_label,
                "copy-launcher-env",
                env_text.clone(),
                toast_text,
                true,
            );
            btn.set_hexpand(true);
            primary_box.append(&btn);
            preview_expander_label = "View environment variables";
            preview_block = Some(code_preview_block(section_title, env_text));
        } else if show_launcher_args && let Some(cmd) = &launch.launcher_command {
            let section_title = launch
                .launcher_label
                .as_deref()
                .unwrap_or("Launcher Launch Arguments");
            let btn = copy_button_with_feedback(
                "Copy launch arguments",
                "copy-launcher-command",
                cmd.clone(),
                "Copied launch arguments",
                true,
            );
            btn.set_hexpand(true);
            primary_box.append(&btn);
            preview_block = Some(code_preview_block(section_title, cmd));
        } else if show_wrapper_fallback && let Some(cmd) = &launch.steam_command {
            let section_title = launch
                .launcher_label
                .as_deref()
                .unwrap_or("Steam-style Launch Options");
            let btn = copy_button_with_feedback(
                "Copy launch options",
                "copy-wrapper-launch-options",
                cmd.clone(),
                "Copied launch options",
                true,
            );
            btn.set_hexpand(true);
            primary_box.append(&btn);
            preview_block = Some(code_preview_block(section_title, cmd));
        }

        if let Some(block) = preview_block {
            let cmd_exp = expander(preview_expander_label);
            let cmd_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
            cmd_body.set_margin_top(6);
            cmd_body.append(&block);
            if !launch.changes.is_empty() {
                cmd_body.append(&label(
                    &format!("Included: {}", launch.changes.join(" · ")),
                    "metadata",
                ));
            }
            cmd_exp.set_child(Some(&cmd_body));
            primary_box.append(&cmd_exp);
        }

        primary_box.set_visible(!default_goverlay);
        card.append(&primary_box);
        primary_box_opt = Some(primary_box);
    }

    let mut goverlay_box_opt = None;
    if has_goverlay {
        let goverlay_box = gtk::Box::new(gtk::Orientation::Vertical, 8);

        if !launch.goverlay_items.is_empty() {
            let import_btn = gtk::Button::with_label("Import to GOverlay…");
            import_btn.set_widget_name("import-to-goverlay");
            import_btn.add_css_class("suggested-action");
            import_btn.set_hexpand(true);
            import_btn.set_tooltip_text(Some(
                "Review and apply Global and Per-game settings directly to GOverlay's bgmod.conf",
            ));
            let items_owned = launch.goverlay_items.clone();
            let launcher_owned = launcher.to_owned();
            let title_owned = game_title.to_owned();
            let key_owned = game_key.to_owned();
            import_btn.connect_clicked(move |btn| {
                let host = btn.clone();
                super::super::goverlay_dialog::present(
                    btn,
                    &launcher_owned,
                    &title_owned,
                    &key_owned,
                    goverlay_active_scope,
                    items_owned.clone(),
                    move |outcome| {
                        let count = outcome.written_files.len();
                        let backup_note = if outcome.backup_files.is_empty() {
                            ""
                        } else {
                            " · backup saved"
                        };
                        show_toast(
                            &host,
                            &format!(
                                "Imported to GOverlay ({count} profile{}{backup_note})",
                                if count == 1 { "" } else { "s" }
                            ),
                        );
                    },
                );
            });
            goverlay_box.append(&import_btn);

            let global_count = launch
                .goverlay_items
                .iter()
                .filter(|it| it.scope == GoverlayScopeAdvice::GlobalDefault)
                .count();
            let game_count = launch.goverlay_items.len() - global_count;
            let scope_summary = match (global_count, game_count) {
                (g, p) if g > 0 && p > 0 => format!("{g} global · {p} this game"),
                (g, 0) if g > 0 => format!("{g} global"),
                (_, p) => format!("{p} this game"),
            };
            let pill = label(&scope_summary, "gsa-scope-pill");
            pill.add_css_class("gsa-neutral");
            pill.set_halign(gtk::Align::Center);
            goverlay_box.append(&pill);

            let gov_exp = expander("Manual GOverlay checklist");
            let gov_body = gtk::Box::new(gtk::Orientation::Vertical, 8);
            gov_body.set_margin_top(6);
            gov_body.append(&goverlay_setup_guide(&launch.goverlay_items));
            if let Some(env_block) = &launch.goverlay_env {
                let copy_env = copy_button_with_feedback(
                    "Copy GOverlay [Env]",
                    "copy-goverlay-env",
                    env_block.clone(),
                    "Copied GOverlay [Env]",
                    false,
                );
                copy_env.add_css_class("flat");
                copy_env.set_halign(gtk::Align::Start);
                copy_env
                    .set_tooltip_text(Some("Copy raw [Env] lines for editing bgmod.conf directly"));
                gov_body.append(&copy_env);
            }
            if !launch.changes.is_empty() {
                gov_body.append(&label(
                    &format!("Included: {}", launch.changes.join(" · ")),
                    "metadata",
                ));
            }
            gov_exp.set_child(Some(&gov_body));
            goverlay_box.append(&gov_exp);
        } else if let Some(env_block) = &launch.goverlay_env {
            let copy_env = copy_button_with_feedback(
                "Copy GOverlay [Env]",
                "copy-goverlay-env",
                env_block.clone(),
                "Copied GOverlay [Env]",
                true,
            );
            copy_env.set_hexpand(true);
            copy_env.set_tooltip_text(Some("Copy raw [Env] lines for editing bgmod.conf directly"));
            goverlay_box.append(&copy_env);

            let gov_exp = expander("Manual GOverlay checklist");
            let gov_body = gtk::Box::new(gtk::Orientation::Vertical, 8);
            gov_body.set_margin_top(6);
            let env_title = match (!has_primary, launch.launcher_label.as_deref()) {
                (true, Some(lbl)) => format!("{lbl} · GOverlay [Env]"),
                _ => "GOverlay [Env]".to_owned(),
            };
            gov_body.append(&code_preview_block(&env_title, env_block));
            if !launch.changes.is_empty() {
                gov_body.append(&label(
                    &format!("Included: {}", launch.changes.join(" · ")),
                    "metadata",
                ));
            }
            gov_exp.set_child(Some(&gov_body));
            goverlay_box.append(&gov_exp);
        }

        goverlay_box.set_visible(default_goverlay);
        card.append(&goverlay_box);
        goverlay_box_opt = Some(goverlay_box);
    }

    if let (Some((primary_btn, goverlay_btn)), Some(p_box), Some(g_box)) =
        (mode_buttons, primary_box_opt, goverlay_box_opt)
    {
        if default_goverlay {
            goverlay_btn.set_active(true);
        } else {
            primary_btn.set_active(true);
        }
        let mode_key = game_key.to_owned();
        goverlay_btn.connect_toggled(move |btn| {
            let active = btn.is_active();
            p_box.set_visible(!active);
            g_box.set_visible(active);
            if let Some(modes) = &saved_modes {
                modes.borrow_mut().insert(mode_key.clone(), active);
            }
        });
    } else if !has_primary && !has_goverlay && !launch.changes.is_empty() {
        card.append(&label(
            &format!("Included: {}", launch.changes.join(" · ")),
            "metadata",
        ));
    }

    card
}

fn code_preview_block(caption: &str, text: &str) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let heading = label(caption, "caption");
    heading.add_css_class("dim-label");
    section.append(&heading);

    let frame = gtk::Box::new(gtk::Orientation::Vertical, 4);
    frame.add_css_class("gsa-code-block");
    let preview = label(text, "monospace");
    preview.set_selectable(true);
    preview.set_wrap(true);
    preview.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    preview.set_hexpand(true);
    frame.append(&preview);
    section.append(&frame);
    section
}

fn copy_button_with_feedback(
    caption: &str,
    widget_name: &str,
    payload: String,
    toast_text: &'static str,
    primary: bool,
) -> gtk::Button {
    let button = gtk::Button::with_label(caption);
    button.set_widget_name(widget_name);
    if primary {
        button.add_css_class("suggested-action");
    }
    button.connect_clicked(move |btn| {
        btn.clipboard().set_text(&payload);
        show_toast(btn, toast_text);
        btn.announce(toast_text, gtk::AccessibleAnnouncementPriority::Medium);
    });
    button
}

fn goverlay_copy_button(
    caption: &str,
    widget_name: &str,
    payload: String,
    toast_msg: String,
    tooltip: &str,
) -> gtk::Button {
    let button = gtk::Button::with_label(caption);
    button.set_widget_name(widget_name);
    button.add_css_class("gsa-goverlay-copy");
    button.set_tooltip_text(Some(tooltip));
    button.connect_clicked(move |btn| {
        btn.clipboard().set_text(&payload);
        show_toast(btn, &toast_msg);
        btn.announce(&toast_msg, gtk::AccessibleAnnouncementPriority::Medium);
    });
    button
}

fn goverlay_item_row(item: &GoverlayItem) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Vertical, 4);
    row.add_css_class("gsa-goverlay-row");

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let assignment = match &item.value {
        Some(val) => format!("{}={val}", item.name),
        None => item.name.clone(),
    };
    let (headline_text, sub_text, chip_text, chip_class) = match item.control {
        GoverlayControlKind::PremadeToggle { location } => (
            format!("{} · {location}", item.action.toggle_verb()),
            Some(assignment.clone()),
            "Built-in toggle",
            "gsa-good",
        ),
        GoverlayControlKind::CustomVariable => {
            let title = match (&item.value, item.action) {
                (Some(val), GoverlayAction::Enable | GoverlayAction::Keep) => {
                    format!("{} {}={val}", item.action.variable_verb(), item.name)
                }
                _ => format!("{} {}", item.action.variable_verb(), item.name),
            };
            (title, None, "Custom variable", "gsa-medium")
        }
    };

    let headline = label(
        &headline_text,
        if item.control.is_premade() {
            "gsa-card-action"
        } else {
            "gsa-assignment"
        },
    );
    headline.set_hexpand(true);
    top.append(&headline);

    let chip = label(chip_text, "gsa-diag-chip");
    chip.add_css_class(chip_class);
    chip.set_valign(gtk::Align::Start);
    chip.set_wrap(false);
    top.append(&chip);
    row.append(&top);

    if let Some(sub) = sub_text {
        row.append(&label(&sub, "metadata"));
    }

    if !item.control.is_premade() && item.action != GoverlayAction::Disable {
        let copy_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        copy_row.set_halign(gtk::Align::Start);
        copy_row.append(&goverlay_copy_button(
            "Copy KEY=VALUE",
            &format!("copy-goverlay-pair-{}", item.name),
            assignment.clone(),
            format!("Copied {assignment}"),
            "Copy KEY=VALUE to paste into GOverlay's Add Environment Variable dialog",
        ));
        row.append(&copy_row);
    }

    row
}

fn goverlay_scope_section(
    heading_text: &str,
    chip_class: &str,
    note: &str,
    items: &[&GoverlayItem],
) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let pill = label(heading_text, "gsa-diag-chip");
    if !chip_class.is_empty() {
        pill.add_css_class(chip_class);
    }
    pill.set_valign(gtk::Align::Center);
    pill.set_wrap(false);
    header.append(&pill);
    if !note.is_empty() {
        let hint = label(note, "metadata");
        hint.set_hexpand(true);
        hint.set_valign(gtk::Align::Center);
        header.append(&hint);
    }
    section.append(&header);

    for item in items {
        section.append(&goverlay_item_row(item));
    }
    section
}

fn goverlay_setup_guide(items: &[GoverlayItem]) -> gtk::Box {
    let guide = gtk::Box::new(gtk::Orientation::Vertical, 10);
    guide.set_widget_name("goverlay-setup-guide");
    guide.add_css_class("gsa-goverlay-guide");

    let title = label("GOverlay setup", "gsa-value-caption");
    guide.append(&title);

    let global: Vec<&GoverlayItem> = items
        .iter()
        .filter(|it| it.scope == GoverlayScopeAdvice::GlobalDefault)
        .collect();
    let per_game: Vec<&GoverlayItem> = items
        .iter()
        .filter(|it| it.scope == GoverlayScopeAdvice::PerGameOnly)
        .collect();

    if !global.is_empty() {
        guide.append(&goverlay_scope_section(
            "Global profile (most games)",
            "gsa-accent",
            "Set once globally; turn off per game if needed.",
            &global,
        ));
    }
    if !per_game.is_empty() {
        guide.append(&goverlay_scope_section(
            "This game only (per-game profile)",
            "",
            "Per-game profiles do not inherit Global [Env].",
            &per_game,
        ));
    }

    guide
}
