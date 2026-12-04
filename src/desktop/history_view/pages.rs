use super::*;
use crate::{
    model::AnalysisStatus,
    workspace::history::{ComparisonView, DifferenceArea, SavedView},
};

pub(super) fn date(ms: u64) -> String {
    i64::try_from(ms / 1000)
        .ok()
        .and_then(|seconds| glib::DateTime::from_unix_local(seconds).ok())
        .and_then(|time| time.format("%d %b %Y · %H:%M:%S %Z").ok())
        .map_or_else(
            || "Capture time unavailable".into(),
            |value| value.to_string(),
        )
}
fn status(value: AnalysisStatus) -> &'static str {
    match value {
        AnalysisStatus::Completed => "Completed assessment",
        AnalysisStatus::Partial => "Partial result",
        AnalysisStatus::Blocked => "Assessment blocked",
        AnalysisStatus::Aborted => "Interrupted assessment",
        AnalysisStatus::Failed => "Assessment failed",
    }
}
fn pair(before: &str, after: &str) -> gtk::FlowBox {
    let values = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .focusable(false)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .column_spacing(12)
        .row_spacing(12)
        .homogeneous(true)
        .build();
    for (title, text) in [("Earlier", before), ("Later", after)] {
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 6);
        cell.add_css_class("gsa-value-cell");
        cell.append(&label(title, "metadata"));
        let value = label(text, "gsa-value");
        value.set_selectable(true);
        cell.append(&value);
        settings_view::flow_item(&values, &cell);
    }
    values
}
fn compact(value: &str) -> String {
    value
        .lines()
        .map(|line| {
            if let Some(hash) = line.strip_prefix("SHA-256 ")
                && hash.len() == 64
            {
                format!("SHA-256 {}…", &hash[..12])
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl HistoryView {
    fn reset(&self, title: &str, list: bool, saved: bool) {
        self.checks.borrow_mut().clear();
        clear(&self.content);
        self.saved_page.set(saved);
        self.sync_content_margins();
        self.dialog.set_title(title);
        self.back.set_visible(!list);
        self.scroll.vadjustment().set_value(0.0);
    }
    pub(super) fn message(&self, title: &str, body: &str) {
        self.reset(title, false, false);
        self.content.append(&heading(title, "heading", 1));
        self.content.append(&label(body, "body"));
    }
    pub(super) fn render_list(self: &Rc<Self>) {
        self.reset("Saved assessments", true, false);
        let entries = self.entries.borrow().clone();
        self.selected
            .borrow_mut()
            .retain(|id| entries.iter().any(|e| &e.id == id));
        self.content
            .append(&heading("Saved assessments", "title-2", 1));
        if !self.all_games.get()
            && let Some((installation, _)) = self.context.borrow().as_ref()
        {
            self.content
                .append(&label(&installation.title, "gsa-setting-title"));
        }
        self.content.append(&label("Local copies · newest capture first. Open a result, or select two to compare the recorded setup.", "dim-label"));
        if entries.is_empty() {
            self.content.append(&super::empty_state(
                "document-open-recent-symbolic",
                "No saved assessments yet",
                "Close history, assess this game, then choose Save assessment. Results are kept only when you save them.",
                gtk::Widget::NONE,
            ));
            return;
        }
        self.content.append(&self.compare);
        self.compare.set_halign(gtk::Align::Start);
        for entry in entries.iter().take(self.visible.get()) {
            let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
            card.add_css_class("card");
            card.add_css_class("gsa-history-entry");
            let check = gtk::CheckButton::with_label(&date(entry.finished_unix_ms));
            check.set_active(self.selected.borrow().contains(&entry.id));
            check.update_property(&[Property::Description(
                "Select this saved assessment for comparison",
            )]);
            if self.all_games.get() {
                card.append(&label(
                    &self.game_title(&entry.key.game.to_string()),
                    "gsa-setting-title",
                ));
            }
            card.append(&check);
            let subtitle = label(
                &format!("{} · {}", status(entry.status), &entry.id.to_string()[..10]),
                "caption",
            );
            subtitle.add_css_class("dim-label");
            card.append(&subtitle);
            let open = gtk::Button::with_label("Open saved assessment");
            open.update_property(&[Property::Description(&format!(
                "Open assessment captured {}",
                date(entry.finished_unix_ms)
            ))]);
            let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            actions.set_halign(gtk::Align::Start);
            self.action_orientation
                .bind_property("orientation", &actions, "orientation")
                .sync_create()
                .build();
            actions.append(&open);
            let remove = gtk::Button::with_label("Remove");
            remove.set_widget_name("remove-saved-assessment");
            remove.update_property(&[Property::Description(&format!(
                "Remove assessment captured {}",
                date(entry.finished_unix_ms)
            ))]);
            actions.append(&remove);
            card.append(&actions);
            let weak = Rc::downgrade(self);
            let id = entry.id.clone();
            let time = entry.finished_unix_ms;
            remove.connect_clicked(move |_| {
                if let Some(v) = weak.upgrade() {
                    v.confirm_removal(id.clone(), time);
                }
            });
            let weak = Rc::downgrade(self);
            let id = entry.id.clone();
            open.connect_clicked(move |_| {
                if let Some(v) = weak.upgrade() {
                    v.request(Operation::Load(id.clone()), None);
                }
            });
            let weak = Rc::downgrade(self);
            let id = entry.id.clone();
            check.connect_toggled(move |check| {
                if let Some(v) = weak.upgrade() {
                    if check.is_active() {
                        v.selected.borrow_mut().insert(id.clone());
                    } else {
                        v.selected.borrow_mut().remove(&id);
                    }
                    v.selection_sensitivity();
                }
            });
            self.checks.borrow_mut().push((entry.id.clone(), check));
            self.content.append(&card);
        }
        if entries.len() > self.visible.get() {
            let more = gtk::Button::with_label("Show older assessments");
            let weak = Rc::downgrade(self);
            more.connect_clicked(move |_| {
                if let Some(v) = weak.upgrade() {
                    let y = v.scroll.vadjustment().value();
                    v.visible.set(v.visible.get().saturating_add(50));
                    v.render_list();
                    v.scroll.vadjustment().set_value(y);
                }
            });
            self.content.append(&more);
        }
        self.selection_sensitivity();
    }
    fn selection_sensitivity(&self) {
        let selected = self.selected.borrow().clone();
        let owner = selected.first().and_then(|id| self.owner(id));
        for (id, check) in self.checks.borrow().iter() {
            check.set_sensitive(
                selected.contains(id)
                    || (selected.len() < 2
                        && owner
                            .as_ref()
                            .is_none_or(|key| self.owner(id).as_ref() == Some(key))),
            );
        }
        self.compare
            .set_label(&format!("Compare selected ({}/2)", selected.len()));
        self.sensitivity();
    }
    pub(super) fn render_saved(self: &Rc<Self>, saved: SavedView) {
        self.reset("Saved assessment", false, true);
        let header = gtk::Box::new(gtk::Orientation::Vertical, 16);
        self.saved_margins
            .bind_property("margin-start", &header, "margin-start")
            .sync_create()
            .build();
        self.saved_margins
            .bind_property("margin-start", &header, "margin-end")
            .sync_create()
            .build();
        header.append(&heading(&saved.report.installation.title, "title-2", 1));
        header.append(&label(
            &format!(
                "{} · Captured {} · {}",
                saved.report.game_subtitle(),
                date(saved.finished_ms),
                saved.report.status
            ),
            "dim-label",
        ));
        header.append(
            &adw::Banner::builder()
                .title("Historical result · current setup has not been checked")
                .use_markup(false)
                .revealed(true)
                .build(),
        );
        header.append(&label("Settings and advice reflect this saved attempt. Run a new assessment before deciding what to change now.", "body"));
        if saved.report.finalizable()
            && saved.report.analysis_status() == crate::model::AnalysisStatus::Partial
        {
            header.append(&label(&saved.report.explanation, "body"));
        }
        if !saved.report.finalizable() {
            let notice = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            notice.add_css_class("card");
            notice.add_css_class("gsa-notice-card");
            let icon = gtk::Image::from_icon_name("dialog-warning-symbolic");
            icon.set_valign(gtk::Align::Start);
            notice.append(&icon);
            let message = label(
                "This saved attempt did not finish. Advice is withheld. Close history and assess the game again for current advice.",
                "body",
            );
            message.set_hexpand(true);
            notice.append(&message);
            header.append(&notice);
        }
        let mut evidence = EvidenceRow { id: format!("saved:{}", saved.id), title: "Saved assessment details".into(), facts: vec![
            format!("Capture started: {}\nCapture finished: {}", date(saved.started_ms), date(saved.finished_ms)),
            format!("{}\n{}\n{}", saved.report.installation.title, saved.report.status, saved.report.guard),
            format!("Snapshot ID: {}", saved.id),
            "This is the original saved result. Opening it does not collect current settings or reassess it with newer advice.".into(),
        ]};
        if let Some(recovery) = saved.report.recovery {
            evidence.facts.push(recovery.into());
        }
        if let Some(insight) = saved.report.insight_detail() {
            evidence.facts.push(insight);
        }
        let actions = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .focusable(false)
            .halign(gtk::Align::Start)
            .min_children_per_line(1)
            .max_children_per_line(3)
            .column_spacing(8)
            .row_spacing(8)
            .build();
        let inspect = gtk::ToggleButton::with_label("Inspect");
        inspect.set_widget_name("history-inspect-toggle");
        inspect.set_tooltip_text(Some(
            "Inspect diagnostics, all collected settings, and technical evidence",
        ));
        settings_view::flow_item(&actions, &inspect);
        let metadata = gtk::Button::with_label("Saved assessment details");
        let weak = Rc::downgrade(self);
        metadata.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.detail.show(
                    &detail_view::DetailContent::Evidence(evidence.clone()),
                    &v.content,
                );
            }
        });
        settings_view::flow_item(&actions, &metadata);
        let remove = gtk::Button::with_label("Remove saved assessment");
        remove.set_tooltip_text(Some(
            "Remove this local copy after confirmation. Your current result is kept.",
        ));
        let weak = Rc::downgrade(self);
        remove.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.confirm_removal(saved.id.clone(), saved.finished_ms);
            }
        });
        settings_view::flow_item(&actions, &remove);
        header.append(&actions);
        self.content.append(&header);
        let settings = Rc::new(settings_view::SettingsView::new());
        let weak = Rc::downgrade(self);
        settings.render(&saved.report, move |content| {
            if let Some(v) = weak.upgrade() {
                v.detail.show(&content, &v.content);
            }
        });
        let syncing = Rc::new(Cell::new(false));
        let settings_for_toggle = settings.clone();
        let syncing_for_toggle = syncing.clone();
        inspect.connect_toggled(move |btn| {
            if syncing_for_toggle.get() {
                return;
            }
            if settings_for_toggle.is_inspect_mode() != btn.is_active() {
                syncing_for_toggle.set(true);
                settings_for_toggle.set_inspect_mode(btn.is_active());
                syncing_for_toggle.set(false);
            }
        });
        let weak_inspect = inspect.downgrade();
        inspect.set_active(settings.is_inspect_mode());
        settings.connect_mode_changed(move |is_inspect| {
            if syncing.get() {
                return;
            }
            if let Some(btn) = weak_inspect.upgrade()
                && btn.is_active() != is_inspect
            {
                syncing.set(true);
                btn.set_active(is_inspect);
                syncing.set(false);
            }
        });
        self.content.append(&settings.root);
    }
    pub(super) fn render_comparison(self: &Rc<Self>, view: ComparisonView) {
        self.reset("Compare saved assessments", false, false);
        self.content.append(&heading("What changed?", "title-2", 1));
        self.content
            .append(&label(&view.title, "gsa-setting-title"));
        self.content.append(&pair(
            &format!("{}\n{}", date(view.before_ms), view.before_status),
            &format!("{}\n{}", date(view.after_ms), view.after_status),
        ));
        self.content.append(&label(
            "Recorded differences only · neither assessment describes your current setup.",
            "dim-label",
        ));
        if !view.complete {
            self.content.append(
                &adw::Banner::builder()
                    .title("An assessment did not finish. Missing evidence cannot establish that a setting changed.")
                    .use_markup(false)
                    .revealed(true)
                    .build(),
            );
        }
        if view.rows.is_empty() {
            self.content.append(&super::empty_state(
                "object-select-symbolic",
                "No recorded differences",
                "The saved setup, coverage and advice are the same in these two assessments.",
                gtk::Widget::NONE,
            ));
            return;
        }
        let names: Vec<_> = std::iter::once("All differences")
            .chain(DifferenceArea::ALL.iter().map(|a| a.label()))
            .collect();
        let filter = gtk::DropDown::from_strings(&names);
        filter.set_widget_name("history-area-filter");
        filter.update_property(&[Property::Label("Difference category")]);
        self.content
            .append(&label("Difference category", "caption"));
        self.content.append(&filter);
        let count = label(
            &format!("{} recorded differences", view.rows.len()),
            "dim-label",
        );
        self.content.append(&count);
        let mut cards = Vec::new();
        for difference in view.rows {
            let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
            card.add_css_class("card");
            card.add_css_class("gsa-history-change");
            card.set_widget_name("history-difference");
            card.append(&label(difference.area.label(), "metadata"));
            card.append(&heading(&difference.title, "gsa-assignment", 2));
            card.append(&pair(
                &compact(&difference.before),
                &compact(&difference.after),
            ));
            let details = gtk::Button::with_label("Comparison details");
            details.set_halign(gtk::Align::End);
            let weak = Rc::downgrade(self);
            details.connect_clicked(move |_| {
                if let Some(v) = weak.upgrade() {
                    v.detail.show(
                        &detail_view::DetailContent::Evidence(difference.detail.clone()),
                        &v.content,
                    );
                }
            });
            card.append(&details);
            self.content.append(&card);
            cards.push((difference.area, card));
        }
        filter.connect_selected_notify(move |filter| {
            let selected = filter
                .selected()
                .checked_sub(1)
                .and_then(|index| DifferenceArea::ALL.get(index as usize));
            let mut shown = 0;
            for (area, card) in &cards {
                let visible = selected.is_none_or(|selected| selected == area);
                card.set_visible(visible);
                shown += usize::from(visible);
            }
            count.set_label(&format!("{shown} of {} recorded differences", cards.len()));
        });
    }
}
