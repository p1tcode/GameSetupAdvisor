//! Native cover library. Positions only locate objects; intents carry full keys.
pub(in crate::desktop) mod covers;
mod launchers;
use super::{clear, column, label, scroll};
use crate::{collection::Launcher, workspace::*};
use adw::prelude::*;
use gsa_workspace::history::{LibraryAdvice, LibraryResult, LibraryResults};
use gtk::{
    accessible::{Property, State},
    glib,
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

type IntentHandler = Rc<RefCell<Option<Rc<dyn Fn(SessionIntent)>>>>;
type RowButtons = Rc<RefCell<BTreeMap<String, glib::WeakRef<gtk::Button>>>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct GameProfileBadges {
    pub has_profile: bool,
    pub has_gamescope: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum LibrarySort {
    #[default]
    TitleAsc,
    NeedsChanges,
    RecentlyAssessed,
    HasProfile,
}

impl LibrarySort {
    pub const ALL: [Self; 4] = [
        Self::TitleAsc,
        Self::NeedsChanges,
        Self::RecentlyAssessed,
        Self::HasProfile,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::TitleAsc => "A–Z",
            Self::NeedsChanges => "Needs changes",
            Self::RecentlyAssessed => "Recently assessed",
            Self::HasProfile => "Has profile",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::TitleAsc => "az",
            Self::NeedsChanges => "needs_changes",
            Self::RecentlyAssessed => "recent",
            Self::HasProfile => "has_profile",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "needs_changes" => Self::NeedsChanges,
            "recent" => Self::RecentlyAssessed,
            "has_profile" => Self::HasProfile,
            _ => Self::TitleAsc,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum LibraryViewMode {
    #[default]
    Grid,
    Compact,
    List,
}

impl LibraryViewMode {
    pub const ALL: [Self; 3] = [Self::Grid, Self::Compact, Self::List];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Grid => "Grid",
            Self::Compact => "Compact",
            Self::List => "List",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Compact => "compact",
            Self::List => "list",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "compact" => Self::Compact,
            "list" => Self::List,
            _ => Self::Grid,
        }
    }

    pub const fn widget_name(self) -> &'static str {
        match self {
            Self::Grid => "library-view-grid",
            Self::Compact => "library-view-compact",
            Self::List => "library-view-list",
        }
    }

    pub const fn tooltip(self) -> &'static str {
        match self {
            Self::Grid => "Large cover grid view",
            Self::Compact => "Compact cover grid view",
            Self::List => "Compact list view with mini banners",
        }
    }
}

#[derive(Default)]
struct LibraryFilter {
    terms: Vec<String>,
    launcher: Option<Launcher>,
    changes_only: bool,
    results: LibraryResults,
    profile_badges: BTreeMap<String, GameProfileBadges>,
    sort: LibrarySort,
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

    fn compare_rows(&self, a: &InstallationView, b: &InstallationView) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let cmp_title = || {
            a.title
                .to_ascii_lowercase()
                .cmp(&b.title.to_ascii_lowercase())
                .then_with(|| a.title.cmp(&b.title))
                .then_with(|| a.key.cmp(&b.key))
        };
        match self.sort {
            LibrarySort::TitleAsc => cmp_title(),
            LibrarySort::NeedsChanges => {
                let score =
                    |row: &InstallationView| match self.results.get(&row.key).map(|r| r.advice) {
                        Some(LibraryAdvice::Changes(n)) if n > 0 => (2u8, n),
                        Some(LibraryAdvice::Changes(0)) => (1u8, 0),
                        _ => (0u8, 0),
                    };
                match score(b).cmp(&score(a)) {
                    Ordering::Equal => cmp_title(),
                    other => other,
                }
            }
            LibrarySort::RecentlyAssessed => {
                let ts = |row: &InstallationView| {
                    self.results.get(&row.key).map_or(0, |r| r.captured_ms)
                };
                match ts(b).cmp(&ts(a)) {
                    Ordering::Equal => cmp_title(),
                    other => other,
                }
            }
            LibrarySort::HasProfile => {
                let score = |row: &InstallationView| {
                    let b = self
                        .profile_badges
                        .get(&row.key)
                        .copied()
                        .unwrap_or_default();
                    (b.has_profile || b.has_gamescope, b.has_gamescope)
                };
                match score(b).cmp(&score(a)) {
                    Ordering::Equal => cmp_title(),
                    other => other,
                }
            }
        }
    }
}

type SortCallback = RefCell<Option<Rc<dyn Fn(LibrarySort)>>>;
type ViewModeCallback = Rc<RefCell<Option<Rc<dyn Fn(LibraryViewMode)>>>>;

struct LibrarySearch {
    top_bar: gtk::Box,
    search_row: gtk::Box,
    entry: gtk::SearchEntry,
    sort_dropdown: gtk::DropDown,
    view_mode_buttons: [gtk::ToggleButton; 3],
    launchers: launchers::LauncherFilters,
    changes: gtk::CheckButton,
    changes_count: gtk::Label,
    history_notice: gtk::Label,
    filter: Rc<RefCell<LibraryFilter>>,
    predicate: gtk::CustomFilter,
    filtered: gtk::FilterListModel,
    sorter: gtk::CustomSorter,
    sorted: gtk::SortListModel,
    count: gtk::Label,
    empty: gtk::Box,
    sort_callback: SortCallback,
    suppress_sort: Cell<bool>,
}

impl LibrarySearch {
    fn new(model: &gtk::gio::ListStore) -> Rc<Self> {
        let top_bar = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let search_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let entry = gtk::SearchEntry::builder()
            .placeholder_text("Search games or launchers…")
            .width_chars(10)
            .hexpand(true)
            .build();
        entry.set_widget_name("library-search");
        entry.set_sensitive(false);
        entry.update_property(&[Property::Label("Search game library")]);
        search_row.append(&entry);

        let controls_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        controls_row.set_valign(gtk::Align::Center);
        let sort_labels: Vec<&str> = LibrarySort::ALL.iter().map(|s| s.label()).collect();
        let sort_dropdown = gtk::DropDown::from_strings(&sort_labels);
        sort_dropdown.set_widget_name("library-sort");
        sort_dropdown.set_valign(gtk::Align::Center);
        sort_dropdown.set_tooltip_text(Some("Sort discovered games"));
        sort_dropdown.update_property(&[Property::Label("Sort game library")]);
        controls_row.append(&sort_dropdown);

        let view_switcher = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        view_switcher.add_css_class("linked");
        view_switcher.add_css_class("gsa-view-mode-group");
        view_switcher.set_valign(gtk::Align::Center);
        view_switcher.set_widget_name("library-view-switcher");
        let make_mode_btn = |mode: LibraryViewMode, group: Option<&gtk::ToggleButton>| {
            let btn = gtk::ToggleButton::with_label(mode.label());
            btn.set_widget_name(mode.widget_name());
            btn.add_css_class("gsa-view-mode-btn");
            btn.set_tooltip_text(Some(mode.tooltip()));
            btn.update_property(&[Property::Label(mode.tooltip())]);
            if let Some(g) = group {
                btn.set_group(Some(g));
            } else {
                btn.set_active(true);
            }
            view_switcher.append(&btn);
            btn
        };
        let btn_grid = make_mode_btn(LibraryViewMode::Grid, None);
        let btn_compact = make_mode_btn(LibraryViewMode::Compact, Some(&btn_grid));
        let btn_list = make_mode_btn(LibraryViewMode::List, Some(&btn_grid));
        let view_mode_buttons = [btn_grid, btn_compact, btn_list];
        controls_row.append(&view_switcher);

        search_row.append(&controls_row);
        top_bar.append(&search_row);

        let launchers = launchers::LauncherFilters::new();
        let changes = gtk::CheckButton::new();
        changes.set_widget_name("library-changes-filter");
        changes.add_css_class("gsa-rail-check");
        changes.set_valign(gtk::Align::Center);
        changes.update_property(&[Property::Label("Needs Changes")]);
        changes.set_tooltip_text(Some(
            "Show games with reviewed edits in their latest assessment.",
        ));
        let changes_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        changes_box.set_hexpand(true);
        let changes_lbl = gtk::Label::new(Some("Needs Changes"));
        changes_lbl.set_xalign(0.0);
        changes_lbl.set_hexpand(true);
        changes_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        changes_box.append(&changes_lbl);
        let changes_count = gtk::Label::new(Some("0"));
        changes_count.set_widget_name("library-changes-count");
        changes_count.add_css_class("gsa-rail-badge");
        changes_count.add_css_class("gsa-launcher-count");
        changes_box.append(&changes_count);
        changes.set_child(Some(&changes_box));
        launchers.append_primary_filter(&changes);

        let history_notice = label("", "caption");
        history_notice.add_css_class("dim-label");
        history_notice.set_visible(false);
        top_bar.append(&history_notice);

        let count = label("", "caption");
        count.add_css_class("dim-label");
        count.set_widget_name("library-search-count");
        count.set_visible(false);
        top_bar.append(&count);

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

        let filter = Rc::new(RefCell::new(LibraryFilter::default()));
        let criteria = filter.clone();
        let predicate = gtk::CustomFilter::new(move |object| {
            let Some(row) = object.downcast_ref::<glib::BoxedAnyObject>() else {
                return false;
            };
            criteria.borrow().matches(&row.borrow::<InstallationView>())
        });
        let filtered = gtk::FilterListModel::new(Some(model.clone()), Some(predicate.clone()));

        let sort_criteria = filter.clone();
        let sorter = gtk::CustomSorter::new(move |obj_a, obj_b| {
            let Some(a) = obj_a.downcast_ref::<glib::BoxedAnyObject>() else {
                return gtk::Ordering::Equal;
            };
            let Some(b) = obj_b.downcast_ref::<glib::BoxedAnyObject>() else {
                return gtk::Ordering::Equal;
            };
            let ord = sort_criteria.borrow().compare_rows(
                &a.borrow::<InstallationView>(),
                &b.borrow::<InstallationView>(),
            );
            match ord {
                std::cmp::Ordering::Less => gtk::Ordering::Smaller,
                std::cmp::Ordering::Equal => gtk::Ordering::Equal,
                std::cmp::Ordering::Greater => gtk::Ordering::Larger,
            }
        });
        let sorted = gtk::SortListModel::new(Some(filtered.clone()), Some(sorter.clone()));

        let search = Rc::new(Self {
            top_bar,
            search_row,
            entry,
            sort_dropdown,
            view_mode_buttons,
            launchers,
            changes,
            changes_count,
            history_notice,
            filter,
            predicate,
            filtered,
            sorter,
            sorted,
            count,
            empty,
            sort_callback: RefCell::new(None),
            suppress_sort: Cell::new(false),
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
        search.sort_dropdown.connect_selected_notify(move |dd| {
            if let Some(search) = weak.upgrade() {
                if search.suppress_sort.get() {
                    return;
                }
                let sort = LibrarySort::ALL
                    .get(dd.selected() as usize)
                    .copied()
                    .unwrap_or_default();
                search.filter.borrow_mut().sort = sort;
                search.sorter.changed(gtk::SorterChange::Different);
                let cb = search.sort_callback.borrow().clone();
                if let Some(cb) = cb {
                    cb(sort);
                }
            }
        });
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
        let Some(model) = self.filtered.model() else {
            return;
        };
        for index in 0..model.n_items() {
            if let Some(game) = model.item(index).and_downcast::<glib::BoxedAnyObject>() {
                visit(&game.borrow::<InstallationView>());
            }
        }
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
            let Some(model) = self.filtered.model() else {
                return;
            };
            for index in 0..model.n_items() {
                if let Some(game) = model.item(index).and_downcast::<glib::BoxedAnyObject>() {
                    count(&game.borrow::<InstallationView>());
                }
            }
        }
        self.launchers.update_counts(&matches);
        self.update_changes_count();
    }

    fn update(&self) {
        let filter = self.filter.borrow();
        let filtering =
            filter.changes_only || filter.launcher.is_some() || !filter.terms.is_empty();
        let installations = self.filtered.n_items();
        self.count.set_visible(filtering);
        let games = format!(
            "{installations} installation{}",
            if installations == 1 { "" } else { "s" }
        );
        self.count.set_label(&games);
        self.empty.set_visible(filtering && installations == 0);
    }
}

fn search_text(value: &str) -> String {
    glib::normalize(glib::casefold(value), glib::NormalizeMode::AllCompose).replace(['-', '_'], " ")
}

struct RecycledCard {
    button: gtk::Button,
    cover: covers::CoverSlot,
    title_lbl: gtk::Label,
    tags: launchers::CardTagsSlot,
    result_group: gtk::Box,
    result_badge: gtk::Label,
    result_stamp: gtk::Label,
    mode: LibraryViewMode,
}

impl RecycledCard {
    fn new(mode: LibraryViewMode) -> Self {
        match mode {
            LibraryViewMode::Grid => Self::new_card(false),
            LibraryViewMode::Compact => Self::new_card(true),
            LibraryViewMode::List => Self::new_list_row(),
        }
    }

