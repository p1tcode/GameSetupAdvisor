//! Native cover library. Positions only locate objects; intents carry full keys.
mod covers;
mod launchers;
use super::{clear, column, label, scroll};
use crate::workspace::history::{LibraryAdvice, LibraryResult, LibraryResults};
use crate::{collection::Launcher, workspace::*};
use adw::prelude::*;
use gtk::{
    accessible::{Property, State},
    glib,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

type IntentHandler = Rc<RefCell<Option<Box<dyn Fn(SessionIntent)>>>>;
type RowButtons = Rc<RefCell<BTreeMap<String, glib::WeakRef<gtk::Button>>>>;

#[derive(Default)]
struct LibraryFilter {
    terms: Vec<String>,
    launcher: Option<Launcher>,
    changes_only: bool,
    results: LibraryResults,
}

impl LibraryFilter {
    fn matches(&self, row: &InstallationView) -> bool {
        self.matches_launcher(row) && self.matches_terms(row)
    }

    fn matches_launcher(&self, row: &InstallationView) -> bool {
        self.launcher
            .is_none_or(|source| launcher_label(source) == row.launcher)
    }

    fn matches_search(&self, row: &InstallationView) -> bool {
        if self.terms.is_empty() {
            return true;
        }
        let text = search_text(&format!(
            "{} {} {} {}",
            row.title,
            row.launcher,
            row.kind,
            row.manual_profile.as_deref().unwrap_or("")
        ));
        self.terms.iter().all(|term| text.contains(term))
    }

    fn has_suggested_changes(&self, row: &InstallationView) -> bool {
        self.results
            .get(&row.key)
            .is_some_and(LibraryResult::has_changes)
    }

    fn matches_terms(&self, row: &InstallationView) -> bool {
        if self.changes_only && !self.has_suggested_changes(row) {
            return false;
        }
        self.matches_search(row)
    }
}

struct LibrarySearch {
    root: gtk::Box,
    entry: gtk::SearchEntry,
    launchers: launchers::LauncherFilters,
    changes: gtk::CheckButton,
    changes_count: gtk::Label,
    history_notice: gtk::Label,
    filter: Rc<RefCell<LibraryFilter>>,
    predicate: gtk::CustomFilter,
    filtered: gtk::FilterListModel,
    count: gtk::Label,
    empty: gtk::Box,
    manual_section: gtk::Expander,
    manual_rows: Rc<RefCell<Vec<InstallationView>>>,
    buttons: RowButtons,
    previous_expansion: Cell<Option<bool>>,
}

impl LibrarySearch {
    fn new(
        model: &gtk::gio::ListStore,
        manual_section: &gtk::Expander,
        manual_rows: Rc<RefCell<Vec<InstallationView>>>,
        buttons: RowButtons,
    ) -> Rc<Self> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let entry = gtk::SearchEntry::builder()
            .placeholder_text("Search games, launchers or profiles")
            .hexpand(true)
            .build();
        entry.set_widget_name("library-search");
        entry.set_sensitive(false);
        entry.update_property(&[Property::Label("Search game library")]);
        root.append(&entry);
        let launchers = launchers::LauncherFilters::new();
        root.append(&launchers.row);
        let changes = gtk::CheckButton::new();
        changes.set_widget_name("library-changes-filter");
        changes.add_css_class("gsa-changes-filter");
        changes.set_valign(gtk::Align::Center);
        changes.update_property(&[Property::Label("Has suggested changes")]);
        changes.set_tooltip_text(Some(
            "Show games with reviewed edits in their latest assessment.",
        ));
        let changes_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        changes_box.append(&gtk::Label::new(Some("Has suggested changes")));
        let changes_count = gtk::Label::new(Some("0"));
        changes_count.set_widget_name("library-changes-count");
        changes_count.add_css_class("gsa-launcher-count");
        changes_box.append(&changes_count);
        changes.set_child(Some(&changes_box));
        launchers.append_control(&changes);
        let history_notice = label("", "caption");
        history_notice.add_css_class("dim-label");
        history_notice.set_visible(false);
        root.append(&history_notice);
        let count = label("", "caption");
        count.add_css_class("dim-label");
        count.set_widget_name("library-search-count");
        count.set_visible(false);
        root.append(&count);
        let reset = gtk::Button::with_label("Clear filters");
        reset.add_css_class("pill");
        reset.set_halign(gtk::Align::Center);
        let empty = super::empty_state(
            "system-search-symbolic",
            "No matching games",
            "Try clearing search terms or switching launcher filters.",
            Some(&reset),
        );
        empty.set_visible(false);
        empty.set_widget_name("library-no-matches");
        root.append(&empty);
        let filter = Rc::new(RefCell::new(LibraryFilter::default()));
        let criteria = filter.clone();
        let predicate = gtk::CustomFilter::new(move |object| {
            let row = object
                .downcast_ref::<glib::BoxedAnyObject>()
                .expect("installation");
            criteria.borrow().matches(&row.borrow::<InstallationView>())
        });
        let filtered = gtk::FilterListModel::new(Some(model.clone()), Some(predicate.clone()));
        let search = Rc::new(Self {
            root,
            entry,
            launchers,
            changes,
            changes_count,
            history_notice,
            filter,
            predicate,
            filtered,
            count,
            empty,
            manual_section: manual_section.clone(),
            manual_rows,
            buttons,
            previous_expansion: Cell::new(None),
        });
        let weak = Rc::downgrade(&search);
        search.entry.connect_changed(move |entry| {
            if let Some(search) = weak.upgrade() {
                search.filter.borrow_mut().terms = search_text(&entry.text())
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect();
                search.update_launcher_counts();
                search.refilter();
            }
        });
        search.entry.connect_stop_search(|entry| entry.set_text(""));
        let weak = Rc::downgrade(&search);
        search.changes.connect_toggled(move |button| {
            if let Some(search) = weak.upgrade() {
                search.filter.borrow_mut().changes_only = button.is_active();
                search.update_launcher_counts();
                search.refilter();
            }
        });
        let weak = Rc::downgrade(&search);
        search.launchers.connect_changed(move |launcher| {
            if let Some(search) = weak.upgrade() {
                search.filter.borrow_mut().launcher = launcher;
                search.update_changes_count();
                search.refilter();
            }
        });
        let weak = Rc::downgrade(&search);
        reset.connect_clicked(move |_| {
            if let Some(search) = weak.upgrade() {
                search.launchers.select_all();
                search.changes.set_active(false);
                search.entry.set_text("");
                search.entry.grab_focus();
            }
        });
        search
    }

    fn refilter(&self) {
        self.predicate.changed(gtk::FilterChange::Different);
        self.update();
    }

    fn update_changes_count(&self) {
        let mut with_changes = 0usize;
        let filter = self.filter.borrow();
        let mut visit = |row: &InstallationView| {
            if filter.matches_launcher(row)
                && filter.matches_search(row)
                && filter.has_suggested_changes(row)
            {
                with_changes += 1;
            }
        };
        let model = self.filtered.model().expect("installed games model");
        for index in 0..model.n_items() {
            if let Some(game) = model.item(index).and_downcast::<glib::BoxedAnyObject>() {
                visit(&game.borrow::<InstallationView>());
            }
        }
        self.manual_rows.borrow().iter().for_each(visit);
        drop(filter);
        self.changes_count.set_label(&with_changes.to_string());
        if with_changes > 0 {
            self.changes_count.add_css_class("gsa-changes-nonzero");
        } else {
            self.changes_count.remove_css_class("gsa-changes-nonzero");
        }
    }

    fn update_launcher_counts(&self) {
        let mut matches = BTreeMap::new();
        {
            let filter = self.filter.borrow();
            let mut count = |row: &InstallationView| {
                *matches.entry(row.launcher).or_insert(0) += usize::from(filter.matches_terms(row));
            };
            let model = self.filtered.model().expect("installed games model");
            for index in 0..model.n_items() {
                if let Some(game) = model.item(index).and_downcast::<glib::BoxedAnyObject>() {
                    count(&game.borrow::<InstallationView>());
                }
            }
            self.manual_rows.borrow().iter().for_each(count);
        }
        // Removing a launcher can select All and call back into the filter.
        self.launchers.update_counts(&matches);
        self.update_changes_count();
    }

    fn update(&self) {
        let filter = self.filter.borrow();
        let filtering =
            filter.changes_only || filter.launcher.is_some() || !filter.terms.is_empty();
        let mut profiles = 0;
        for row in self.manual_rows.borrow().iter() {
            let visible = filter.matches(row);
            profiles += usize::from(visible);
            if let Some(button) = self
                .buttons
                .borrow()
                .get(&row.key)
                .and_then(glib::WeakRef::upgrade)
            {
                button.set_visible(visible);
            }
        }
        self.manual_section.set_visible(profiles != 0);
        if let Some(card) = self.manual_section.parent() {
            card.set_visible(profiles != 0);
        }
        self.manual_section
            .set_label(Some(&format!("Saved manual profiles ({profiles})")));
        if filtering {
            if self.previous_expansion.get().is_none() {
                self.previous_expansion
                    .set(Some(self.manual_section.is_expanded()));
            }
            if profiles != 0 {
                self.manual_section.set_expanded(true);
            }
        } else if let Some(expanded) = self.previous_expansion.take() {
            self.manual_section.set_expanded(expanded);
        }
        let installations = self.filtered.n_items();
        self.count.set_visible(filtering);
        let games = format!(
            "{installations} installation{}",
            if installations == 1 { "" } else { "s" }
        );
        let saved = format!(
            "{profiles} saved profile{}",
            if profiles == 1 { "" } else { "s" }
        );
        self.count.set_label(&match filter.launcher {
            Some(Launcher::Manual) => saved,
            Some(_) => games,
            None => format!("{games} · {saved}"),
        });
        self.empty
            .set_visible(filtering && installations == 0 && profiles == 0);
    }
}

