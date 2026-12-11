//! Action-first details built from the same safe projection as the settings cards.
use super::{clear, label, settings_view};
use adw::prelude::*;
use gsa_workspace::*;
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Debug)]
pub(super) struct CatalogTweakDetail {
    pub id: String,
    pub title: String,
    pub category: String,
    pub description: String,
    pub effective_summary: String,
    pub external_summary: Option<String>,
    pub grammar_hint: String,
    pub badges: Vec<String>,
    pub inheritance_note: String,
}

#[derive(Clone)]
pub(super) enum DetailContent {
    Evidence(EvidenceRow),
    Setting {
        setting: Box<SettingView>,
        preview: bool,
    },
    CatalogTweak(CatalogTweakDetail),
}

impl DetailContent {
    pub fn title(&self) -> &str {
        match self {
            Self::Evidence(row) => &row.title,
            Self::Setting { setting, preview } => &setting.details(*preview).title,
            Self::CatalogTweak(tweak) => &tweak.title,
        }
    }

    pub fn evidence_opt(&self) -> Option<&EvidenceRow> {
        match self {
            Self::Evidence(row) => Some(row),
            Self::Setting { setting, preview } => Some(setting.details(*preview)),
            Self::CatalogTweak(_) => None,
        }
    }

    #[cfg(test)]
    pub fn evidence(&self) -> &EvidenceRow {
        self.evidence_opt()
            .expect("expected Evidence or Setting detail in test")
    }
}

pub(super) struct DetailView {
    pub root: gtk::Box,
    dialog: adw::Dialog,
    scroll: gtk::ScrolledWindow,
    showing: Rc<Cell<bool>>,
}

impl DetailView {
    pub fn new() -> Self {
        let root = super::column();
        let scroll = super::scroll(&root);
        let shell = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        header.set_show_end_title_buttons(false);
        let close = gtk::Button::with_label("Close details");
        header.pack_end(&close);
        shell.add_top_bar(&header);
        shell.set_content(Some(&scroll));
        let toast_overlay = adw::ToastOverlay::new();
        toast_overlay.set_child(Some(&shell));
        let dialog = adw::Dialog::builder()
            .title("Setting details")
            .content_width(680)
            .content_height(760)
            .width_request(300)
            .height_request(360)
            .child(&toast_overlay)
            .build();
        let showing = Rc::new(Cell::new(false));
        let weak = dialog.downgrade();
        let flag = showing.clone();
        close.connect_clicked(move |_| {
            if flag.replace(false)
                && let Some(dialog) = weak.upgrade()
            {
                dialog.close();
            }
        });
        let flag = showing.clone();
        dialog.connect_closed(move |_| flag.set(false));
        Self {
            root,
            dialog,
            scroll,
            showing,
        }
    }

    pub fn show(&self, content: &DetailContent, parent: &impl IsA<gtk::Widget>) {
        self.dialog.set_title(content.title());
        render(&self.root, content);
        self.scroll.vadjustment().set_value(0.0);
        self.showing.set(true);
        self.dialog.present(Some(parent));
    }
    pub fn offer_recheck(&self, assess: &gtk::Button, run: impl Fn() + 'static) {
        let button = gtk::Button::with_label("Recheck this change");
        assess
            .bind_property("sensitive", &button, "sensitive")
            .sync_create()
            .build();
        button.set_halign(gtk::Align::Start);
        let dialog = self.dialog.downgrade();
        let flag = self.showing.clone();
        button.connect_clicked(move |_| {
            if flag.replace(false)
                && let Some(dialog) = dialog.upgrade()
            {
                dialog.close();
            }
            run();
        });
        self.root.insert_child_after(
            &button,
            self.root
                .first_child()
                .and_then(|w| w.next_sibling())
                .as_ref(),
        );
    }
}

pub(super) fn render(root: &gtk::Box, content: &DetailContent) {
    clear(root);
    match content {
        DetailContent::Evidence(row) => {
            root.append(&super::heading(&row.title, "heading", 1));
            append_facts(root, &row.facts);
        }
        DetailContent::Setting { setting, preview } => render_setting(root, setting, *preview),
        DetailContent::CatalogTweak(tweak) => render_catalog_tweak(root, tweak),
    }
}