    fn new_card(compact: bool) -> Self {
        let button = gtk::Button::new();
        button.set_has_frame(false);
        button.set_hexpand(true);
        button.set_vexpand(true);
        button.set_valign(gtk::Align::Fill);
        // Prevent left-click focus grabs from causing GtkGridView/GtkListBase to snap
        // back to its stale focus tracker (position 0) and jump scroll to the top.
        button.set_focus_on_click(false);
        button.add_css_class("gsa-game-card");
        if compact {
            button.add_css_class("gsa-game-card-compact");
        }

        let tile = gtk::Box::new(gtk::Orientation::Vertical, 0);
        tile.set_vexpand(true);
        tile.set_valign(gtk::Align::Fill);
        let cover = if compact {
            covers::CoverSlot::new_poster_compact()
        } else {
            covers::CoverSlot::new()
        };
        tile.append(&cover.box_);

        let card_body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card_body.add_css_class("gsa-game-card-body");
        if compact {
            card_body.add_css_class("gsa-game-card-body-compact");
        }
        card_body.set_vexpand(true);

        let caption = gtk::Box::new(gtk::Orientation::Vertical, if compact { 3 } else { 5 });
        caption.add_css_class("gsa-game-caption");
        let title_lbl = label("", "gsa-game-title");
        title_lbl.set_yalign(0.0);
        if compact {
            title_lbl.set_wrap(false);
            title_lbl.set_lines(1);
            title_lbl.set_width_chars(8);
            title_lbl.set_max_width_chars(12);
        } else {
            title_lbl.set_lines(2);
            title_lbl.set_max_width_chars(16);
        }
        title_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        caption.append(&title_lbl);

        let tags = if compact {
            launchers::CardTagsSlot::new_compact()
        } else {
            launchers::CardTagsSlot::new()
        };
        caption.append(&tags.row);
        card_body.append(&caption);

        let result_group = gtk::Box::new(gtk::Orientation::Vertical, if compact { 2 } else { 3 });
        result_group.add_css_class("gsa-library-result");
        result_group.set_vexpand(true);
        result_group.set_valign(gtk::Align::End);
        let result_badge = label("", "gsa-library-badge");
        result_badge.set_halign(gtk::Align::Start);
        let result_stamp = label("", "metadata");
        if compact {
            result_badge.set_wrap(false);
            result_badge.set_ellipsize(gtk::pango::EllipsizeMode::End);
            result_stamp.set_wrap(false);
            result_stamp.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
        result_group.append(&result_badge);
        result_group.append(&result_stamp);
        result_group.set_visible(false);
        card_body.append(&result_group);
        tile.append(&card_body);

        button.set_child(Some(&tile));
        Self {
            button,
            cover,
            title_lbl,
            tags,
            result_group,
            result_badge,
            result_stamp,
            mode: if compact {
                LibraryViewMode::Compact
            } else {
                LibraryViewMode::Grid
            },
        }
    }

    fn new_list_row() -> Self {
        let button = gtk::Button::new();
        button.set_has_frame(false);
        button.set_hexpand(true);
        button.set_vexpand(false);
        button.set_valign(gtk::Align::Center);
        button.set_focus_on_click(false);
        button.add_css_class("gsa-game-card");
        button.add_css_class("gsa-game-row");

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.add_css_class("gsa-game-row-inner");
        row.set_hexpand(true);
        row.set_valign(gtk::Align::Center);

        let cover = covers::CoverSlot::new_banner(80, 38);
        row.append(&cover.box_);

        let main_col = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        main_col.set_hexpand(true);
        main_col.set_valign(gtk::Align::Center);

        let title_lbl = label("", "gsa-game-row-title");
        title_lbl.set_wrap(false);
        title_lbl.set_lines(1);
        title_lbl.set_hexpand(true);
        title_lbl.set_valign(gtk::Align::Center);
        title_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        main_col.append(&title_lbl);

        let tags = launchers::CardTagsSlot::new();
        tags.row.set_valign(gtk::Align::Center);
        tags.row.set_halign(gtk::Align::Start);
        main_col.append(&tags.row);
        row.append(&main_col);

        let result_group = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        result_group.add_css_class("gsa-library-row-result");
        result_group.set_valign(gtk::Align::Center);
        result_group.set_halign(gtk::Align::End);
        let result_badge = label("Not assessed", "gsa-library-badge");
        result_badge.add_css_class("not-assessed");
        result_badge.set_wrap(false);
        result_badge.set_valign(gtk::Align::Center);
        let result_stamp = label("—", "metadata");
        result_stamp.add_css_class("gsa-row-stamp");
        result_stamp.set_wrap(false);
        result_stamp.set_xalign(1.0);
        result_stamp.set_width_chars(7);
        result_stamp.set_valign(gtk::Align::Center);
        result_group.append(&result_badge);
        result_group.append(&result_stamp);
        row.append(&result_group);

        let chevron = gtk::Image::from_icon_name("go-next-symbolic");
        chevron.add_css_class("dim-label");
        chevron.set_pixel_size(14);
        chevron.set_valign(gtk::Align::Center);
        row.append(&chevron);

        button.set_child(Some(&row));
        Self {
            button,
            cover,
            title_lbl,
            tags,
            result_group,
            result_badge,
            result_stamp,
            mode: LibraryViewMode::List,
        }
    }

    fn update_result(&self, result: Option<LibraryResult>) {
        let Some(result) = result else {
            self.button.update_property(&[Property::Description("")]);
            if self.mode == LibraryViewMode::List {
                self.result_badge.set_label("Not assessed");
                self.result_badge.remove_css_class("needs-change");
                self.result_badge.remove_css_class("up-to-date");
                self.result_badge.add_css_class("not-assessed");
                self.result_stamp.set_label("—");
                self.result_group.set_visible(true);
            } else {
                self.result_group.set_visible(false);
            }
            return;
        };
        let title = match (self.mode, result.advice) {
            (LibraryViewMode::Compact | LibraryViewMode::List, LibraryAdvice::Changes(0)) => {
                "Up to date".into()
            }
            (LibraryViewMode::Compact | LibraryViewMode::List, LibraryAdvice::Changes(1)) => {
                "1 change".into()
            }
            (LibraryViewMode::Compact | LibraryViewMode::List, LibraryAdvice::Changes(n)) => {
                format!("{n} changes")
            }
            (LibraryViewMode::Compact | LibraryViewMode::List, LibraryAdvice::Interrupted) => {
                "Interrupted".into()
            }
            (_, LibraryAdvice::Changes(0)) => "No suggested changes".into(),
            (_, LibraryAdvice::Changes(1)) => "1 suggested change".into(),
            (_, LibraryAdvice::Changes(n)) => format!("{n} suggested changes"),
            (_, LibraryAdvice::Interrupted) => "Assessment interrupted".into(),
            (_, LibraryAdvice::Assessing) => "Assessing…".into(),
        };
        let source = if result.saved {
            "Saved"
        } else {
            "This session"
        };
        let time = glib::DateTime::from_unix_local((result.captured_ms / 1000) as i64).ok();
        let stamp = if matches!(self.mode, LibraryViewMode::List | LibraryViewMode::Compact) {
            time.as_ref()
                .and_then(|t| t.format("%d %b").ok())
                .map_or_else(|| "—".to_owned(), |d| d.to_string())
        } else {
            time.as_ref()
                .and_then(|t| t.format("%d %b %Y").ok())
                .map_or_else(|| source.to_owned(), |d| format!("{source} · {d}"))
        };
        let full = time
            .and_then(|t| t.format("%d %b %Y %H:%M:%S %Z").ok())
            .map_or_else(|| source.to_owned(), |d| format!("{source} · {d}"));
        let description = format!("{title}. {full}");
        self.button
            .update_property(&[Property::Description(&description)]);
        self.result_badge.set_label(&title);
        self.result_badge.remove_css_class("needs-change");
        self.result_badge.remove_css_class("up-to-date");
        self.result_badge.remove_css_class("not-assessed");
        if result.has_changes() {
            self.result_badge.add_css_class("needs-change");
        } else if matches!(result.advice, LibraryAdvice::Changes(0)) {
            self.result_badge.add_css_class("up-to-date");
        } else if self.mode == LibraryViewMode::List {
            self.result_badge.add_css_class("not-assessed");
        }
        self.result_stamp.set_label(&stamp);
        self.result_group.set_visible(true);
    }

    fn bind(
        &self,
        installation: &InstallationView,
        cover_cache: &Rc<RefCell<covers::CoverCache>>,
        result: Option<LibraryResult>,
        badges: GameProfileBadges,
    ) {
        self.title_lbl.set_label(&installation.title);
        self.title_lbl.set_tooltip_text(Some(&installation.title));
        self.cover.bind(installation, cover_cache);
        self.tags
            .bind(installation, badges.has_profile, badges.has_gamescope);
        self.update_result(result);
        self.button
            .update_property(&[Property::Label(&installation.label())]);
    }
}

fn area_title(area: gsa_collect::collection::Area) -> &'static str {
    match area {
        gsa_collect::collection::Area::Discovery => "Discovery",
        gsa_collect::collection::Area::Launcher => "Launcher",
        gsa_collect::collection::Area::Runner => "Runner / compatibility",
        gsa_collect::collection::Area::Prefix => "Wine / Proton prefix",
        gsa_collect::collection::Area::Game => "Game settings",
        gsa_collect::collection::Area::System => "System / display",
        gsa_collect::collection::Area::Tools => "Tools / wrappers",
    }
}

pub(super) struct CoverageSnapshot {
    pub generation: u64,
    pub gaps: Vec<GapView>,
    pub excluded_support_tools: usize,
    pub withheld_installations: usize,
    pub integrations: Vec<IntegrationView>,
}

pub(super) struct LibraryRenderSnapshot {
    pub discovery_is_some: bool,
    pub discovery_state: DiscoveryState,
    pub discovery_generation: Option<AttemptToken>,
    pub heading: String,
    pub explanation: &'static str,
    pub has_steam_games: bool,
    pub results: LibraryResults,
    pub all_keys: Vec<String>,
    pub updated_installations: Option<Vec<InstallationView>>,
    pub coverage: Option<CoverageSnapshot>,
    pub retained_unavailable: Vec<InstallationView>,
}

pub struct LibraryView {
    pub(super) assess_all: gtk::Button,
    pub(super) assess_stop: gtk::Button,
    pub(super) global_profile: gtk::Button,
    global_profile_badge: gtk::Label,
    global_profile_active_count: Cell<usize>,
    global_profile_rec_count: Cell<usize>,
    pub(super) global_gamescope: gtk::Button,
    global_gamescope_dot: gtk::Box,
    global_gamescope_pill: gtk::Label,
    global_gamescope_status_wrap: gtk::Box,
    pub(super) steam_bulk_setup: gtk::Button,
    pub(super) history: gtk::Button,
    pub(super) coverage: gtk::Box,
    pub(super) coverage_dialog: adw::Dialog,
    pub(super) split: adw::OverlaySplitView,
    rail_refresh_slot: adw::Bin,
    rail_utils_slot: gtk::Box,
    pub root: gtk::Box,
    content: gtk::Box,
    batch_card: gtk::Box,
    batch_spinner: gtk::Spinner,
    batch_heading: gtk::Label,
    batch_progress: gtk::ProgressBar,
    batch_detail: gtk::Label,
    global_recs_bar: gtk::Box,
    global_recs_title: gtk::Label,
    global_recs_detail: gtk::Label,
    pub(super) global_recs_review: gtk::Button,
    list: gtk::GridView,
    grid_factory: gtk::SignalListItemFactory,
    compact_factory: gtk::SignalListItemFactory,
    list_factory: gtk::SignalListItemFactory,
    view_mode: Rc<Cell<LibraryViewMode>>,
    suppress_view_mode: Rc<Cell<bool>>,
    view_mode_callback: ViewModeCallback,
    scroller: gtk::ScrolledWindow,
    empty_library: gtk::Box,
    onboarding_card: gtk::Box,
    dismiss_onb: gtk::Button,
    onboarding_available: Cell<bool>,
    onboarding_dismissed: Rc<Cell<bool>>,
    generation: Cell<Option<AttemptToken>>,
    saved_results: RefCell<LibraryResults>,
    ignored_rules: RefCell<Rc<RefCell<super::ignored_rules::IgnoredRules>>>,
    model: gtk::gio::ListStore,
    heading: gtk::Label,
    explanation: gtk::Label,
    search: Rc<LibrarySearch>,
    handler: IntentHandler,
    buttons: RowButtons,
    cards: Rc<RefCell<std::collections::HashMap<gtk::Button, Rc<RecycledCard>>>>,
}

fn apply_view_mode_to_grid(
    grid: &gtk::GridView,
    mode: LibraryViewMode,
    grid_factory: &gtk::SignalListItemFactory,
    compact_factory: &gtk::SignalListItemFactory,
    list_factory: &gtk::SignalListItemFactory,
) {
    grid.remove_css_class("gsa-library-compact");
    grid.remove_css_class("gsa-library-list");
    match mode {
        LibraryViewMode::Grid => {
            grid.set_min_columns(1);
            grid.set_max_columns(5);
            grid.set_factory(Some(grid_factory));
        }
        LibraryViewMode::Compact => {
            grid.add_css_class("gsa-library-compact");
            grid.set_min_columns(2);
            grid.set_max_columns(9);
            grid.set_factory(Some(compact_factory));
        }
        LibraryViewMode::List => {
            grid.add_css_class("gsa-library-list");
            grid.set_min_columns(1);
            grid.set_max_columns(1);
            grid.set_factory(Some(list_factory));
        }
    }
}

impl Default for LibraryView {
    fn default() -> Self {
        Self::new()
    }
}

impl LibraryView {
    pub fn new() -> Self {
        let model = gtk::gio::ListStore::new::<glib::BoxedAnyObject>();
        let buttons: RowButtons = Rc::default();
        let cards: Rc<RefCell<std::collections::HashMap<gtk::Button, Rc<RecycledCard>>>> =
            Rc::default();
        let cover_cache: Rc<RefCell<covers::CoverCache>> = Rc::default();
        let search = LibrarySearch::new(&model);

        // ── Left Navigation Rail (Option 1 — matches Game Workspace & Global Profile) ──
        let rail = gtk::Box::new(gtk::Orientation::Vertical, 0);
        rail.add_css_class("gsa-nav-rail");
        rail.set_widget_name("library-nav-rail");
        rail.set_vexpand(true);

        // Top: Brand icon + GameSetupAdvisor + Refresh slot
        let rail_top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        rail_top.set_margin_top(14);
        rail_top.set_margin_bottom(12);
        rail_top.set_margin_start(14);
        rail_top.set_margin_end(10);
        let brand_icon_name = if gtk::gdk::Display::default()
            .map(|d| gtk::IconTheme::for_display(&d))
            .is_some_and(|theme| theme.has_icon("io.github.p1tcode.GameSetupAdvisor"))
        {
            "io.github.p1tcode.GameSetupAdvisor"
        } else {
            "input-gaming-symbolic"
        };
        let brand_icon = gtk::Image::from_icon_name(brand_icon_name);
        brand_icon.set_pixel_size(20);
        brand_icon.set_valign(gtk::Align::Center);
        rail_top.append(&brand_icon);
        let brand_lbl = label("GameSetupAdvisor", "gsa-rail-brand-title");
        brand_lbl.set_wrap(false);
        brand_lbl.set_hexpand(true);
        brand_lbl.set_valign(gtk::Align::Center);
        brand_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        rail_top.append(&brand_lbl);
        let rail_refresh_slot = adw::Bin::new();
        rail_refresh_slot.set_valign(gtk::Align::Center);
        rail_top.append(&rail_refresh_slot);
        rail.append(&rail_top);

        rail.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // Middle scrollable nav: LIBRARY filters + GLOBAL SETUP items
        let rail_nav = gtk::Box::new(gtk::Orientation::Vertical, 4);
        rail_nav.set_margin_top(10);
        rail_nav.set_margin_bottom(10);
        rail_nav.set_margin_start(10);
        rail_nav.set_margin_end(10);

        let lib_sec_lbl = label("LIBRARY", "gsa-rail-section-title");
        lib_sec_lbl.set_margin_start(6);
        lib_sec_lbl.set_margin_bottom(2);
        rail_nav.append(&lib_sec_lbl);
        rail_nav.append(&search.launchers.root);

        let global_sec_lbl = label("GLOBAL SETUP", "gsa-rail-section-title");
        global_sec_lbl.set_margin_start(6);
        global_sec_lbl.set_margin_top(12);
        global_sec_lbl.set_margin_bottom(2);
        rail_nav.append(&global_sec_lbl);

        let global_setup_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
        global_setup_box.set_widget_name("library-global-shortcuts");

        let global_profile = gtk::Button::new();
        global_profile.set_widget_name("library-global-profile");
        global_profile.add_css_class("flat");
        global_profile.add_css_class("gsa-rail-item");
        let gp_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let gp_icon = gtk::Image::from_icon_name("preferences-system-symbolic");
        gp_icon.set_pixel_size(16);
        gp_row.append(&gp_icon);
        let gp_lbl = label("Global Tweaks", "body");
        gp_lbl.set_wrap(false);
        gp_lbl.set_hexpand(true);
        gp_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        gp_row.append(&gp_lbl);
        let global_profile_badge = gtk::Label::new(None);
        global_profile_badge.add_css_class("gsa-rail-badge");
        global_profile_badge.set_valign(gtk::Align::Center);
        global_profile_badge.set_visible(false);
        gp_row.append(&global_profile_badge);
        global_profile.set_child(Some(&gp_row));
        global_profile.update_property(&[Property::Label("Global Tweaks Profile")]);
        global_profile.set_tooltip_text(Some(
            "Configure baseline gsa-run environment tweaks and wrappers shared across all games",
        ));
        global_setup_box.append(&global_profile);

        let global_gamescope = gtk::Button::new();
        global_gamescope.set_widget_name("library-global-gamescope");
        global_gamescope.add_css_class("flat");
        global_gamescope.add_css_class("gsa-rail-item");
        let gs_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let gs_icon = gtk::Image::from_icon_name("video-display-symbolic");
        gs_icon.set_pixel_size(16);
        gs_row.append(&gs_icon);
        let gs_lbl = label("Global Gamescope", "body");
        gs_lbl.set_wrap(false);
        gs_lbl.set_hexpand(true);
        gs_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        gs_row.append(&gs_lbl);
        let global_gamescope_status_wrap = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        global_gamescope_status_wrap.set_valign(gtk::Align::Center);
        let global_gamescope_dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        global_gamescope_dot.add_css_class("gsa-rail-green-dot");
        global_gamescope_dot.set_size_request(7, 7);
        global_gamescope_dot.set_valign(gtk::Align::Center);
        let global_gamescope_pill = gtk::Label::new(Some("On"));
        global_gamescope_pill.add_css_class("gsa-rail-on-pill");
        global_gamescope_status_wrap.append(&global_gamescope_dot);
        global_gamescope_status_wrap.append(&global_gamescope_pill);
        global_gamescope_status_wrap.set_visible(false);
        gs_row.append(&global_gamescope_status_wrap);
        global_gamescope.set_child(Some(&gs_row));
        global_gamescope.update_property(&[Property::Label("Global Gamescope Config")]);
        global_gamescope.set_tooltip_text(Some(
            "Configure global Gamescope display, upscaling, and compositor defaults inherited by games",
        ));
        global_setup_box.append(&global_gamescope);

        let history = gtk::Button::new();
        history.add_css_class("flat");
        history.add_css_class("gsa-rail-item");
        let hist_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let hist_icon = gtk::Image::from_icon_name("document-open-recent-symbolic");
        hist_icon.set_pixel_size(16);
        hist_row.append(&hist_icon);
        let hist_name = label("Saved assessments", "body");
        hist_name.set_wrap(false);
        hist_name.set_hexpand(true);
        hist_name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        hist_row.append(&hist_name);
        history.set_child(Some(&hist_row));
        history.update_property(&[Property::Label("Saved assessments")]);
        history.set_tooltip_text(Some("Browse and compare saved assessment snapshots"));
        global_setup_box.append(&history);

        let steam_bulk_setup = gtk::Button::new();
        steam_bulk_setup.set_widget_name("library-steam-bulk-setup");
        steam_bulk_setup.add_css_class("flat");
        steam_bulk_setup.add_css_class("gsa-rail-item");
        let sb_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let sb_icon = gtk::Image::from_icon_name("system-run-symbolic");
        sb_icon.set_pixel_size(16);
        sb_row.append(&sb_icon);
        let steam_bulk_label = label("Steam gsa-run Setup", "body");
        steam_bulk_label.set_wrap(false);
        steam_bulk_label.set_hexpand(true);
        steam_bulk_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        sb_row.append(&steam_bulk_label);
        steam_bulk_setup.set_child(Some(&sb_row));
        steam_bulk_setup
            .update_property(&[Property::Label("Enable gsa-run for selected Steam games")]);
        steam_bulk_setup.set_tooltip_text(Some(
            "Configure gsa-run LaunchOptions offline in Steam localconfig.vdf when Steam is closed",
        ));
        steam_bulk_setup.set_visible(false);
        global_setup_box.append(&steam_bulk_setup);

        rail_nav.append(&global_setup_box);

        let rail_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .vexpand(true)
            .focusable(false)
            .child(&rail_nav)
            .build();
        rail.append(&rail_scroll);

        rail.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // Bottom pinned footer: Assess all CTA + Preferences / Theme / About / Coverage strip
        let rail_bottom = gtk::Box::new(gtk::Orientation::Vertical, 8);
        rail_bottom.set_margin_top(12);
        rail_bottom.set_margin_bottom(12);
        rail_bottom.set_margin_start(12);
        rail_bottom.set_margin_end(12);

        let assess_all = gtk::Button::new();
        assess_all.set_widget_name("library-assess-all");
        assess_all.add_css_class("suggested-action");
        assess_all.set_hexpand(true);
        let assess_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        assess_row.set_halign(gtk::Align::Center);
        assess_row.append(&gtk::Image::from_icon_name("system-search-symbolic"));
        let assess_name = label("Assess all", "gsa-card-action");
        assess_name.set_wrap(false);
        assess_row.append(&assess_name);
        assess_all.set_child(Some(&assess_row));
        assess_all.update_property(&[Property::Label("Assess all")]);
        assess_all.set_tooltip_text(Some(
            "Refresh game discovery and assess every installed game one at a time without launching any game or changing settings.",
        ));
        assess_all.set_sensitive(false);
        rail_bottom.append(&assess_all);

        let rail_utils_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        rail_utils_row.add_css_class("gsa-rail-utils");
        let rail_utils_slot = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        rail_utils_row.append(&rail_utils_slot);
        let utils_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        utils_spacer.set_hexpand(true);
        rail_utils_row.append(&utils_spacer);
        let coverage_jump = gtk::Button::with_label("Coverage");
        coverage_jump.add_css_class("flat");
        coverage_jump.add_css_class("caption");
        coverage_jump.set_widget_name("rail-coverage-button");
        coverage_jump.set_tooltip_text(Some("Show discovery coverage & launcher integrations"));
        rail_utils_row.append(&coverage_jump);
        rail_bottom.append(&rail_utils_row);

        rail.append(&rail_bottom);

        // ── Main Right Content Canvas (starts immediately with Search + Sort + Covers) ──
        let page = column();
        page.set_widget_name("library");
        page.update_property(&[Property::Label("Game library")]);
        page.set_spacing(10);
        page.set_margin_top(14);
        page.set_margin_bottom(16);
        page.set_margin_start(16);
        page.set_margin_end(16);

        let coverage = gtk::Box::new(gtk::Orientation::Vertical, 12);
        coverage.set_widget_name("library-coverage");
        coverage.set_margin_top(16);
        coverage.set_margin_bottom(20);
        coverage.set_margin_start(20);
        coverage.set_margin_end(20);
        let coverage_clamp = adw::Clamp::builder()
            .maximum_size(620)
            .tightening_threshold(480)
            .child(&coverage)
            .build();
        let coverage_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .hexpand(true)
            .vexpand(true)
            .child(&coverage_clamp)
            .build();
        let coverage_toolbar = adw::ToolbarView::new();
        coverage_toolbar.add_top_bar(&adw::HeaderBar::new());
        coverage_toolbar.set_content(Some(&coverage_scroll));
        let coverage_dialog = adw::Dialog::builder()
            .title("Discovery coverage")
            .content_width(640)
            .content_height(560)
            .child(&coverage_toolbar)
            .build();
        coverage_dialog.add_css_class("gsa-workspace");
        coverage_dialog.set_widget_name("library-coverage-dialog");

        page.append(&search.top_bar);

        let heading = label("Discovering games…", "dim-label");
        heading.set_wrap(false);
        heading.set_ellipsize(gtk::pango::EllipsizeMode::End);
        heading.set_visible(true);
        page.append(&heading);

        let explanation = label(
            "Looking for installations through supported launchers.",
            "body",
        );
        page.append(&explanation);

        let onboarding_card = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        onboarding_card.set_widget_name("library-onboarding-banner");
        onboarding_card.add_css_class("gsa-status-strip");
        onboarding_card.set_visible(false);
        let onb_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        onb_text.set_hexpand(true);
        onb_text.append(&label(
            "Getting started with gsa-run launch profiles",
            "heading",
        ));
        onb_text.append(&label(
            "Set shared defaults in Global Tweaks or Global Gamescope in the left rail, open any game to Assess and customize per-game Tweaks, then enable gsa-run once per game (automatic for Lutris, Heroic, Faugus, or offline Steam).",
            "metadata",
        ));
        onboarding_card.append(&onb_text);
        let dismiss_onb = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text("Dismiss guide")
            .valign(gtk::Align::Start)
            .build();
        dismiss_onb.add_css_class("flat");
        dismiss_onb.set_widget_name("library-onboarding-dismiss");
        dismiss_onb.update_property(&[Property::Label("Dismiss getting started guide")]);
        onboarding_card.append(&dismiss_onb);
        page.append(&onboarding_card);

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
        assess_stop.update_property(&[Property::Description("Stop batch assessment")]);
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

        let global_recs_bar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        global_recs_bar.set_widget_name("library-global-recs-bar");
        global_recs_bar.add_css_class("gsa-status-strip");
        global_recs_bar.add_css_class("gsa-global-recs-ready");
        global_recs_bar.set_visible(false);
        let global_recs_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        global_recs_text.set_hexpand(true);
        let global_recs_title = label("Global recommendations ready", "heading");
        let global_recs_detail = label("", "metadata");
        global_recs_text.append(&global_recs_title);
        global_recs_text.append(&global_recs_detail);
        global_recs_bar.append(&global_recs_text);

        let global_recs_review = gtk::Button::with_label("Review & Apply");
        global_recs_review.add_css_class("suggested-action");
        global_recs_review.set_valign(gtk::Align::Center);
        global_recs_review.set_widget_name("library-global-recs-review");
        global_recs_review.update_property(&[Property::Label(
            "Review global recommendations in Global Tweaks Profile",
        )]);
        global_recs_bar.append(&global_recs_review);
        page.append(&global_recs_bar);

        page.append(&search.empty);

        let empty_global_btn = gtk::Button::with_label("Open Global Tweaks Profile");
        empty_global_btn.set_widget_name("empty-open-global-profile");
        empty_global_btn.add_css_class("pill");
        empty_global_btn.set_halign(gtk::Align::Center);
        let gp_btn_w = global_profile.downgrade();
        empty_global_btn.connect_clicked(move |_| {
            if let Some(btn) = gp_btn_w.upgrade() {
                btn.emit_clicked();
            }
        });
        let empty_library = super::empty_state(
            "input-gaming-symbolic",
            "No games found",
            "Installations discovered from Steam, Lutris, Heroic, Faugus, Bottles, or itch.io appear here.\nYou can still configure Global Tweaks or Global Gamescope in the left rail — gsa-run will apply them automatically once games are installed.",
            Some(&empty_global_btn),
        );
        empty_library.set_visible(false);
        page.append(&empty_library);

        let selection = gtk::NoSelection::new(Some(search.sorted.clone()));
        let handler: IntentHandler = Rc::default();
        let make_factory = |mode: LibraryViewMode| -> gtk::SignalListItemFactory {
            let factory = gtk::SignalListItemFactory::new();
            {
                let focus_handler = handler.clone();
                let click_handler = handler.clone();
                let cards_setup = cards.clone();
                factory.connect_setup(move |_, item| {
                    let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                        return;
                    };
                    item.set_focusable(false);
                    item.set_selectable(false);
                    item.set_activatable(false);

                    let card = Rc::new(RecycledCard::new(mode));
                    let weak_click = item.downgrade();
                    let on_click = click_handler.clone();
                    card.button.connect_clicked(move |btn| {
                        let cb = on_click.borrow().clone();
                        if let Some(item) = weak_click.upgrade()
                            && let Some(object) = item.item().and_downcast::<glib::BoxedAnyObject>()
                            && let Some(handler) = cb
                        {
                            let key = object.borrow::<InstallationView>().key.clone();
                            let scroll_y = btn
                                .ancestor(gtk::ScrolledWindow::static_type())
                                .and_downcast::<gtk::ScrolledWindow>()
                                .map_or(0.0, |scroller| scroller.vadjustment().value());
                            handler(SessionIntent::RememberLibrary(ViewAnchor {
                                focused_key: Some(key.clone()),
                                scroll_y,
                            }));
                            handler(SessionIntent::Activate(key));
                        }
                    });
                    let focus = gtk::EventControllerFocus::new();
                    let weak = item.downgrade();
                    let handler = focus_handler.clone();
                    focus.connect_enter(move |_| {
                        let cb = handler.borrow().clone();
                        if let Some(item) = weak.upgrade()
                            && let Some(object) = item.item().and_downcast::<glib::BoxedAnyObject>()
                            && let Some(handler) = cb
                        {
                            handler(SessionIntent::Focus(
                                object.borrow::<InstallationView>().key.clone(),
                            ));
                        }
                    });
                    card.button.add_controller(focus);
                    item.set_child(Some(&card.button));
                    cards_setup.borrow_mut().insert(card.button.clone(), card);
                });
            }
            {
                let bound_buttons = buttons.clone();
                let criteria = search.filter.clone();
                let cards_bind = cards.clone();
                let cache_bind = cover_cache.clone();
                factory.connect_bind(move |_, item| {
                    let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                        return;
                    };
                    let Some(object) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
                        return;
                    };
                    let installation = object.borrow::<InstallationView>();
                    let Some(button) = item.child().and_downcast::<gtk::Button>() else {
                        return;
                    };
                    let card = cards_bind.borrow().get(&button).cloned();
                    if let Some(card) = card {
                        let f = criteria.borrow();
                        let result = f.results.get(&installation.key).copied();
                        let badges = f
                            .profile_badges
                            .get(&installation.key)
                            .copied()
                            .unwrap_or_default();
                        drop(f);
                        card.bind(&installation, &cache_bind, result, badges);
                    }
                    bound_buttons
                        .borrow_mut()
                        .insert(installation.key.clone(), button.downgrade());
                });
            }
            {
                let unbound_buttons = buttons.clone();
                let cards_unbind = cards.clone();
                factory.connect_unbind(move |_, item| {
                    let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                        return;
                    };
                    if let Some(button) = item.child().and_downcast::<gtk::Button>() {
                        if let Some(card) = cards_unbind.borrow().get(&button) {
                            card.cover.unbind();
                        }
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
            }
            {
                let cards_teardown = cards.clone();
                factory.connect_teardown(move |_, item| {
                    let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                        return;
                    };
                    if let Some(button) = item.child().and_downcast::<gtk::Button>() {
                        cards_teardown.borrow_mut().remove(&button);
                    }
                });
            }
            factory
        };