fn search_text(value: &str) -> String {
    glib::normalize(glib::casefold(value), glib::NormalizeMode::AllCompose).replace(['-', '_'], " ")
}

fn decorate_result(tile: &gtk::Box, button: &gtk::Button, result: Option<LibraryResult>) {
    if let Some(previous) = tile
        .last_child()
        .filter(|w| w.has_css_class("gsa-library-result"))
    {
        tile.remove(&previous);
    }
    let Some(result) = result else {
        button.update_property(&[Property::Description("")]);
        button.set_tooltip_text(None);
        return;
    };
    let title = match result.advice {
        LibraryAdvice::Changes(0) => "No suggested changes".into(),
        LibraryAdvice::Changes(1) => "1 suggested change".into(),
        LibraryAdvice::Changes(n) => format!("{n} suggested changes"),
        LibraryAdvice::Interrupted => "Assessment interrupted".into(),
        LibraryAdvice::Assessing => "Assessing…".into(),
    };
    let source = if result.saved {
        "Saved"
    } else {
        "This session"
    };
    let time = glib::DateTime::from_unix_local((result.captured_ms / 1000) as i64).ok();
    let stamp = time
        .as_ref()
        .and_then(|t| t.format("%d %b %Y").ok())
        .map_or_else(|| source.to_owned(), |d| format!("{source} · {d}"));
    let full = time
        .and_then(|t| t.format("%d %b %Y %H:%M:%S %Z").ok())
        .map_or_else(|| source.to_owned(), |d| format!("{source} · {d}"));
    let description = format!("{title}. {full}");
    button.update_property(&[Property::Description(&description)]);
    button.set_tooltip_text(Some(&description));
    let group = gtk::Box::new(gtk::Orientation::Vertical, 3);
    group.add_css_class("gsa-library-result");
    let badge = label(&title, "gsa-library-badge");
    badge.set_halign(gtk::Align::Start);
    if result.has_changes() {
        badge.add_css_class("needs-change");
    }
    group.append(&badge);
    group.append(&label(&stamp, "metadata"));
    tile.append(&group);
}