fn render_catalog_tweak(root: &gtk::Box, tweak: &CatalogTweakDetail) {
    let badges_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let cat_pill = label(&tweak.category, "gsa-scope-pill");
    cat_pill.add_css_class("gsa-accent");
    cat_pill.set_wrap(false);
    badges_row.append(&cat_pill);
    for badge in &tweak.badges {
        let chip = label(badge, "gsa-scope-pill");
        if badge.contains("Caution") || badge.contains("Anti-cheat") || badge.contains("Debug") {
            chip.add_css_class("gsa-medium");
        } else {
            chip.add_css_class("gsa-neutral");
        }
        chip.set_wrap(false);
        badges_row.append(&chip);
    }
    root.append(&badges_row);
    root.append(&super::heading(&tweak.title, "title-2", 1));
    let key_lbl = label(&tweak.id, "monospace");
    key_lbl.set_selectable(true);
    root.append(&key_lbl);
    root.append(&label(&tweak.description, "body"));

    let state_card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    state_card.add_css_class("card");
    state_card.set_margin_top(6);
    let state_inner = gtk::Box::new(gtk::Orientation::Vertical, 6);
    state_inner.set_margin_top(12);
    state_inner.set_margin_bottom(12);
    state_inner.set_margin_start(14);
    state_inner.set_margin_end(14);
    state_inner.append(&super::heading("Effective profile state", "heading", 2));
    state_inner.append(&label(&tweak.effective_summary, "body"));
    if let Some(ext) = &tweak.external_summary {
        state_inner.append(&label(ext, "metadata"));
    }
    state_inner.append(&label(&tweak.inheritance_note, "metadata"));
    state_card.append(&state_inner);
    root.append(&state_card);

    let grammar_card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    grammar_card.add_css_class("card");
    let grammar_inner = gtk::Box::new(gtk::Orientation::Vertical, 6);
    grammar_inner.set_margin_top(12);
    grammar_inner.set_margin_bottom(12);
    grammar_inner.set_margin_start(14);
    grammar_inner.set_margin_end(14);
    grammar_inner.append(&super::heading("Allowed values", "heading", 2));
    grammar_inner.append(&label(&tweak.grammar_hint, "body"));
    grammar_card.append(&grammar_inner);
    root.append(&grammar_card);
}

fn render_setting(root: &gtk::Box, setting: &SettingView, preview: bool) {
    let tags = gtk::FlowBox::builder()
        .focusable(false)
        .can_focus(false)
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .column_spacing(8)
        .row_spacing(8)
        .build();
    if setting.priority != FindingPriority::None {
        let (tone, icon) = settings_view::priority_style(setting);
        settings_view::flow_item(
            &tags,
            &settings_view::priority_badge(setting.priority.label(), tone, icon),
        );
    }
    let status = label(setting.state.label(), "gsa-badge");
    status.add_css_class("gsa-neutral");
    status.set_halign(gtk::Align::Start);
    settings_view::flow_item(&tags, &status);
    root.append(&tags);
    root.append(&super::heading(setting.headline(preview), "title-2", 1));
    if setting.state == FindingState::Draft {
        root.append(&label(
            if preview && setting.preview.is_some() {
                "Draft preview only · This change has not been approved."
            } else {
                "Review is pending for the recommendation. Collected settings are shown independently."
            },
            "gsa-detail-notice",
        ));
    }
    root.append(&settings_view::value_comparison(setting, preview));
    if let Some(change) = setting.change(preview) {
        let keep = setting.state == FindingState::Keep;
        if !change.targets.is_empty() {
            let targets = group(
                if keep { "Setting" } else { "Setting to change" },
                None,
                "change-targets",
            );
            for target in &change.targets {
                let row = detail_row(target, Some("preferences-system-symbolic"));
                row.add_css_class("monospace");
                targets.add(&row);
            }
            root.append(&targets);
        }
        root.append(&label(&change.reason, "body"));
        if let Some(steps) = &change.steps {
            if !steps.conditions.is_empty() {
                let conditions = group(
                    if keep {
                        "When this applies"
                    } else {
                        "Before you change"
                    },
                    None,
                    "change-conditions",
                );
                for condition in &steps.conditions {
                    conditions.add(&detail_row(condition, Some("go-next-symbolic")));
                }
                root.append(&conditions);
            }
            let manual = group(
                if keep {
                    "Recommended setup"
                } else if setting.state == FindingState::Draft {
                    "Proposed manual change"
                } else {
                    "Manual change"
                },
                (!keep).then_some(
                    "Applied manually in the game or launcher. Launch profile tweaks can be configured in the Tweaks tab.",
                ),
                "change-instruction",
            );
            manual.add(&detail_row(
                &steps.instruction,
                Some("document-edit-symbolic"),
            ));
            root.append(&manual);
            if let Some(undo) = &steps.undo {
                let undo_group = group("Undo if needed", None, "change-undo");
                undo_group.add(&detail_row(undo, Some("edit-undo-symbolic")));
                root.append(&undo_group);
            }
        }
    }
    let evidence = super::expander("Full evidence & sources");
    evidence.set_widget_name("supporting-evidence");
    evidence.add_css_class("card");
    evidence.add_css_class("gsa-evidence");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(12);
    append_facts(&body, &setting.details(preview).facts);
    evidence.set_child(Some(&body));
    // With no actionable steps, the evidence is the useful content of this view.
    evidence.set_expanded(
        setting
            .change(preview)
            .and_then(|c| c.steps.as_ref())
            .is_none(),
    );
    root.append(&evidence);
}