        let grid_factory = make_factory(LibraryViewMode::Grid);
        let compact_factory = make_factory(LibraryViewMode::Compact);
        let list_factory = make_factory(LibraryViewMode::List);

        let list = gtk::GridView::new(Some(selection), Some(grid_factory.clone()));
        list.set_min_columns(1);
        list.set_max_columns(5);
        list.set_single_click_activate(false);
        list.set_focus_on_click(false);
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

        let canvas_clamp = adw::Clamp::builder()
            .maximum_size(1280)
            .tightening_threshold(960)
            .child(&page)
            .build();
        canvas_clamp.set_hexpand(true);
        canvas_clamp.set_vexpand(true);

        let split = adw::OverlaySplitView::builder()
            .sidebar(&rail)
            .content(&canvas_clamp)
            .min_sidebar_width(236.0)
            .max_sidebar_width(258.0)
            .sidebar_width_fraction(0.22)
            .enable_hide_gesture(true)
            .enable_show_gesture(true)
            .show_sidebar(true)
            .collapsed(false)
            .build();
        split.set_widget_name("library-split");
        split.set_hexpand(true);
        split.set_vexpand(true);

        // Auto-close the overlay drawer on narrow viewports after selecting a filter or rail action
        {
            let split_w = split.downgrade();
            search.launchers.connect_changed(move |_| {
                if let Some(sp) = split_w.upgrade()
                    && sp.is_collapsed()
                {
                    sp.set_show_sidebar(false);
                }
            });
        }
        {
            let split_w = split.downgrade();
            search.changes.connect_toggled(move |_| {
                if let Some(sp) = split_w.upgrade()
                    && sp.is_collapsed()
                {
                    sp.set_show_sidebar(false);
                }
            });
        }
        for btn in [
            &global_profile,
            &global_gamescope,
            &history,
            &steam_bulk_setup,
            &assess_all,
        ] {
            let split_w = split.downgrade();
            btn.connect_clicked(move |_| {
                if let Some(sp) = split_w.upgrade()
                    && sp.is_collapsed()
                {
                    sp.set_show_sidebar(false);
                }
            });
        }