pub struct LibraryView {
    pub(super) assess_all: gtk::Button,
    pub(super) assess_stop: gtk::Button,
    pub(super) global_profile: gtk::Button,
    global_profile_label: gtk::Label,
    pub(super) global_gamescope: gtk::Button,
    global_gamescope_label: gtk::Label,
    pub(super) manage_profiles: gtk::Button,
    pub(super) history: gtk::Button,
    pub root: adw::Clamp,
    content: gtk::Box,
    batch_card: gtk::Box,
    batch_spinner: gtk::Spinner,
    batch_heading: gtk::Label,
    batch_progress: gtk::ProgressBar,
    batch_detail: gtk::Label,
    list: gtk::GridView,
    scroller: gtk::ScrolledWindow,
    empty_library: gtk::Box,
    generation: Cell<Option<AttemptToken>>,
    saved_results: RefCell<LibraryResults>,
    model: gtk::gio::ListStore,
    heading: gtk::Label,
    explanation: gtk::Label,
    coverage: gtk::Box,
    manual_section: gtk::Expander,
    manual_content: gtk::Box,
    manual_rows: Rc<RefCell<Vec<InstallationView>>>,
    search: Rc<LibrarySearch>,
    handler: IntentHandler,
    buttons: RowButtons,
}
impl Default for LibraryView {
    fn default() -> Self {
        Self::new()
    }
}
impl LibraryView {
    pub fn new() -> Self {
        let page = column();
        page.set_widget_name("library");
        page.update_property(&[Property::Label("Game library")]);
        page.set_spacing(12);
        let masthead = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let titles = gtk::Box::new(gtk::Orientation::Vertical, 4);
        titles.set_hexpand(true);
        titles.append(&super::heading("Game library", "title-1", 1));
        masthead.append(&titles);
        page.append(&masthead);
        let heading = label("Discovering games…", "dim-label");
        let explanation = label(
            "Looking for installations through supported launchers.",
            "body",
        );
        titles.append(&heading);
        let actions_wrap = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        actions_wrap.set_halign(gtk::Align::Start);
        actions_wrap.set_valign(gtk::Align::Center);
        let assess_all = gtk::Button::new();
        assess_all.set_widget_name("library-assess-all");
        assess_all.add_css_class("suggested-action");
        assess_all.add_css_class("gsa-library-primary");
        let assess_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        assess_row.append(&gtk::Image::from_icon_name("system-search-symbolic"));
        let assess_name = label("Assess all", "gsa-card-action");
        assess_name.set_wrap(false);
        assess_name.set_hexpand(true);
        assess_row.append(&assess_name);
        assess_all.set_child(Some(&assess_row));
        assess_all.update_property(&[Property::Label("Assess all")]);
        assess_all.set_tooltip_text(Some(
            "Assess every discovered game one at a time without launching any game or changing settings.",
        ));
        assess_all.set_sensitive(false);
        let primary_actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        primary_actions.set_halign(gtk::Align::Start);
        primary_actions.append(&assess_all);
        actions_wrap.append(&primary_actions);
        let tools = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        tools.set_halign(gtk::Align::Start);
        let shortcut = |caption: &str, icon: &str| {
            let button = gtk::Button::new();
            button.add_css_class("gsa-library-shortcut");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.append(&gtk::Image::from_icon_name(icon));
            let name = label(caption, "gsa-card-action");
            name.set_wrap(false);
            name.set_hexpand(true);
            row.append(&name);
            button.set_child(Some(&row));
            button.update_property(&[Property::Label(caption)]);
            tools.append(&button);
            button
        };
        let history = shortcut("Saved assessments", "document-open-recent-symbolic");
        let manage_profiles = shortcut("Manual folders", "folder-symbolic");
        manage_profiles.set_widget_name("manage-profiles");
        tools.set_valign(gtk::Align::Center);
        actions_wrap.append(&tools);
        masthead.append(&actions_wrap);
        page.append(&explanation);

        // Prominent Global launch & Gamescope shortcuts bar right on the main game list window
        let global_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        global_bar.add_css_class("gsa-global-shortcuts-bar");
        global_bar.set_widget_name("library-global-shortcuts");

        let global_profile = gtk::Button::new();
        global_profile.set_widget_name("library-global-profile");
        global_profile.add_css_class("gsa-library-shortcut");
        global_profile.add_css_class("gsa-global-tweaks-btn");
        let gp_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        gp_row.append(&gtk::Image::from_icon_name("preferences-system-symbolic"));
        let global_profile_label = label("Global Tweaks Profile", "gsa-card-action");
        global_profile_label.set_wrap(false);
        gp_row.append(&global_profile_label);
        global_profile.set_child(Some(&gp_row));
        global_profile.update_property(&[Property::Label("Global Tweaks Profile")]);
        global_profile.set_tooltip_text(Some(
            "Configure baseline gsa-run environment tweaks and wrappers shared across all games",
        ));
        global_bar.append(&global_profile);

        let global_gamescope = gtk::Button::new();
        global_gamescope.set_widget_name("library-global-gamescope");
        global_gamescope.add_css_class("gsa-library-shortcut");
        global_gamescope.add_css_class("gsa-global-gamescope-btn");
        let gs_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        gs_row.append(&gtk::Image::from_icon_name("video-display-symbolic"));
        let global_gamescope_label = label("Global Gamescope Config", "gsa-card-action");
        global_gamescope_label.set_wrap(false);
        gs_row.append(&global_gamescope_label);
        global_gamescope.set_child(Some(&gs_row));
        global_gamescope.update_property(&[Property::Label("Global Gamescope Config")]);
        global_gamescope.set_tooltip_text(Some(
            "Configure global Gamescope display, upscaling, and compositor defaults inherited by games",
        ));
        global_bar.append(&global_gamescope);

        let global_bar_hint = gtk::Label::builder()
            .label("Shared gsa-run baseline inherited by every game")
            .xalign(1.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(0)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        global_bar_hint.add_css_class("dim-label");
        global_bar_hint.add_css_class("caption");
        global_bar.append(&global_bar_hint);
        page.append(&global_bar);
        let batch_card = gtk::Box::new(gtk::Orientation::Vertical, 8);
        batch_card.set_widget_name("library-batch-status");
        batch_card.add_css_class("card");
        batch_card.add_css_class("gsa-batch-card");
        batch_card.set_visible(false);
        let batch_header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let batch_title_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        batch_title_row.set_hexpand(true);
        let batch_spinner = gtk::Spinner::new();
        let batch_heading = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .accessible_role(gtk::AccessibleRole::Status)
            .hexpand(true)
            .build();
        batch_heading.add_css_class("title-4");
        batch_title_row.append(&batch_spinner);
        batch_title_row.append(&batch_heading);
        let assess_stop = gtk::Button::with_label("Stop");
        assess_stop.set_widget_name("library-assess-stop");
        assess_stop.set_valign(gtk::Align::Center);
        assess_stop.set_halign(gtk::Align::Start);
        assess_stop.set_tooltip_text(Some("Stop after the current game finishes assessing"));
        batch_header.append(&batch_title_row);
        batch_header.append(&assess_stop);
        let batch_progress = gtk::ProgressBar::new();
        batch_progress.add_css_class("gsa-cap-bar");
        let batch_detail = label("", "metadata");
        batch_card.append(&batch_header);
        batch_card.append(&batch_progress);
        batch_card.append(&batch_detail);
        page.append(&batch_card);
        let model = gtk::gio::ListStore::new::<glib::BoxedAnyObject>();
        let buttons: RowButtons = Rc::default();
        let manual_section = super::expander("Saved manual profiles");
        manual_section.add_css_class("gsa-evidence");
        let manual_rows = Rc::new(RefCell::new(Vec::new()));
        let search = LibrarySearch::new(
            &model,
            &manual_section,
            manual_rows.clone(),
            buttons.clone(),
        );
        page.append(&search.root);
        let empty_library = super::empty_state(
            "input-gaming-symbolic",
            "No games found",
            "Installations discovered from Steam, Lutris, Heroic, Faugus, or Manual folders appear here.",
            gtk::Widget::NONE,
        );
        empty_library.set_visible(false);
        page.append(&empty_library);
        let selection = gtk::SingleSelection::builder()
            .model(&search.filtered)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let handler: IntentHandler = Rc::default();
        let factory = gtk::SignalListItemFactory::new();
        let focus_handler = handler.clone();
        factory.connect_setup(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            item.set_focusable(false);
            let button = gtk::Button::new();
            button.set_has_frame(false);
            button.set_hexpand(true);
            button.set_valign(gtk::Align::Start);
            button.add_css_class("gsa-game-card");
            button.set_action_target_value(Some(&0u32.to_variant()));
            button.set_action_name(Some("list.activate-item"));
            let weak_button = button.downgrade();
            item.connect_position_notify(move |item| {
                if let Some(button) = weak_button.upgrade() {
                    button.set_action_target_value(Some(&item.position().to_variant()));
                }
            });
            let focus = gtk::EventControllerFocus::new();
            let weak = item.downgrade();
            let handler = focus_handler.clone();
            focus.connect_enter(move |_| {
                if let Some(item) = weak.upgrade()
                    && let Some(object) = item.item().and_downcast::<glib::BoxedAnyObject>()
                    && let Some(handler) = handler.borrow().as_ref()
                {
                    handler(SessionIntent::Focus(
                        object.borrow::<InstallationView>().key.clone(),
                    ));
                }
            });
            button.add_controller(focus);
            item.set_child(Some(&button));
        });
        let bound_buttons = buttons.clone();
        let criteria = search.filter.clone();
        factory.connect_bind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            let object = item
                .item()
                .and_downcast::<glib::BoxedAnyObject>()
                .expect("installation");
            let installation = object.borrow::<InstallationView>();
            let button = item
                .child()
                .and_downcast::<gtk::Button>()
                .expect("row button");
            let text = installation.label();
            let tile = covers::tile(&installation);
            let result = criteria.borrow().results.get(&installation.key).copied();
            decorate_result(&tile, &button, result);
            button.set_child(Some(&tile));
            button.update_property(&[Property::Label(&text)]);
            button.set_action_target_value(Some(&item.position().to_variant()));
            bound_buttons
                .borrow_mut()
                .insert(installation.key.clone(), button.downgrade());
        });
        let unbound_buttons = buttons.clone();
        factory.connect_unbind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            if let Some(button) = item.child().and_downcast::<gtk::Button>() {
                button.set_child(gtk::Widget::NONE);
                if let Some(object) = item.item().and_downcast::<glib::BoxedAnyObject>() {
                    let row = object.borrow::<InstallationView>();
                    let mut bound = unbound_buttons.borrow_mut();
                    if bound
                        .get(&row.key)
                        .and_then(glib::WeakRef::upgrade)
                        .as_ref()
                        == Some(&button)
                    {
                        bound.remove(&row.key);
                    }
                }
            }
        });
        let list = gtk::GridView::new(Some(selection), Some(factory));
        list.set_min_columns(1);
        list.set_max_columns(5);
        list.set_single_click_activate(true);
        list.add_css_class("installations");
        list.update_property(&[Property::Label("Discovered installations")]);
        // A direct scroll child keeps GTK's tile recycling active for large libraries.
        let scroller = scroll(&list);
        scroller.set_min_content_height(80);
        scroller.set_visible(false);
        let weak_scroller = scroller.downgrade();
        search
            .filtered
            .connect_items_changed(move |model, _, _, _| {
                if let Some(scroller) = weak_scroller.upgrade() {
                    scroller.set_visible(model.n_items() > 0);
                }
            });
        page.append(&scroller);
        let footer = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let manual_card = gtk::Box::new(gtk::Orientation::Vertical, 6);
        manual_card.add_css_class("card");
        manual_card.add_css_class("gsa-evidence-card");
        let manual_content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        manual_content.set_margin_top(12);
        manual_section.set_child(Some(&manual_content));
        manual_section.set_visible(false);
        manual_card.set_visible(false);
        manual_card.append(&manual_section);
        footer.append(&manual_card);
        let coverage = gtk::Box::new(gtk::Orientation::Vertical, 8);
        coverage.set_widget_name("library-coverage");
        coverage.update_property(&[Property::Label("Discovery coverage")]);
        let coverage_card = gtk::Box::new(gtk::Orientation::Vertical, 6);
        coverage_card.add_css_class("card");
        coverage_card.add_css_class("gsa-evidence-card");
        let coverage_details = super::expander("Discovery coverage");
        coverage_details.add_css_class("gsa-evidence");
        coverage_details.set_child(Some(&coverage));
        coverage_card.append(&coverage_details);
        footer.append(&coverage_card);
        let footer_scroll = scroll(&footer);
        footer_scroll.set_vexpand(false);
        footer_scroll.set_propagate_natural_height(true);
        footer_scroll.set_max_content_height(420);
        page.append(&footer_scroll);
        let responsive = adw::BreakpointBin::builder()
            .width_request(300)
            .height_request(360)
            .child(&page)
            .build();
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            760.0,
            adw::LengthUnit::Sp,
        ));
        narrow.add_setter(
            &masthead,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        let compact_actions = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            500.0,
            adw::LengthUnit::Sp,
        ));
        compact_actions.add_setter(
            &masthead,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_actions.add_setter(
            &actions_wrap,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_actions.add_setter(
            &batch_header,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_actions.add_setter(
            &global_bar,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_actions.add_setter(&global_bar, "spacing", Some(&4i32.to_value()));
        compact_actions.add_setter(&page, "spacing", Some(&8i32.to_value()));
        compact_actions.add_setter(&global_bar_hint, "visible", Some(&false.to_value()));
        let compact_tools = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            378.0,
            adw::LengthUnit::Sp,
        ));
        compact_tools.add_setter(
            &masthead,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_tools.add_setter(
            &actions_wrap,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_tools.add_setter(
            &tools,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_tools.add_setter(
            &batch_header,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_tools.add_setter(
            &global_bar,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_tools.add_setter(&global_bar, "spacing", Some(&4i32.to_value()));
        compact_tools.add_setter(&page, "spacing", Some(&6i32.to_value()));
        compact_tools.add_setter(&global_bar_hint, "visible", Some(&false.to_value()));
        responsive.add_breakpoint(narrow);
        responsive.add_breakpoint(compact_actions);
        responsive.add_breakpoint(compact_tools);
        let root = super::clamp(&responsive);
        let activation_handler = handler.clone();
        let rows = search.filtered.clone();
        let adjustment = scroller.vadjustment();
        list.connect_activate(move |_, position| {
            if let Some(object) = rows.item(position).and_downcast::<glib::BoxedAnyObject>()
                && let Some(handler) = activation_handler.borrow().as_ref()
            {
                let key = object.borrow::<InstallationView>().key.clone();
                handler(SessionIntent::RememberLibrary(ViewAnchor {
                    focused_key: Some(key.clone()),
                    scroll_y: adjustment.value(),
                }));
                handler(SessionIntent::Activate(key));
            }
        });
        Self {
            root,
            assess_all,
            assess_stop,
            global_profile,
            global_profile_label,
            global_gamescope,
            global_gamescope_label,
            manage_profiles,
            history,
            content: page,
            batch_card,
            batch_spinner,
            batch_heading,
            batch_progress,
            batch_detail,
            list,
            scroller,
            empty_library,
            generation: Cell::new(None),
            saved_results: RefCell::new(LibraryResults::new()),
            model,
            heading,
            explanation,
            coverage,
            manual_section,
            manual_content,
            manual_rows,
            search,
            handler,
            buttons,
        }
    }
    pub(super) fn prepend_status(&self, status: &gtk::Box) {
        self.content.prepend(status);
    }
    pub(super) fn set_global_profile_count(&self, active_count: usize) {
        let text = if active_count > 0 {
            format!("Global Tweaks Profile ({active_count})")
        } else {
            "Global Tweaks Profile".into()
        };
        self.global_profile_label.set_label(&text);
    }
    pub(super) fn set_global_gamescope_status(&self, enabled: bool, has_defaults: bool) {
        let text = if enabled {
            "Global Gamescope Config · On"
        } else if has_defaults {
            "Global Gamescope Config · Defaults"
        } else {
            "Global Gamescope Config"
        };
        self.global_gamescope_label.set_label(text);
    }
    pub(super) fn render_batch(&self, progress: Option<&BatchProgress>, stage: Option<&str>) {
        let Some(progress) = progress else {
            self.batch_spinner.set_spinning(false);
            self.batch_spinner.update_state(&[State::Busy(false)]);
            self.batch_card.set_visible(false);
            return;
        };
        let heading = progress.heading();
        if self.batch_heading.label() != heading {
            self.batch_heading.set_label(&heading);
            self.batch_heading
                .update_property(&[Property::Label(&heading)]);
        }
        self.batch_progress.set_fraction(progress.fraction());
        self.batch_detail.set_label(&progress.detail(stage));
        self.assess_stop.set_sensitive(!progress.stopping);
        self.assess_stop.set_label(if progress.stopping {
            "Stopping…"
        } else {
            "Stop"
        });
        self.batch_spinner.set_spinning(true);
        self.batch_spinner.update_state(&[State::Busy(true)]);
        self.batch_card.set_visible(true);
    }
    pub fn connect_intent(&self, handler: impl Fn(SessionIntent) + 'static) {
        self.handler.replace(Some(Box::new(handler)));
    }
    pub(super) fn set_saved(&self, result: Result<LibraryResults, &'static str>) {
        self.search.history_notice.set_label(if result.is_err() {
            "Saved assessment badges are unavailable. Refresh the library to retry."
        } else {
            ""
        });
        self.search.history_notice.set_visible(result.is_err());
        self.saved_results.replace(result.unwrap_or_default());
    }
    pub fn render(&self, session: &WorkspaceSession) {
        // The pending library can receive focus before a searchable grid exists.
        self.root.set_focusable(session.discovery().is_none());
        // Do not replace stable row objects on navigation, progress or failed refresh.
        let automatic: Vec<_> = session
            .installations()
            .iter()
            .filter(|row| !row.is_manual())
            .collect();
        let manual: Vec<_> = session
            .installations()
            .iter()
            .filter(|row| row.is_manual())
            .cloned()
            .collect();
        let saved = self.saved_results.borrow();
        let results: LibraryResults = session
            .installations()
            .iter()
            .filter_map(|row| {
                let latest = session
                    .installation(&row.key)
                    .and_then(|s| s.latest_attempt.as_ref());
                LibraryResult::for_installation(latest, saved.get(&row.key).copied())
                    .map(|r| (row.key.clone(), r))
            })
            .collect();
        let old = std::mem::replace(&mut self.search.filter.borrow_mut().results, results);
        let changed = |key: &str| old.get(key) != self.search.filter.borrow().results.get(key);
        let unchanged = self.model.n_items() as usize == automatic.len()
            && automatic.iter().copied().enumerate().all(|(index, row)| {
                self.model
                    .item(index as u32)
                    .and_downcast::<glib::BoxedAnyObject>()
                    .is_some_and(|object| *object.borrow::<InstallationView>() == *row)
            });
        let refreshed = self.generation.replace(session.discovery_generation())
            != session.discovery_generation();
        let badges_changed = session.installations().iter().any(|r| changed(&r.key));
        if !unchanged || refreshed {
            let items: Vec<_> = automatic
                .into_iter()
                .map(|row| glib::BoxedAnyObject::new(row.clone()))
                .collect();
            self.model.splice(0, self.model.n_items(), &items);
        }
        let manual_changed = self.render_manual(&manual);
        if badges_changed {
            // Keep the cover and focusable button alive when a result arrives.
            // A recycled or newly visible card reads the latest result when bound.
            for row in session
                .installations()
                .iter()
                .filter(|row| changed(&row.key))
            {
                let button = self
                    .buttons
                    .borrow()
                    .get(&row.key)
                    .and_then(glib::WeakRef::upgrade);
                if let Some(button) = button
                    && let Some(tile) = button.child().and_downcast::<gtk::Box>()
                {
                    let result = self.search.filter.borrow().results.get(&row.key).copied();
                    decorate_result(&tile, &button, result);
                }
            }
        }
        if refreshed || !unchanged || manual_changed || badges_changed {
            self.search.update_launcher_counts();
        }
        if badges_changed && self.search.filter.borrow().changes_only {
            self.search.predicate.changed(gtk::FilterChange::Different);
        }
        self.search
            .entry
            .set_sensitive(session.discovery().is_some());
        self.search.update();
        let no_games = session.discovery_state() == DiscoveryState::Ready
            && self.model.n_items() == 0
            && manual.is_empty();
        self.empty_library.set_visible(no_games);
        self.heading.set_label(&session.heading());
        self.explanation.set_label(session.explanation());
        self.explanation.set_visible(
            !no_games
                && (session.discovery_state() != DiscoveryState::Ready
                    || self.model.n_items() == 0),
        );
        self.list.update_state(&[State::Busy(matches!(
            session.discovery_state(),
            DiscoveryState::Pending | DiscoveryState::Refreshing
        ))]);
        clear(&self.coverage);
        self.coverage
            .append(&super::heading("Discovery coverage", "title-4", 2));
        if let Some(view) = session.discovery() {
            let generation = session
                .discovery_generation()
                .expect("discovery generation")
                .0;
            let coverage_list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .build();
            coverage_list.add_css_class("boxed-list");
            let gen_title = format!(
                "Discovery result {generation}{}",
                if matches!(
                    session.discovery_state(),
                    DiscoveryState::Refreshing | DiscoveryState::RefreshFailed
                ) {
                    " · Previous discovery"
                } else {
                    ""
                }
            );
            let gen_row = super::action_row(
                &gen_title,
                Some(&format!("{} recorded discovery gaps", view.gaps.len())),
            );
            gen_row.set_activatable(false);
            gen_row.set_focusable(false);
            coverage_list.append(&gen_row);
            if view.gaps.is_empty() {
                let row = super::action_row(EMPTY_GAPS, None);
                row.set_activatable(false);
                row.set_focusable(false);
                coverage_list.append(&row);
            }
            for gap in &view.gaps {
                let row = super::action_row(
                    &format!("Gap {} · {:?} · {}", gap.index + 1, gap.area, gap.source),
                    Some(issue_text(gap.issue)),
                );
                row.set_activatable(false);
                row.set_focusable(false);
                coverage_list.append(&row);
            }
            let tools_row = super::action_row(
                &format!(
                    "{} support tools excluded from the game library",
                    view.excluded_support_tools
                ),
                Some(GAP_LIMIT),
            );
            tools_row.set_activatable(false);
            tools_row.set_focusable(false);
            coverage_list.append(&tools_row);
            if view.withheld_installations != 0 {
                let withheld_row = super::action_row(
                    &format!(
                        "{} installation identities could not be safely displayed or selected.",
                        view.withheld_installations
                    ),
                    None,
                );
                withheld_row.set_activatable(false);
                withheld_row.set_focusable(false);
                coverage_list.append(&withheld_row);
            }
            self.coverage.append(&coverage_list);

            self.coverage
                .append(&super::heading("Launcher integrations", "title-4", 2));
            let launchers_list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .build();
            launchers_list.add_css_class("boxed-list");
            for integration in &view.integrations {
                let row = super::action_row(
                    &format!(
                        "{} · {} · Policy: {}",
                        integration.label,
                        integration.detection_label(),
                        integration.policy_label()
                    ),
                    None,
                );
                row.set_activatable(false);
                row.set_focusable(false);
                launchers_list.append(&row);
            }
            self.coverage.append(&launchers_list);
        } else {
            self.coverage.append(&label(
                if session.discovery_state() == DiscoveryState::Pending {
                    "Discovery coverage is pending."
                } else {
                    "Discovery coverage is unavailable."
                },
                "body",
            ));
        }
        let retained = session.retained_unavailable();
        if !retained.is_empty() {
            self.coverage
                .append(&super::heading("Retained session results", "heading", 2));
            self.coverage.append(&label("These installations are unavailable. Earlier results are unchanged and can still be read. This session only.", "body"));
            for row in retained {
                let button = gtk::Button::new();
                let text = row.label();
                button.set_child(Some(&label(&text, "body")));
                button.update_property(&[Property::Label(&text)]);
                button.set_tooltip_text(Some(&text));
                let handler = self.handler.clone();
                button.connect_clicked(move |_| {
                    if let Some(handler) = handler.borrow().as_ref() {
                        handler(SessionIntent::Activate(row.key.clone()));
                    }
                });
                self.coverage.append(&button);
            }
        }
    }
    fn render_manual(&self, rows: &[InstallationView]) -> bool {
        if self.manual_rows.borrow().as_slice() == rows {
            return false;
        }
        for old in self.manual_rows.borrow().iter() {
            self.buttons.borrow_mut().remove(&old.key);
        }
        clear(&self.manual_content);
        self.manual_content.append(&label("Choose a profile to assess its game folder. Manual folders lets you edit or remove saved inputs.", "metadata"));
        for row in rows {
            let button = gtk::Button::new();
            let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
            content.append(&label(&row.title, "gsa-setting-title"));
            content.append(&launchers::tags(row));
            decorate_result(
                &content,
                &button,
                self.search.filter.borrow().results.get(&row.key).copied(),
            );
            button.set_child(Some(&content));
            button.update_property(&[Property::Label(&row.label())]);
            let key = row.key.clone();
            let handler = self.handler.clone();
            let scroller = self.scroller.clone();
            button.connect_clicked(move |_| {
                if let Some(handler) = handler.borrow().as_ref() {
                    handler(SessionIntent::RememberLibrary(ViewAnchor {
                        focused_key: Some(key.clone()),
                        scroll_y: scroller.vadjustment().value(),
                    }));
                    handler(SessionIntent::Activate(key.clone()));
                }
            });
            self.buttons
                .borrow_mut()
                .insert(row.key.clone(), button.downgrade());
            self.manual_content.append(&button);
        }
        self.manual_rows.replace(rows.to_vec());
        true
    }
    pub fn restore(&self, anchor: &ViewAnchor) {
        if self
            .manual_rows
            .borrow()
            .iter()
            .any(|row| Some(&row.key) == anchor.focused_key.as_ref())
        {
            self.manual_section.set_expanded(true);
        }
        let position = (0..self.search.filtered.n_items()).find(|position| {
            self.search
                .filtered
                .item(*position)
                .and_downcast::<glib::BoxedAnyObject>()
                .is_some_and(|object| {
                    anchor.focused_key.as_deref()
                        == Some(object.borrow::<InstallationView>().key.as_str())
                })
        });
        if let Some(position) = position {
            self.list
                .scroll_to(position, gtk::ListScrollFlags::FOCUS, None);
        } else if self.search.filtered.n_items() != 0 {
            self.list.grab_focus();
        } else if self.search.entry.is_sensitive() {
            self.search.entry.grab_focus();
        } else {
            self.heading.set_focusable(true);
            self.heading.grab_focus();
        }
        let adjustment = self.scroller.vadjustment();
        let value = anchor.scroll_y;
        let buttons = self.buttons.clone();
        let key = anchor.focused_key.clone();
        glib::idle_add_local_once(move || {
            // ListItem itself is deliberately non-focusable; restore the real
            // focusable action child after page visibility and row binding settle.
            let button = key
                .as_ref()
                .and_then(|key| buttons.borrow().get(key).and_then(glib::WeakRef::upgrade));
            if let Some(button) = button.filter(|button| button.is_visible()) {
                button.grab_focus();
            }
            adjustment.set_value(value);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(
        key: &str,
        title: &str,
        launcher: &'static str,
        kind: &'static str,
        manual_profile: Option<&str>,
    ) -> InstallationView {
        InstallationView {
            key: key.into(),
            title: title.into(),
            launcher,
            kind,
            manual_profile: manual_profile.map(str::to_owned),
            cover: None,
        }
    }

    #[test]
    fn search_text_normalizes_case_diacritics_and_separators() {
        assert_eq!(search_text("Cyber-Punk_2077"), "cyber punk 2077");
        assert_eq!(search_text("Observatory Ω"), "observatory ω");
        assert_eq!(search_text("Café_Racer-HD"), "café racer hd");
    }

    #[test]
    fn library_filter_matches_launcher_terms_profile_and_changes_only() {
        let steam_row = row(
            "steam-native-100-0123456789ab",
            "Cyber-Punk 2077",
            "Steam",
            "Native",
            None,
        );
        let lutris_row = row(
            "lutris-flatpak-0123456789ab",
            "Elden Ring",
            "Lutris",
            "Flatpak",
            None,
        );
        let manual_row = row(
            "manual-0123456789ab",
            "Witcher 3",
            "Manual",
            "Manual",
            Some("Low-Latency Profile"),
        );

        let mut results = LibraryResults::new();
        results.insert(
            steam_row.key.clone(),
            LibraryResult {
                advice: LibraryAdvice::Changes(2),
                captured_ms: 1000,
                saved: true,
            },
        );
        results.insert(
            lutris_row.key.clone(),
            LibraryResult {
                advice: LibraryAdvice::Changes(0),
                captured_ms: 2000,
                saved: true,
            },
        );
        results.insert(
            manual_row.key.clone(),
            LibraryResult {
                advice: LibraryAdvice::Interrupted,
                captured_ms: 3000,
                saved: false,
            },
        );

        let default_filter = LibraryFilter::default();
        assert!(default_filter.matches(&steam_row));
        assert!(default_filter.matches(&lutris_row));
        assert!(default_filter.matches(&manual_row));

        let launcher_filter = LibraryFilter {
            launcher: Some(Launcher::Lutris),
            ..Default::default()
        };
        assert!(!launcher_filter.matches(&steam_row));
        assert!(launcher_filter.matches(&lutris_row));
        assert!(!launcher_filter.matches(&manual_row));

        let terms_filter = LibraryFilter {
            terms: vec!["cyber".into(), "punk".into(), "native".into()],
            ..Default::default()
        };
        assert!(terms_filter.matches(&steam_row));
        assert!(!terms_filter.matches(&lutris_row));

        let profile_terms_filter = LibraryFilter {
            launcher: Some(Launcher::Manual),
            terms: vec!["low".into(), "latency".into()],
            ..Default::default()
        };
        assert!(!profile_terms_filter.matches(&steam_row));
        assert!(profile_terms_filter.matches(&manual_row));

        let changes_filter = LibraryFilter {
            changes_only: true,
            results,
            ..Default::default()
        };
        assert!(changes_filter.matches(&steam_row));
        assert!(!changes_filter.matches(&lutris_row));
        assert!(!changes_filter.matches(&manual_row));
    }
}
