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

fn redacted_saved_summary(saved: &SavedView) -> String {
    let mut lines = vec![
        format!(
            "{} ({})",
            saved.report.installation.title,
            saved.report.game_subtitle()
        ),
        format!(
            "Captured: {} · Status: {}",
            date(saved.finished_ms),
            saved.report.status
        ),
        format!("Guard: {}", saved.report.guard),
        format!("Snapshot ID: {}", saved.id),
    ];
    if !saved.report.explanation.is_empty() {
        lines.push(format!("Summary: {}", saved.report.explanation));
    }
    let changes: Vec<String> = saved
        .report
        .suggested_changes()
        .map(|s| format!("- [{}] {}", s.priority.label(), s.headline(false)))
        .collect();
    if changes.is_empty() {
        lines.push("Suggested changes: none".to_owned());
    } else {
        lines.push(format!("Suggested changes ({}):", changes.len()));
        lines.extend(changes);
    }
    lines.join("\n")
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

        let filter_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let search_entry = gtk::SearchEntry::builder()
            .placeholder_text("Search saved assessments…")
            .hexpand(true)
            .build();
        search_entry.set_widget_name("history-search");
        search_entry.update_property(&[Property::Label("Search saved assessments")]);
        search_entry.set_text(&self.filter_query.borrow());
        filter_bar.append(&search_entry);

        let mut game_keys: Vec<(String, String)> = Vec::new();
        if self.all_games.get() {
            let mut seen = std::collections::BTreeSet::new();
            for entry in &entries {
                let k = entry.key.game.to_string();
                if seen.insert(k.clone()) {
                    game_keys.push((k.clone(), self.game_title(&k)));
                }
            }
            game_keys.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        }
        let game_filter = if game_keys.len() > 1 {
            let mut labels: Vec<&str> = vec!["All games"];
            labels.extend(game_keys.iter().map(|(_, title)| title.as_str()));
            let dd = gtk::DropDown::from_strings(&labels);
            dd.set_widget_name("history-game-filter");
            dd.update_property(&[Property::Label("Filter saved assessments by game")]);
            let selected_idx = self
                .filter_game
                .borrow()
                .as_ref()
                .and_then(|g| game_keys.iter().position(|(k, _)| k == g))
                .map_or(0, |i| (i + 1) as u32);
            dd.set_selected(selected_idx);
            filter_bar.append(&dd);
            Some(dd)
        } else {
            None
        };
        self.content.append(&filter_bar);

        let filter_status = label("", "dim-label");
        filter_status.set_visible(false);
        self.content.append(&filter_status);

        let no_matches = super::empty_state(
            "system-search-symbolic",
            "No matching saved assessments",
            "Try clearing the search query or selecting All games.",
            gtk::Widget::NONE,
        );
        no_matches.set_widget_name("history-no-matches");
        no_matches.set_visible(false);
        self.content.append(&no_matches);

        let mut card_rows: Vec<(String, String, gtk::Box)> = Vec::new();
        for entry in entries.iter().take(self.visible.get()) {
            let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
            card.add_css_class("card");
            card.add_css_class("gsa-history-entry");
            let date_str = date(entry.finished_unix_ms);
            let check = gtk::CheckButton::with_label(&date_str);
            check.set_active(self.selected.borrow().contains(&entry.id));
            check.update_property(&[Property::Description(
                "Select this saved assessment for comparison",
            )]);
            let game_key_str = entry.key.game.to_string();
            let game_title_str = self.game_title(&game_key_str);
            if self.all_games.get() {
                card.append(&label(&game_title_str, "gsa-setting-title"));
            }
            card.append(&check);
            let status_str = status(entry.status);
            let id_short = &entry.id.to_string()[..10];
            let subtitle = label(&format!("{status_str} · {id_short}"), "caption");
            subtitle.add_css_class("dim-label");
            card.append(&subtitle);
            let open = gtk::Button::with_label("Open saved assessment");
            open.update_property(&[Property::Description(&format!(
                "Open assessment captured {date_str}"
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
                "Remove assessment captured {date_str}"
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
            let haystack =
                format!("{game_title_str} {date_str} {status_str} {id_short}").to_ascii_lowercase();
            card_rows.push((game_key_str, haystack, card));
        }

        let card_rows = Rc::new(card_rows);
        let game_keys = Rc::new(game_keys);
        let apply_filter: Rc<dyn Fn()> = {
            let card_rows = card_rows.clone();
            let weak_self = Rc::downgrade(self);
            let status_w = filter_status.downgrade();
            let empty_w = no_matches.downgrade();
            Rc::new(move || {
                let Some(v) = weak_self.upgrade() else {
                    return;
                };
                let q = v.filter_query.borrow().trim().to_ascii_lowercase();
                let selected_game = v.filter_game.borrow().clone();
                let filtering = !q.is_empty() || selected_game.is_some();
                let mut shown = 0usize;
                for (gk, haystack, card) in card_rows.iter() {
                    let game_ok = selected_game.as_ref().is_none_or(|g| g == gk);
                    let query_ok =
                        q.is_empty() || q.split_whitespace().all(|term| haystack.contains(term));
                    let vis = game_ok && query_ok;
                    card.set_visible(vis);
                    if vis {
                        shown += 1;
                    }
                }
                if let Some(lbl) = status_w.upgrade() {
                    lbl.set_visible(filtering);
                    lbl.set_label(&format!(
                        "{shown} of {} saved assessments shown",
                        card_rows.len()
                    ));
                }
                if let Some(empty) = empty_w.upgrade() {
                    empty.set_visible(filtering && shown == 0);
                }
            })
        };
        apply_filter();
        {
            let weak_self = Rc::downgrade(self);
            let apply = apply_filter.clone();
            search_entry.connect_search_changed(move |entry| {
                if let Some(v) = weak_self.upgrade() {
                    *v.filter_query.borrow_mut() = entry.text().to_string();
                    apply();
                }
            });
        }
        if let Some(dd) = game_filter {
            let weak_self = Rc::downgrade(self);
            let gk = game_keys;
            let apply = apply_filter;
            dd.connect_selected_notify(move |dd| {
                if let Some(v) = weak_self.upgrade() {
                    let sel = dd.selected();
                    let next = sel
                        .checked_sub(1)
                        .and_then(|idx| gk.get(idx as usize))
                        .map(|(k, _)| k.clone());
                    *v.filter_game.borrow_mut() = next;
                    apply();
                }
            });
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
        let copy_summary = gtk::Button::with_label("Copy redacted summary");
        copy_summary.set_widget_name("history-copy-summary");
        copy_summary.update_property(&[Property::Label("Copy redacted summary")]);
        copy_summary.set_tooltip_text(Some(
            "Copy a privacy-safe redacted summary of this saved assessment to the clipboard.",
        ));
        let summary_text = redacted_saved_summary(&saved);
        copy_summary.connect_clicked(move |btn| {
            btn.clipboard().set_text(&summary_text);
            show_toast(btn, "Copied redacted summary");
            btn.announce(
                "Copied redacted summary",
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        });
        settings_view::flow_item(&actions, &copy_summary);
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