        // Clicking Coverage in the rail opens the Discovery coverage modal (and closes drawer on narrow screens)
        {
            let dlg_w = coverage_dialog.downgrade();
            let split_w = split.downgrade();
            coverage_jump.connect_clicked(move |btn| {
                if let Some(sp) = split_w.upgrade()
                    && sp.is_collapsed()
                {
                    sp.set_show_sidebar(false);
                }
                if let Some(dlg) = dlg_w.upgrade()
                    && !dlg.is_mapped()
                {
                    dlg.present(Some(btn));
                }
            });
        }

        let bp_bin = adw::BreakpointBin::builder()
            .width_request(300)
            .height_request(360)
            .hexpand(true)
            .vexpand(true)
            .child(&split)
            .build();
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            760.0,
            adw::LengthUnit::Sp,
        ));
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        let compact_actions = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            500.0,
            adw::LengthUnit::Sp,
        ));
        compact_actions.add_setter(&split, "collapsed", Some(&true.to_value()));
        compact_actions.add_setter(
            &search.search_row,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_actions.add_setter(
            &batch_header,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact_actions.add_setter(&page, "spacing", Some(&8i32.to_value()));
        compact_actions.add_setter(&page, "margin-start", Some(&10i32.to_value()));
        compact_actions.add_setter(&page, "margin-end", Some(&10i32.to_value()));
        bp_bin.add_breakpoint(narrow);
        bp_bin.add_breakpoint(compact_actions);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_hexpand(true);
        root.set_vexpand(true);
        root.append(&bp_bin);

        let activation_handler = handler.clone();
        let rows = search.sorted.clone();
        let adjustment = scroller.vadjustment();
        list.connect_activate(move |_, position| {
            let cb = activation_handler.borrow().clone();
            if let Some(object) = rows.item(position).and_downcast::<glib::BoxedAnyObject>()
                && let Some(handler) = cb
            {
                let key = object.borrow::<InstallationView>().key.clone();
                handler(SessionIntent::RememberLibrary(ViewAnchor {
                    focused_key: Some(key.clone()),
                    scroll_y: adjustment.value(),
                }));
                handler(SessionIntent::Activate(key));
            }
        });

        let onboarding_available = Cell::new(false);
        let onboarding_dismissed = Rc::new(Cell::new(false));
        let view_mode = Rc::new(Cell::new(LibraryViewMode::Grid));
        let suppress_view_mode = Rc::new(Cell::new(false));
        let view_mode_callback: ViewModeCallback = Rc::default();
        for (idx, &mode) in LibraryViewMode::ALL.iter().enumerate() {
            let list_w = list.downgrade();
            let grid_f = grid_factory.clone();
            let compact_f = compact_factory.clone();
            let list_f = list_factory.clone();
            let mode_cell = view_mode.clone();
            let suppress = suppress_view_mode.clone();
            let callback = view_mode_callback.clone();
            search.view_mode_buttons[idx].connect_toggled(move |btn| {
                if !btn.is_active() || suppress.get() {
                    return;
                }
                if mode_cell.get() == mode {
                    return;
                }
                mode_cell.set(mode);
                if let Some(grid) = list_w.upgrade() {
                    apply_view_mode_to_grid(&grid, mode, &grid_f, &compact_f, &list_f);
                }
                let cb = callback.borrow().clone();
                if let Some(cb) = cb {
                    cb(mode);
                }
            });
        }
        let view = Self {
            assess_all,
            assess_stop,
            global_profile,
            global_profile_badge,
            global_profile_active_count: Cell::new(0),
            global_profile_rec_count: Cell::new(0),
            global_gamescope,
            global_gamescope_dot,
            global_gamescope_pill,
            global_gamescope_status_wrap,
            steam_bulk_setup,
            history,
            coverage,
            coverage_dialog,
            split,
            rail_refresh_slot,
            rail_utils_slot,
            root,
            content: page,
            batch_card,
            batch_spinner,
            batch_heading,
            batch_progress,
            batch_detail,
            global_recs_bar,
            global_recs_title,
            global_recs_detail,
            global_recs_review,
            list,
            grid_factory,
            compact_factory,
            list_factory,
            view_mode,
            suppress_view_mode,
            view_mode_callback,
            scroller,
            empty_library,
            onboarding_card,
            dismiss_onb: dismiss_onb.clone(),
            onboarding_available,
            onboarding_dismissed: onboarding_dismissed.clone(),
            generation: Cell::new(None),
            saved_results: RefCell::new(LibraryResults::new()),
            ignored_rules: RefCell::new(Rc::default()),
            model,
            heading,
            explanation,
            search,
            handler,
            buttons,
            cards,
        };
        let card_w = view.onboarding_card.downgrade();
        dismiss_onb.connect_clicked(move |_| {
            onboarding_dismissed.set(true);
            if let Some(card) = card_w.upgrade() {
                card.set_visible(false);
            }
        });
        view
    }

    pub(super) fn dismiss_narrow_sidebar(&self) {
        if self.split.is_collapsed() {
            self.split.set_show_sidebar(false);
        }
    }

    pub(super) fn attach_chrome_controls(
        &self,
        refresh: &gtk::Button,
        prefs: &gtk::Button,
        appearance: &gtk::MenuButton,
        about: &gtk::Button,
    ) {
        refresh.add_css_class("flat");
        refresh.add_css_class("circular");
        self.rail_refresh_slot.set_child(Some(refresh));
        prefs.add_css_class("flat");
        appearance.add_css_class("flat");
        about.add_css_class("flat");
        self.rail_utils_slot.append(prefs);
        self.rail_utils_slot.append(appearance);
        self.rail_utils_slot.append(about);
        for btn in [refresh, prefs, about] {
            let split_w = self.split.downgrade();
            btn.connect_clicked(move |_| {
                if let Some(sp) = split_w.upgrade()
                    && sp.is_collapsed()
                {
                    sp.set_show_sidebar(false);
                }
            });
        }
    }

    pub(super) fn scroll_y(&self) -> f64 {
        self.scroller.vadjustment().value()
    }

    #[cfg(test)]
    pub(super) fn snapshot_identity_ptrs(
        &self,
        keys: &[&'static str],
    ) -> (BTreeMap<&'static str, usize>, BTreeMap<&'static str, usize>) {
        let model_ptrs = (0..self.model.n_items())
            .filter_map(|i| {
                let obj = self.model.item(i).and_downcast::<glib::BoxedAnyObject>()?;
                let key = obj.borrow::<InstallationView>().key.clone();
                keys.iter()
                    .copied()
                    .find(|&k| k == key)
                    .map(|k| (k, obj.as_ptr() as usize))
            })
            .collect();
        let buttons = self.buttons.borrow();
        let button_ptrs = keys
            .iter()
            .copied()
            .filter_map(|k| {
                buttons
                    .get(k)
                    .and_then(glib::WeakRef::upgrade)
                    .map(|btn| (k, btn.as_ptr() as usize))
            })
            .collect();
        (model_ptrs, button_ptrs)
    }

    pub(super) fn focus_search(&self) -> bool {
        self.search.entry.is_sensitive() && self.search.entry.grab_focus()
    }

    pub(super) fn set_sort(&self, sort: LibrarySort) {
        let idx = LibrarySort::ALL
            .iter()
            .position(|s| *s == sort)
            .unwrap_or(0) as u32;
        self.search.suppress_sort.set(true);
        self.search.sort_dropdown.set_selected(idx);
        self.search.suppress_sort.set(false);
        self.search.filter.borrow_mut().sort = sort;
        self.search.sorter.changed(gtk::SorterChange::Different);
    }

    pub(super) fn connect_sort_changed(&self, f: impl Fn(LibrarySort) + 'static) {
        self.search.sort_callback.replace(Some(Rc::new(f)));
    }

    #[cfg(test)]
    pub(super) fn view_mode(&self) -> LibraryViewMode {
        self.view_mode.get()
    }

    pub(super) fn set_view_mode(&self, mode: LibraryViewMode) {
        let idx = LibraryViewMode::ALL
            .iter()
            .position(|m| *m == mode)
            .unwrap_or(0);
        self.suppress_view_mode.set(true);
        self.search.view_mode_buttons[idx].set_active(true);
        self.suppress_view_mode.set(false);
        if self.view_mode.replace(mode) != mode {
            apply_view_mode_to_grid(
                &self.list,
                mode,
                &self.grid_factory,
                &self.compact_factory,
                &self.list_factory,
            );
        }
    }

    pub(super) fn connect_view_mode_changed(&self, f: impl Fn(LibraryViewMode) + 'static) {
        self.view_mode_callback.replace(Some(Rc::new(f)));
    }

    pub(super) fn set_onboarding_dismissed(&self, dismissed: bool) {
        self.onboarding_dismissed.set(dismissed);
        self.onboarding_card.set_visible(
            self.onboarding_available.get() && !dismissed && !self.empty_library.is_visible(),
        );
    }

    pub(super) fn connect_onboarding_dismissed(&self, f: impl Fn() + 'static) {
        self.dismiss_onb.connect_clicked(move |_| f());
    }

    pub(super) fn set_profile_badges(&self, badges: BTreeMap<String, GameProfileBadges>) {
        let old = std::mem::replace(&mut self.search.filter.borrow_mut().profile_badges, badges);
        let sort_by_profile = self.search.filter.borrow().sort == LibrarySort::HasProfile;
        if sort_by_profile {
            self.search.sorter.changed(gtk::SorterChange::Different);
        }
        let buttons = self.buttons.borrow();
        let cards = self.cards.borrow();
        let filter = self.search.filter.borrow();
        for index in 0..self.model.n_items() {
            let Some(obj) = self
                .model
                .item(index)
                .and_downcast::<glib::BoxedAnyObject>()
            else {
                continue;
            };
            let inst = obj.borrow::<InstallationView>();
            let cur = filter
                .profile_badges
                .get(&inst.key)
                .copied()
                .unwrap_or_default();
            if old.get(&inst.key).copied().unwrap_or_default() == cur {
                continue;
            }
            if let Some(btn) = buttons.get(&inst.key).and_then(glib::WeakRef::upgrade)
                && let Some(card) = cards.get(&btn)
            {
                card.tags.bind(&inst, cur.has_profile, cur.has_gamescope);
            }
        }
    }

    pub(super) fn set_onboarding_available(&self, available: bool) {
        self.onboarding_available.set(available);
        self.onboarding_card.set_visible(
            available && !self.onboarding_dismissed.get() && !self.empty_library.is_visible(),
        );
    }

    pub(super) fn prepend_status(&self, status: &gtk::Box) {
        self.content.prepend(status);
    }

    pub(super) fn set_global_profile_count(&self, active_count: usize) {
        self.global_profile_active_count.set(active_count);
        self.sync_global_profile_badge();
    }

    fn sync_global_profile_badge(&self) {
        let recs = self.global_profile_rec_count.get();
        let active = self.global_profile_active_count.get();
        if recs > 0 {
            self.global_profile_badge.set_label(&recs.to_string());
            self.global_profile_badge
                .add_css_class("gsa-rail-badge-staged");
            self.global_profile_badge.set_tooltip_text(Some(&format!(
                "{recs} global recommendation{} ready",
                if recs == 1 { "" } else { "s" }
            )));
            self.global_profile_badge.set_visible(true);
        } else if active > 0 {
            self.global_profile_badge.set_label(&active.to_string());
            self.global_profile_badge
                .remove_css_class("gsa-rail-badge-staged");
            self.global_profile_badge.set_tooltip_text(Some(&format!(
                "{active} active global tweak{}",
                if active == 1 { "" } else { "s" }
            )));
            self.global_profile_badge.set_visible(true);
        } else {
            self.global_profile_badge
                .remove_css_class("gsa-rail-badge-staged");
            self.global_profile_badge.set_tooltip_text(None);
            self.global_profile_badge.set_visible(false);
        }
    }

    pub(super) fn set_global_gamescope_status(&self, enabled: bool, has_defaults: bool) {
        if enabled {
            self.global_gamescope_dot.set_visible(true);
            self.global_gamescope_pill.set_label("On");
            self.global_gamescope_pill.add_css_class("gsa-rail-on-pill");
            self.global_gamescope_pill
                .remove_css_class("gsa-rail-badge");
            self.global_gamescope_status_wrap.set_visible(true);
        } else if has_defaults {
            self.global_gamescope_dot.set_visible(false);
            self.global_gamescope_pill.set_label("Defaults");
            self.global_gamescope_pill
                .remove_css_class("gsa-rail-on-pill");
            self.global_gamescope_pill.add_css_class("gsa-rail-badge");
            self.global_gamescope_status_wrap.set_visible(true);
        } else {
            self.global_gamescope_status_wrap.set_visible(false);
        }
    }

    pub(super) fn set_global_recommendations(
        &self,
        unapplied_count: usize,
        assessed_games: usize,
        preview_names: &[String],
    ) {
        self.global_profile_rec_count.set(if assessed_games == 0 {
            0
        } else {
            unapplied_count
        });
        self.sync_global_profile_badge();
        if unapplied_count == 0 || assessed_games == 0 {
            self.global_recs_bar.set_visible(false);
            return;
        }
        let rec_noun = if unapplied_count == 1 {
            "global recommendation"
        } else {
            "global recommendations"
        };
        let game_noun = if assessed_games == 1 { "game" } else { "games" };
        self.global_recs_title.set_label(&format!(
            "{unapplied_count} {rec_noun} detected across {assessed_games} assessed {game_noun}"
        ));
        let preview = if preview_names.len() > 4 {
            format!(
                "{} (+{} more)",
                preview_names[..4].join(", "),
                preview_names.len() - 4
            )
        } else {
            preview_names.join(", ")
        };
        self.global_recs_detail
            .set_label(&format!("Apply once in Global Tweaks Profile: {preview}"));
        self.global_recs_bar.set_visible(true);
    }

    pub(super) fn render_batch_preparing(&self) {
        let heading = "Refreshing game list…";
        if self.batch_heading.label() != heading {
            self.batch_heading.set_label(heading);
            self.batch_heading
                .update_property(&[Property::Label(heading)]);
        }
        self.batch_progress.set_fraction(0.0);
        self.batch_detail
            .set_label("Checking launchers for added or removed games…");
        self.assess_stop.set_sensitive(true);
        self.assess_stop.set_label("Stop");
        self.batch_spinner.set_spinning(true);
        self.batch_spinner.update_state(&[State::Busy(true)]);
        self.batch_card.set_visible(true);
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
        self.handler.replace(Some(Rc::new(handler)));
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

    pub(super) fn set_ignored_rules(&self, rules: Rc<RefCell<super::ignored_rules::IgnoredRules>>) {
        self.ignored_rules.replace(rules);
    }

    pub fn render(&self, session: &WorkspaceSession) {
        let snapshot = self.snapshot_from_session(session);
        self.render_snapshot(&snapshot);
    }

    pub(super) fn snapshot_from_session(
        &self,
        session: &WorkspaceSession,
    ) -> LibraryRenderSnapshot {
        let installations = session.installations();
        let saved = self.saved_results.borrow();
        let ignored_rc = self.ignored_rules.borrow().clone();
        let ignored = ignored_rc.borrow();
        let results: LibraryResults = installations
            .iter()
            .filter_map(|row| {
                let latest = session
                    .installation(&row.key)
                    .and_then(|s| s.latest_attempt.as_ref());
                LibraryResult::for_installation(latest, saved.get(&row.key).copied()).map(
                    |mut r| {
                        if let Some(report) = latest.and_then(AttemptRecord::report)
                            && report.finalizable()
                            && matches!(r.advice, LibraryAdvice::Changes(_))
                        {
                            r.advice = LibraryAdvice::Changes(ignored.active_change_count(report));
                        }
                        (row.key.clone(), r)
                    },
                )
            })
            .collect();
        drop(ignored);
        drop(saved);

        let automatic: Vec<&InstallationView> = installations
            .iter()
            .filter(|row| !row.is_manual())
            .collect();
        let unchanged = self.model.n_items() as usize == automatic.len()
            && automatic.iter().copied().enumerate().all(|(index, row)| {
                self.model
                    .item(index as u32)
                    .and_downcast::<glib::BoxedAnyObject>()
                    .is_some_and(|object| *object.borrow::<InstallationView>() == *row)
            });
        let updated_installations = (!unchanged).then(|| automatic.into_iter().cloned().collect());
        let all_keys = installations.iter().map(|r| r.key.clone()).collect();
        let has_steam_games = installations
            .iter()
            .any(|row| row.launcher == "Steam" && !row.key.contains("-shortcut-"));
        let discovery_generation = session.discovery_generation();
        let coverage = session
            .discovery()
            .zip(discovery_generation)
            .map(|(view, generation)| CoverageSnapshot {
                generation: generation.0,
                gaps: view.gaps.clone(),
                excluded_support_tools: view.excluded_support_tools,
                withheld_installations: view.withheld_installations,
                integrations: view.integrations.clone(),
            });

        LibraryRenderSnapshot {
            discovery_is_some: session.discovery().is_some(),
            discovery_state: session.discovery_state(),
            discovery_generation,
            heading: session.heading(),
            explanation: session.explanation(),
            has_steam_games,
            results,
            all_keys,
            updated_installations,
            coverage,
            retained_unavailable: session.retained_unavailable(),
        }
    }

    pub(super) fn render_snapshot(&self, snapshot: &LibraryRenderSnapshot) {
        self.root.set_focusable(!snapshot.discovery_is_some);
        let old = std::mem::replace(
            &mut self.search.filter.borrow_mut().results,
            snapshot.results.clone(),
        );
        let changed = |key: &str| old.get(key) != self.search.filter.borrow().results.get(key);
        let refreshed =
            self.generation.replace(snapshot.discovery_generation) != snapshot.discovery_generation;
        let badges_changed = snapshot.all_keys.iter().any(|k| changed(k));
        let structure_changed = snapshot.updated_installations.is_some() || refreshed;
        if let Some(automatic) = &snapshot.updated_installations {
            reconcile_installations_model(&self.model, automatic);
        }
        if badges_changed {
            for key in snapshot.all_keys.iter().filter(|key| changed(key)) {
                let button = self
                    .buttons
                    .borrow()
                    .get(key)
                    .and_then(glib::WeakRef::upgrade);
                if let Some(button) = button
                    && let Some(card) = self.cards.borrow().get(&button)
                {
                    let result = self.search.filter.borrow().results.get(key).copied();
                    card.update_result(result);
                }
            }
            if matches!(
                self.search.filter.borrow().sort,
                LibrarySort::NeedsChanges | LibrarySort::RecentlyAssessed
            ) {
                self.search.sorter.changed(gtk::SorterChange::Different);
            }
        }
        if structure_changed || badges_changed {
            self.search.update_launcher_counts();
        }
        if badges_changed && self.search.filter.borrow().changes_only {
            self.search.predicate.changed(gtk::FilterChange::Different);
        }
        self.search.entry.set_sensitive(snapshot.discovery_is_some);
        self.search.update();
        let no_games =
            snapshot.discovery_state == DiscoveryState::Ready && self.model.n_items() == 0;
        self.steam_bulk_setup.set_visible(snapshot.has_steam_games);
        self.empty_library.set_visible(no_games);
        self.onboarding_card.set_visible(
            self.onboarding_available.get() && !self.onboarding_dismissed.get() && !no_games,
        );
        let show_discovery_banner = !no_games
            && (self.model.n_items() == 0
                || !matches!(
                    snapshot.discovery_state,
                    DiscoveryState::Ready | DiscoveryState::Refreshing
                ));
        self.heading.set_label(&snapshot.heading);
        self.heading.set_visible(show_discovery_banner);
        self.explanation.set_label(snapshot.explanation);
        self.explanation.set_visible(show_discovery_banner);
        self.list.update_state(&[State::Busy(matches!(
            snapshot.discovery_state,
            DiscoveryState::Pending | DiscoveryState::Refreshing
        ))]);

        clear(&self.coverage);
        self.coverage
            .append(&super::heading("Discovery coverage", "title-4", 2));
        if let Some(view) = &snapshot.coverage {
            let coverage_list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .build();
            coverage_list.add_css_class("boxed-list");
            let gen_title = format!(
                "Discovery result {}{}",
                view.generation,
                if matches!(
                    snapshot.discovery_state,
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
                    &format!(
                        "Gap {} · {} · {}",
                        gap.index + 1,
                        area_title(gap.area),
                        gap.source
                    ),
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
                if snapshot.discovery_state == DiscoveryState::Pending {
                    "Discovery coverage is pending."
                } else {
                    "Discovery coverage is unavailable."
                },
                "body",
            ));
        }
        if !snapshot.retained_unavailable.is_empty() {
            self.coverage
                .append(&super::heading("Retained session results", "heading", 2));
            self.coverage.append(&label("These installations are unavailable. Earlier results are unchanged and can still be read. This session only.", "body"));
            for row in &snapshot.retained_unavailable {
                let button = gtk::Button::new();
                let text = row.label();
                button.set_child(Some(&label(&text, "body")));
                button.update_property(&[Property::Label(&text)]);
                button.set_tooltip_text(Some(&text));
                let handler = self.handler.clone();
                let key = row.key.clone();
                let dlg_w = self.coverage_dialog.downgrade();
                button.connect_clicked(move |_| {
                    if let Some(dlg) = dlg_w.upgrade()
                        && dlg.is_mapped()
                    {
                        dlg.close();
                    }
                    let cb = handler.borrow().clone();
                    if let Some(handler) = cb {
                        handler(SessionIntent::Activate(key.clone()));
                    }
                });
                self.coverage.append(&button);
            }
        }
    }

    pub fn restore(&self, anchor: &ViewAnchor) {
        let position = (0..self.search.sorted.n_items()).find(|position| {
            self.search
                .sorted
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
        } else if self.search.sorted.n_items() != 0 {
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

/// Diff and reconcile `model` against `next` in place so unchanged
/// `InstallationView` wrappers keep their `BoxedAnyObject` identity and
/// `GtkGridView` does not unbind and re-load surviving game cards.
pub(super) fn reconcile_installations_model(
    model: &gtk::gio::ListStore,
    next: &[InstallationView],
) {
    if model.n_items() == 0 {
        if !next.is_empty() {
            let items: Vec<_> = next
                .iter()
                .map(|row| glib::BoxedAnyObject::new(row.clone()))
                .collect();
            model.splice(0, 0, &items);
        }
        return;
    }

    let next_keys: BTreeSet<&str> = next.iter().map(|row| row.key.as_str()).collect();
    let empty: [glib::BoxedAnyObject; 0] = [];
    let mut remove_end: Option<u32> = None;
    for pos in (0..model.n_items()).rev() {
        let keep = model
            .item(pos)
            .and_downcast::<glib::BoxedAnyObject>()
            .is_some_and(|obj| next_keys.contains(obj.borrow::<InstallationView>().key.as_str()));
        if keep {
            if let Some(end) = remove_end.take() {
                let start = pos + 1;
                model.splice(start, end - start, &empty);
            }
        } else if remove_end.is_none() {
            remove_end = Some(pos + 1);
        }
    }
    if let Some(end) = remove_end {
        model.splice(0, end, &empty);
    }

    for (i, target) in next.iter().enumerate() {
        let pos = i as u32;
        let state = model
            .item(pos)
            .and_downcast::<glib::BoxedAnyObject>()
            .map(|obj| {
                let cur = obj.borrow::<InstallationView>();
                (*cur == *target, cur.key == target.key)
            });
        match state {
            Some((true, _)) => continue,
            Some((false, true)) => {
                model.splice(pos, 1, &[glib::BoxedAnyObject::new(target.clone())]);
                continue;
            }
            _ => {}
        }
        let found = ((pos + 1)..model.n_items()).find_map(|j| {
            let obj = model.item(j).and_downcast::<glib::BoxedAnyObject>()?;
            let cur = obj.borrow::<InstallationView>();
            if cur.key == target.key {
                let same = *cur == *target;
                drop(cur);
                Some((j, same, obj))
            } else {
                None
            }
        });
        if let Some((j, same, obj)) = found {
            let moved = if same {
                obj
            } else {
                glib::BoxedAnyObject::new(target.clone())
            };
            model.remove(j);
            model.insert(pos, &moved);
        } else {
            model.insert(pos, &glib::BoxedAnyObject::new(target.clone()));
        }
    }

    let target_len = next.len() as u32;
    if model.n_items() > target_len {
        model.splice(target_len, model.n_items() - target_len, &empty);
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
            results: results.clone(),
            ..Default::default()
        };
        assert!(changes_filter.matches(&steam_row));
        assert!(!changes_filter.matches(&lutris_row));
        assert!(!changes_filter.matches(&manual_row));

        let sort_changes = LibraryFilter {
            sort: LibrarySort::NeedsChanges,
            results: results.clone(),
            ..Default::default()
        };
        assert_eq!(
            sort_changes.compare_rows(&steam_row, &lutris_row),
            std::cmp::Ordering::Less
        );

        let sort_recent = LibraryFilter {
            sort: LibrarySort::RecentlyAssessed,
            results,
            ..Default::default()
        };
        assert_eq!(
            sort_recent.compare_rows(&lutris_row, &steam_row),
            std::cmp::Ordering::Less
        );
    }

    #[test]
    fn reconcile_installations_model_diffs_in_place_and_preserves_unchanged_objects() {
        let model = gtk::gio::ListStore::new::<glib::BoxedAnyObject>();
        let a = row(
            "steam-native-1-aaaaaaaaaaaa",
            "Alpha",
            "Steam",
            "Native",
            None,
        );
        let b = row(
            "steam-native-2-bbbbbbbbbbbb",
            "Beta",
            "Steam",
            "Native",
            None,
        );
        let c = row(
            "lutris-native-3-cccccccccccc",
            "Gamma",
            "Lutris",
            "Wine",
            None,
        );
        let d = row(
            "heroic-native-4-dddddddddddd",
            "Delta",
            "Heroic",
            "Proton",
            None,
        );

        let ptrs = |m: &gtk::gio::ListStore| -> Vec<(String, usize)> {
            (0..m.n_items())
                .map(|i| {
                    let obj = m.item(i).and_downcast::<glib::BoxedAnyObject>().unwrap();
                    let key = obj.borrow::<InstallationView>().key.clone();
                    (key, obj.as_ptr() as usize)
                })
                .collect()
        };

        let events: Rc<RefCell<Vec<(u32, u32, u32)>>> = Rc::default();
        let log = events.clone();
        model.connect_items_changed(move |_, pos, removed, added| {
            log.borrow_mut().push((pos, removed, added));
        });

        let initial = vec![a.clone(), b.clone(), c.clone(), d.clone()];
        reconcile_installations_model(&model, &initial);
        assert_eq!(events.borrow().as_slice(), &[(0, 0, 4)]);
        let initial_ptrs = ptrs(&model);

        // Identical list: zero items-changed signals, all wrappers preserved.
        events.borrow_mut().clear();
        reconcile_installations_model(&model, &initial);
        assert!(events.borrow().is_empty());
        assert_eq!(ptrs(&model), initial_ptrs);

        // Remove B: only B is spliced out; A, C, D keep the exact same BoxedAnyObject identity.
        events.borrow_mut().clear();
        let without_b = vec![a.clone(), c.clone(), d.clone()];
        reconcile_installations_model(&model, &without_b);
        assert_eq!(events.borrow().as_slice(), &[(1, 1, 0)]);
        assert_eq!(
            ptrs(&model),
            vec![
                initial_ptrs[0].clone(),
                initial_ptrs[2].clone(),
                initial_ptrs[3].clone()
            ]
        );

        // Insert B2 at position 1: A, C, D still keep their original wrappers.
        events.borrow_mut().clear();
        let b2 = row(
            "steam-native-5-eeeeeeeeeeee",
            "Beta Two",
            "Steam",
            "Native",
            None,
        );
        let with_b2 = vec![a.clone(), b2.clone(), c.clone(), d.clone()];
        reconcile_installations_model(&model, &with_b2);
        assert_eq!(events.borrow().as_slice(), &[(1, 0, 1)]);
        let after_insert_ptrs = ptrs(&model);
        assert_eq!(after_insert_ptrs[0], initial_ptrs[0]);
        assert_eq!(after_insert_ptrs[2], initial_ptrs[2]);
        assert_eq!(after_insert_ptrs[3], initial_ptrs[3]);

        // Update A's title in-place: B2, C, D keep their wrappers.
        events.borrow_mut().clear();
        let mut a_mod = a;
        a_mod.title = "Alpha Remastered".into();
        let with_a_mod = vec![a_mod.clone(), b2.clone(), c.clone(), d.clone()];
        reconcile_installations_model(&model, &with_a_mod);
        assert_eq!(events.borrow().as_slice(), &[(0, 1, 1)]);
        let after_mod_ptrs = ptrs(&model);
        assert_eq!(
            model
                .item(0)
                .and_downcast::<glib::BoxedAnyObject>()
                .unwrap()
                .borrow::<InstallationView>()
                .title,
            "Alpha Remastered"
        );
        assert_eq!(after_mod_ptrs[1..], after_insert_ptrs[1..]);

        // Reorder D to front: D, B2, C keep their wrappers.
        reconcile_installations_model(&model, &[d, a_mod, b2, c]);
        let after_reorder = ptrs(&model);
        assert_eq!(after_reorder[0], after_mod_ptrs[3]);
        assert_eq!(after_reorder[2], after_mod_ptrs[1]);
        assert_eq!(after_reorder[3], after_mod_ptrs[2]);
    }
}