fn group(title: &str, description: Option<&str>, widget_name: &str) -> adw::PreferencesGroup {
    let g = super::preferences_group(title, description);
    g.set_widget_name(widget_name);
    g
}

fn detail_row(text: &str, icon: Option<&str>) -> adw::ActionRow {
    let row = super::action_row(text, None);
    row.set_title_selectable(true);
    row.set_activatable(false);
    row.set_focusable(false);
    if let Some(icon) = icon {
        row.add_prefix(&gtk::Image::from_icon_name(icon));
    }
    row
}

fn append_facts(root: &gtk::Box, facts: &[String]) {
    append_text(root, &facts.join("\n\n"), "evidence");
}

/// One text buffer supports selection across every line and paragraph.
pub(super) fn append_text(root: &gtk::Box, content: &str, name: &str) {
    let content = content.to_owned();
    let buffer = gtk::TextBuffer::new(None);
    buffer.set_text(&content);
    let text = gtk::TextView::builder()
        .buffer(&buffer)
        .editable(false)
        .cursor_visible(true)
        .accepts_tab(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .hexpand(true)
        .build();
    text.set_widget_name(&format!("{name}-text"));
    text.add_css_class("gsa-evidence-text");
    text.update_property(&[
        gtk::accessible::Property::Label(if name == "assessment" {
            "Assessment details"
        } else {
            "Evidence text"
        }),
        gtk::accessible::Property::Description(
            "Read only. Select across paragraphs, or press Ctrl+A then Ctrl+C.",
        ),
    ]);
    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let copied = label("", "metadata");
    copied.set_hexpand(true);
    let copy = gtk::Button::with_label("Copy all");
    copy.set_widget_name(&format!("copy-{name}"));
    copy.set_tooltip_text(Some(if name == "assessment" {
        "Copy assessment details"
    } else {
        "Copy all evidence and sources"
    }));
    let announcement = if name == "assessment" {
        "Assessment details copied"
    } else {
        "Evidence copied"
    };
    copy.set_sensitive(!content.is_empty());
    toolbar.append(&copied);
    toolbar.append(&copy);
    copy.connect_clicked(move |button| {
        button.clipboard().set_text(&content);
        copied.set_text("Copied");
        super::show_toast(button, announcement);
        super::safe_announce(
            button,
            announcement,
            gtk::AccessibleAnnouncementPriority::Medium,
        );
    });
    root.append(&toolbar);
    root.append(&text);
}
