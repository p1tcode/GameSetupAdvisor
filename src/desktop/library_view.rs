//! Native installation list. Positions only locate objects; intents carry full keys.
use super::{clear, column, label, scroll};
use crate::workspace::*;
use adw::prelude::*;
use gtk::{
    accessible::{Property, State},
    glib,
};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

type IntentHandler = Rc<RefCell<Option<Box<dyn Fn(SessionIntent)>>>>;
type RowButtons = Rc<RefCell<BTreeMap<String, glib::WeakRef<gtk::Button>>>>;

pub struct LibraryView {
    pub root: gtk::ScrolledWindow,
    content: gtk::Box,
    list: gtk::ListView,
    model: gtk::gio::ListStore,
    heading: gtk::Label,
    explanation: gtk::Label,
    count: gtk::Label,
    coverage: gtk::Box,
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
        page.append(&label("Game library", "display"));
        let heading = label("Discovering games…", "heading");
        let explanation = label(
            "Looking for installations through supported launchers.",
            "body",
        );
        let count = label("", "metadata");
        page.append(&heading);
        page.append(&explanation);
        page.append(&count);
        let model = gtk::gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::builder()
            .model(&model)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let handler: IntentHandler = Rc::default();
        let buttons: RowButtons = Rc::default();
        let factory = gtk::SignalListItemFactory::new();
        let focus_handler = handler.clone();
        factory.connect_setup(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            item.set_focusable(false);
            let button = gtk::Button::new();
            button.set_has_frame(false);
            button.set_hexpand(true);
            button.set_child(Some(&label("", "body")));
            button.set_action_name(Some("list.activate-item"));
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
            button
                .child()
                .and_downcast::<gtk::Label>()
                .expect("row label")
                .set_label(&text);
            button.update_property(&[Property::Label(&text)]);
            button.set_tooltip_text(Some(&text));
            button.set_action_target_value(Some(&item.position().to_variant()));
            bound_buttons
                .borrow_mut()
                .insert(installation.key.clone(), button.downgrade());
        });
        let unbound_buttons = buttons.clone();
        factory.connect_unbind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            if let Some(object) = item.item().and_downcast::<glib::BoxedAnyObject>() {
                unbound_buttons
                    .borrow_mut()
                    .remove(&object.borrow::<InstallationView>().key);
            }
        });
        let list = gtk::ListView::new(Some(selection), Some(factory));
        list.set_single_click_activate(true);
        list.set_show_separators(true);
        list.add_css_class("installations");
        list.update_property(&[Property::Label("Discovered installations")]);
        page.append(&list);
        let coverage = gtk::Box::new(gtk::Orientation::Vertical, 8);
        coverage.set_widget_name("library-coverage");
        coverage.update_property(&[Property::Label("Discovery coverage")]);
        page.append(&coverage);
        let root = scroll(&page);
        let activation_handler = handler.clone();
        let rows = model.clone();
        let scroller = root.clone();
        list.connect_activate(move |_, position| {
            if let Some(object) = rows.item(position).and_downcast::<glib::BoxedAnyObject>()
                && let Some(handler) = activation_handler.borrow().as_ref()
            {
                let key = object.borrow::<InstallationView>().key.clone();
                handler(SessionIntent::RememberLibrary(ViewAnchor {
                    focused_key: Some(key.clone()),
                    scroll_y: scroller.vadjustment().value(),
                }));
                handler(SessionIntent::Activate(key));
            }
        });
        Self {
            root,
            content: page,
            list,
            model,
            heading,
            explanation,
            count,
            coverage,
            handler,
            buttons,
        }
    }
    pub(super) fn prepend_status(&self, status: &gtk::Box) {
        // ScrolledWindow may insert a Viewport; retain our content explicitly.
        self.content.prepend(status);
    }
    pub fn connect_intent(&self, handler: impl Fn(SessionIntent) + 'static) {
        self.handler.replace(Some(Box::new(handler)));
    }
    pub fn render(&self, session: &WorkspaceSession) {
        // Do not replace stable row objects on navigation, progress or failed refresh.
        let unchanged = self.model.n_items() as usize == session.installations().len()
            && session
                .installations()
                .iter()
                .enumerate()
                .all(|(index, row)| {
                    self.model
                        .item(index as u32)
                        .and_downcast::<glib::BoxedAnyObject>()
                        .is_some_and(|object| *object.borrow::<InstallationView>() == *row)
                });
        if !unchanged {
            self.model.remove_all();
            for row in session.installations() {
                self.model.append(&glib::BoxedAnyObject::new(row.clone()));
            }
        }
        self.heading.set_label(&session.heading());
        self.explanation.set_label(session.explanation());
        self.count.set_visible(session.discovery().is_some());
        self.count.set_label(&match session.installations().len() {
            1 => "1 installation".into(),
            n => format!("{n} installations"),
        });
        self.list.update_state(&[State::Busy(matches!(
            session.discovery_state(),
            DiscoveryState::Pending | DiscoveryState::Refreshing
        ))]);
        clear(&self.coverage);
        self.coverage
            .append(&label("Discovery coverage", "heading"));
        if let Some(view) = session.discovery() {
            let generation = session
                .discovery_generation()
                .expect("discovery generation")
                .0;
            self.coverage.append(&label(
                &format!(
                    "Discovery result {generation}{}",
                    if matches!(
                        session.discovery_state(),
                        DiscoveryState::Refreshing | DiscoveryState::RefreshFailed
                    ) {
                        " · Previous discovery"
                    } else {
                        ""
                    }
                ),
                "metadata",
            ));
            self.coverage.append(&label(
                &format!("{} recorded discovery gaps", view.gaps.len()),
                "metadata",
            ));
            if view.gaps.is_empty() {
                self.coverage.append(&label(EMPTY_GAPS, "body"));
            }
            for gap in &view.gaps {
                self.coverage.append(&label(
                    &format!(
                        "Gap {} · {:?} · {} — {}",
                        gap.index + 1,
                        gap.area,
                        gap.source,
                        issue_text(gap.issue)
                    ),
                    "metadata",
                ));
            }
            self.coverage.append(&label(GAP_LIMIT, "body"));
            self.coverage
                .append(&label("Launcher integrations", "heading"));
            for integration in &view.integrations {
                self.coverage.append(&label(
                    &format!(
                        "{} · {} · Policy: {}",
                        integration.label,
                        integration.detection_label(),
                        integration.policy_label()
                    ),
                    "metadata",
                ));
            }
            self.coverage.append(&label(
                &format!(
                    "{} support tools excluded from the game library",
                    view.excluded_support_tools
                ),
                "metadata",
            ));
            if view.withheld_installations != 0 {
                self.coverage.append(&label(
                    &format!(
                        "{} installation identities could not be safely displayed or selected.",
                        view.withheld_installations
                    ),
                    "metadata",
                ));
            }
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
                .append(&label("Retained session results", "heading"));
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
    pub fn restore(&self, anchor: &ViewAnchor) {
        let position = (0..self.model.n_items()).find(|position| {
            self.model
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
        } else if self.model.n_items() != 0 {
            self.list.grab_focus();
        } else {
            self.heading.set_focusable(true);
            self.heading.grab_focus();
        }
        let adjustment = self.root.vadjustment();
        let value = anchor.scroll_y;
        let buttons = self.buttons.clone();
        let key = anchor.focused_key.clone();
        glib::idle_add_local_once(move || {
            // ListItem itself is deliberately non-focusable; restore the real
            // focusable action child after page visibility and row binding settle.
            let button = key
                .as_ref()
                .and_then(|key| buttons.borrow().get(key).and_then(glib::WeakRef::upgrade));
            if let Some(button) = button {
                button.grab_focus();
            }
            adjustment.set_value(value);
        });
    }
}
