//! Explicit history navigation; the current workspace result is never replaced.
mod pages;
#[cfg(test)]
pub(super) mod tests;
use super::{detail_view::DetailView, *};
use crate::{
    snapshots::{Entry, Id},
    workspace::history::{self, Operation, Reply},
};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

struct Pending {
    token: u64,
    key: String,
    saved_attempt: Option<AttemptToken>,
    removing: bool,
}

type LibraryUpdate = Rc<dyn Fn(Result<history::LibraryResults, &'static str>)>;

pub(super) struct HistoryView {
    pub root: gtk::Box,
    pub actions: gtk::Box,
    pub(super) save: gtk::Button,
    pub(super) open: gtk::Button,
    pub(super) status: gtk::Label,
    parent: glib::WeakRef<gtk::Widget>,
    dialog: adw::Dialog,
    remove_dialog: RefCell<Option<adw::AlertDialog>>,
    back: gtk::Button,
    close: gtk::Button,
    action_orientation: gtk::Box,
    saved_margins: gtk::Box,
    content: gtk::Box,
    scroll: gtk::ScrolledWindow,
    detail: DetailView,
    compare: gtk::Button,
    context: RefCell<Option<(InstallationView, Option<Arc<AttemptRecord>>)>>,
    service: RefCell<Option<history::Service>>,
    pending: RefCell<Option<Pending>>,
    next_token: Cell<u64>,
    collecting: Cell<bool>,
    showing: Cell<bool>,
    saved_page: Cell<bool>,
    all_games: Cell<bool>,
    titles: RefCell<BTreeMap<String, String>>,
    saved: RefCell<BTreeMap<(String, AttemptToken), (Id, u64)>>,
    entries: RefCell<Vec<Entry>>,
    selected: RefCell<BTreeSet<Id>>,
    checks: RefCell<Vec<(Id, gtk::CheckButton)>>,
    visible: Cell<usize>,
    filter_query: RefCell<String>,
    filter_game: RefCell<Option<String>>,
    changed: RefCell<Option<Rc<dyn Fn()>>>,
    library_update: RefCell<Option<LibraryUpdate>>,
    library_reading: Cell<bool>,
    library_dirty: Cell<bool>,
}

impl HistoryView {
    pub(super) fn with_service(
        parent: &impl IsA<gtk::Widget>,
        service: Option<history::Service>,
    ) -> Rc<Self> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.set_widget_name("assessment-history");
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_halign(gtk::Align::Start);
        let save = gtk::Button::with_label("Save assessment");
        save.set_tooltip_text(Some("Keep this displayed attempt locally, including any safely retained evidence. No new collection is performed."));
        let open = gtk::Button::with_label("Saved assessments");
        actions.append(&save);
        actions.append(&open);
        root.append(&actions);
        let status = label("", "metadata");
        root.append(&status);
        status.set_visible(false);
        status.connect_label_notify(|label| label.set_visible(!label.text().is_empty()));
        let content = column();
        let scroll = scroll(&content);
        let shell = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        header.set_show_end_title_buttons(false);
        let back = gtk::Button::with_label("History");
        back.set_tooltip_text(Some("Back to saved assessments"));
        header.pack_start(&back);
        let close = gtk::Button::with_label("Close history");
        header.pack_end(&close);
        shell.add_top_bar(&header);
        shell.set_content(Some(&scroll));
        let toast_overlay = adw::ToastOverlay::new();
        toast_overlay.set_child(Some(&shell));
        let dialog = adw::Dialog::builder()
            .title("Saved assessments")
            .content_width(1000)
            .content_height(800)
            .width_request(300)
            .height_request(360)
            .child(&toast_overlay)
            .build();
        let compact = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            600.0,
            adw::LengthUnit::Sp,
        ));
        let action_orientation = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let saved_margins = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        saved_margins.set_margin_start(16);
        compact.add_setter(&saved_margins, "margin-start", Some(&12i32.to_value()));
        compact.add_setter(
            &action_orientation,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        dialog.add_breakpoint(compact);
        let view = Rc::new(Self {
            root,
            actions,
            save,
            open,
            status,
            parent: parent.as_ref().downgrade(),
            dialog,
            remove_dialog: RefCell::new(None),
            back,
            close: close.clone(),
            action_orientation,
            saved_margins,
            content,
            scroll,
            detail: DetailView::new(),
            compare: gtk::Button::with_label("Compare selected"),
            context: RefCell::new(None),
            service: RefCell::new(service),
            pending: RefCell::new(None),
            next_token: Cell::new(1),
            collecting: Cell::new(false),
            showing: Cell::new(false),
            saved_page: Cell::new(false),
            all_games: Cell::new(false),
            titles: RefCell::default(),
            saved: RefCell::new(BTreeMap::new()),
            entries: RefCell::new(Vec::new()),
            selected: RefCell::new(BTreeSet::new()),
            checks: RefCell::new(Vec::new()),
            visible: Cell::new(50),
            filter_query: RefCell::new(String::new()),
            filter_game: RefCell::new(None),
            changed: RefCell::new(None),
            library_update: RefCell::new(None),
            library_reading: Cell::new(false),
            library_dirty: Cell::new(false),
        });
        let weak = Rc::downgrade(&view);
        view.save.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.save_current();
            }
        });
        let weak = Rc::downgrade(&view);
        view.open.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.open_current();
            }
        });
        let weak = Rc::downgrade(&view);
        view.back.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.request(Operation::List, None);
            }
        });
        let weak = Rc::downgrade(&view);
        view.compare.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                let selected: Vec<_> = v.selected.borrow().iter().cloned().collect();
                if let [a, b] = selected.as_slice() {
                    v.request(Operation::Compare(a.clone(), b.clone()), None);
                }
            }
        });
        let weak = Rc::downgrade(&view);
        close.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade()
                && v.showing.replace(false)
            {
                v.dialog.close();
            }
        });
        let weak = Rc::downgrade(&view);
        view.dialog.connect_closed(move |_| {
            if let Some(v) = weak.upgrade() {
                v.showing.set(false);
                v.all_games.set(false);
                v.cancel_removal();
            }
        });
        let weak = Rc::downgrade(&view);
        view.dialog.connect_current_breakpoint_notify(move |_| {
            if let Some(v) = weak.upgrade() {
                v.sync_content_margins();
            }
        });
        view.sensitivity();
        if let Some(rx) = view
            .service
            .borrow()
            .as_ref()
            .map(history::Service::subscribe)
        {
            let weak = Rc::downgrade(&view);
            glib::MainContext::default().spawn_local(async move {
                while let Ok(event) = rx.recv().await {
                    let Some(v) = weak.upgrade() else {
                        break;
                    };
                    if let Some(svc) = v.service.borrow_mut().as_mut() {
                        svc.acknowledge_event();
                    }
                    v.handle_event(event);
                }
                if let Some(v) = weak.upgrade() {
                    let was_busy = v
                        .service
                        .borrow_mut()
                        .take()
                        .is_some_and(|svc| svc.busy());
                    if was_busy {
                        v.handle_event(history::Event {
                            token: 0,
                            key: String::new(),
                            result: Err(
                                "Local assessment history is unavailable. Reopen the application and retry.",
                            ),
                        });
                    } else {
                        v.changed();
                    }
                }
            });
        }
        view
    }
    fn sync_content_margins(&self) {
        let margin = if self.saved_page.get() {
            0
        } else if self.dialog.current_breakpoint().is_some() {
            12
        } else {
            16
        };
        self.content.set_margin_start(margin);
        self.content.set_margin_end(margin);
    }
    pub(super) fn focus_open(&self) -> bool {
        self.open.is_sensitive()
            && self.open.is_visible()
            && self.open.root().is_some()
            && self
                .open
                .ancestor(gtk::Popover::static_type())
                .is_none_or(|popover| popover.is_visible())
            && self.open.grab_focus()
    }
    pub(super) fn detach_controls(&self) {
        if self.save.parent().as_ref() == Some(self.actions.upcast_ref::<gtk::Widget>()) {
            self.actions.remove(&self.save);
        }
        if self.open.parent().as_ref() == Some(self.actions.upcast_ref::<gtk::Widget>()) {
            self.actions.remove(&self.open);
        }
        if self.status.parent().as_ref() == Some(self.root.upcast_ref::<gtk::Widget>()) {
            self.root.remove(&self.status);
        }
    }
    fn announce(&self, message: &str) {
        if self.root.root().is_some() {
            super::safe_announce(
                &self.root,
                message,
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        } else if let Some(parent) = self.parent.upgrade() {
            super::safe_announce(
                &parent,
                message,
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        }
    }
    fn ensure_dialog_focus(&self) {
        if !self.showing.get() {
            return;
        }
        let focused = self
            .dialog
            .root()
            .and_downcast::<gtk::Window>()
            .and_then(|window| gtk::prelude::GtkWindowExt::focus(&window));
        let valid = focused
            .is_some_and(|w| w == self.back || w == self.close || w.is_ancestor(&self.content));
        if !valid {
            if self.back.is_visible() && self.back.is_sensitive() {
                self.back.grab_focus();
            } else if self.close.is_visible() && self.close.is_sensitive() {
                self.close.grab_focus();
            }
        }
    }
    pub fn connect_library(
        &self,
        callback: impl Fn(Result<history::LibraryResults, &'static str>) + 'static,
    ) {
        self.library_update.replace(Some(Rc::new(callback)));
    }
    pub fn refresh_library(self: &Rc<Self>) {
        if self.library_update.borrow().is_none() {
            return;
        }
        if self.library_reading.replace(true) {
            self.library_dirty.set(true);
            return;
        }
        let store = self.service.borrow().as_ref().map(|s| s.store.clone());
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gtk::gio::spawn_blocking(move || {
                history::library_results(store.as_deref().ok_or("Saved history unavailable.")?)
            })
            .await
            .unwrap_or(Err("Saved history unavailable."));
            if let Some(view) = weak.upgrade() {
                view.library_reading.set(false);
                if view.library_dirty.replace(false) {
                    view.refresh_library();
                } else {
                    let update = view.library_update.borrow().clone();
                    if let Some(update) = update {
                        update(result);
                    }
                }
            }
        });
    }
    pub fn connect_changed(&self, callback: impl Fn() + 'static) {
        self.changed.replace(Some(Rc::new(callback)));
    }
    pub fn set_context(&self, installation: InstallationView, attempt: Option<Arc<AttemptRecord>>) {
        let next = (installation.key.clone(), attempt.as_ref().map(|a| a.token));
        let previous = self
            .context
            .borrow()
            .as_ref()
            .map(|(i, a)| (i.key.clone(), a.as_ref().map(|a| a.token)));
        self.context.replace(Some((installation, attempt)));
        if previous.as_ref() != Some(&next) {
            self.status.set_label("");
            if !self.all_games.get() && previous.as_ref().is_some_and(|(key, _)| key != &next.0) {
                if self.showing.replace(false) {
                    self.dialog.close();
                }
                self.entries.borrow_mut().clear();
                self.selected.borrow_mut().clear();
            }
        }
        self.sensitivity();
    }
    pub fn set_collection_busy(&self, collecting: bool) {
        self.collecting.set(collecting);
        self.sensitivity();
    }
    pub fn busy(&self) -> bool {
        self.pending.borrow().is_some() || self.remove_dialog.borrow().is_some()
    }
    fn sensitivity(&self) {
        let context = self.context.borrow().clone();
        let ready = self.service.borrow().is_some() && !self.busy() && !self.collecting.get();
        let attempt = context.as_ref().and_then(|(_, a)| a.as_ref());
        let saved = attempt.and_then(|a| {
            self.saved
                .borrow()
                .get(&(a.owner_key.clone(), a.token))
                .map(|(_, time)| *time)
        });
        self.save.set_label(if saved.is_some() {
            "Assessment saved"
        } else {
            "Save assessment"
        });
        let can_save =
            ready && saved.is_none() && attempt.is_some_and(|a| history::save_operation(a).is_ok());
        let save_focused = self.save.has_focus();
        self.open.set_sensitive(ready && context.is_some());
        if save_focused
            && !can_save
            && !self.focus_open()
            && let Some(popover) = self
                .save
                .ancestor(gtk::Popover::static_type())
                .and_downcast::<gtk::Popover>()
                .filter(|popover| popover.is_visible())
            && !popover.child_focus(gtk::DirectionType::TabForward)
        {
            let _ = popover.child_focus(gtk::DirectionType::TabBackward);
        }
        self.save.set_sensitive(can_save);
        self.back.set_sensitive(ready);
        self.compare
            .set_sensitive(ready && self.selected.borrow().len() == 2);
        if self.service.borrow().is_none() {
            self.status
                .set_label("Local history is unavailable. Reopen the app to retry.");
        } else if let Some(time) = saved {
            self.status
                .set_label(&format!("Saved locally · captured {}", pages::date(time)));
        }
    }
    fn changed(&self) {
        self.sensitivity();
        let callback = self.changed.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }
    pub(super) fn save_current(self: &Rc<Self>) {
        let attempt = self.context.borrow().as_ref().and_then(|(_, a)| a.clone());
        let Some(attempt) = attempt else {
            return;
        };
        match history::save_operation(&attempt) {
            Ok(operation) => self.request(operation, Some(attempt.token)),
            Err(error) => {
                self.status.set_label(error);
                self.changed();
            }
        }
    }
    pub(super) fn open_current(self: &Rc<Self>) {
        self.open_history(false);
    }
    fn open_history(self: &Rc<Self>, all_games: bool) {
        if self.busy() || self.collecting.get() {
            return;
        }
        let Some(parent) = self.parent.upgrade() else {
            return;
        };
        if !all_games
            && let Some(popover) = self
                .open
                .ancestor(gtk::Popover::static_type())
                .and_downcast::<gtk::Popover>()
            && popover.is_visible()
        {
            let trigger = popover.parent();
            popover.popdown();
            if let Some(trigger) = trigger
                && trigger.is::<gtk::MenuButton>()
                && trigger.is_visible()
                && trigger.is_sensitive()
            {
                trigger.grab_focus();
            }
        }
        self.all_games.set(all_games);
        self.selected.borrow_mut().clear();
        self.entries.borrow_mut().clear();
        self.filter_query.borrow_mut().clear();
        self.filter_game.borrow_mut().take();
        self.visible.set(50);
        self.showing.set(true);
        self.dialog.present(Some(&parent));
        self.request(Operation::List, None);
        self.ensure_dialog_focus();
    }
    pub fn open_all(self: &Rc<Self>) {
        self.open_history(true);
    }
    fn owner(&self, id: &Id) -> Option<String> {
        self.entries
            .borrow()
            .iter()
            .find(|e| &e.id == id)
            .map(|e| e.key.game.to_string())
    }
    fn game_title(&self, key: &str) -> String {
        self.titles
            .borrow()
            .get(key)
            .cloned()
            .or_else(|| {
                self.context
                    .borrow()
                    .as_ref()
                    .filter(|(i, _)| i.key == key)
                    .map(|(i, _)| i.title.clone())
            })
            .unwrap_or_else(|| key.to_string())
    }
    fn request(self: &Rc<Self>, operation: Operation, saved_attempt: Option<AttemptToken>) {
        if self.busy() || self.collecting.get() {
            return;
        }
        let (operation, key) = if self.all_games.get() && self.showing.get() {
            match &operation {
                Operation::List => (Operation::ListAll, String::new()),
                Operation::Load(id) | Operation::Remove(id) | Operation::Compare(id, _) => {
                    let Some(key) = self.owner(id) else { return };
                    (operation, key)
                }
                _ => return,
            }
        } else {
            let Some(key) = self.context.borrow().as_ref().map(|(i, _)| i.key.clone()) else {
                return;
            };
            (operation, key)
        };
        let token = self.next_token.get();
        self.next_token.set(token.saturating_add(1));
        let removing = matches!(operation, Operation::Remove(_));
        let result = self
            .service
            .borrow_mut()
            .as_mut()
            .ok_or("Local history is unavailable.")
            .and_then(|s| {
                s.submit(history::Request {
                    token,
                    key: key.clone(),
                    operation,
                })
            });
        match result {
            Ok(()) => {
                self.pending.replace(Some(Pending {
                    token,
                    key,
                    saved_attempt,
                    removing,
                }));
                if saved_attempt.is_some() {
                    self.status.set_label("Saving assessment locally…");
                } else if removing {
                    self.message("Removing saved assessment…", "Removing this local copy.");
                } else {
                    self.message("Opening saved assessments…", "Reading local history.");
                }
            }
            Err(error) => self.error(error, saved_attempt.is_some(), removing),
        }
        self.changed();
        self.ensure_dialog_focus();
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn poll(self: &Rc<Self>) {
        loop {
            let event = self
                .service
                .borrow_mut()
                .as_mut()
                .and_then(history::Service::receive);
            let Some(event) = event else {
                break;
            };
            self.handle_event(event);
        }
    }
    fn handle_event(self: &Rc<Self>, event: history::Event) {
        let pending = self.pending.take();
        let Some(pending) = pending else {
            return;
        };
        if event.token != 0 && (event.token != pending.token || event.key != pending.key) {
            self.pending.replace(Some(pending));
            return;
        }
        let current = (self.all_games.get() && self.showing.get())
            || self
                .context
                .borrow()
                .as_ref()
                .is_some_and(|(i, _)| i.key == pending.key);
        match event.result {
            Ok(Reply::Saved { id, finished_ms }) => {
                self.refresh_library();
                if let Some(token) = pending.saved_attempt {
                    self.saved
                        .borrow_mut()
                        .insert((pending.key, token), (id, finished_ms));
                    if self.saved.borrow().len() > 128 {
                        self.saved.borrow_mut().pop_first();
                    }
                }
                if current {
                    self.announce("Assessment saved locally");
                }
            }
            Ok(Reply::Removed { id, warning }) => {
                self.refresh_library();
                self.saved.borrow_mut().retain(|_, (saved, _)| saved != &id);
                if current {
                    self.entries.borrow_mut().retain(|entry| entry.id != id);
                    self.selected.borrow_mut().remove(&id);
                    self.status
                        .set_label(warning.unwrap_or("Saved assessment removed."));
                    if self.showing.get() {
                        self.render_list();
                        self.content.prepend(
                            &adw::Banner::builder()
                                .title(warning.unwrap_or("Saved assessment removed."))
                                .use_markup(false)
                                .revealed(true)
                                .build(),
                        );
                    }
                    self.announce("Saved assessment removed");
                }
            }
            Ok(reply) if current && self.showing.get() => match reply {
                Reply::Listed { entries, titles } => {
                    self.titles.replace(titles);
                    self.entries.replace(entries);
                    self.render_list();
                }
                Reply::Loaded(saved) => self.render_saved(saved),
                Reply::Compared(compared) => self.render_comparison(compared),
                Reply::Saved { .. } | Reply::Removed { .. } => unreachable!(),
            },
            Err(error) if current => {
                self.error(error, pending.saved_attempt.is_some(), pending.removing)
            }
            _ => {}
        }
        self.changed();
        self.ensure_dialog_focus();
    }
    fn error(&self, error: &str, save: bool, removing: bool) {
        if save {
            self.status
                .set_label(&format!("Assessment was not saved. {error}"));
        } else if self.showing.get() {
            self.message(
                if removing {
                    "Assessment was not removed"
                } else {
                    "Saved assessment unavailable"
                },
                error,
            );
        }
    }
    fn cancel_removal(&self) {
        let dialog = self.remove_dialog.take();
        if let Some(dialog) = dialog {
            dialog.close();
        }
    }
    fn confirm_removal(self: &Rc<Self>, id: Id, finished_ms: u64) {
        if self.busy() || self.collecting.get() || !self.showing.get() {
            return;
        }
        let Some(owner) = self.owner(&id) else {
            return;
        };
        let dialog = adw::AlertDialog::builder()
            .heading("Remove saved assessment?")
            .body(format!("{}\nCaptured {}\n\nPermanently remove this local copy and any attached history mark. Your current result and game settings are kept.", self.game_title(&owner), pages::date(finished_ms)))
            .build();
        dialog.set_widget_name("history-remove-confirmation");
        dialog.add_responses(&[
            ("keep", "Keep assessment"),
            ("remove", "Remove saved assessment"),
        ]);
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("keep"));
        dialog.set_close_response("keep");
        dialog.set_focus(dialog.default_widget().as_ref());
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            if let Some(v) = weak.upgrade() {
                v.remove_dialog.take();
                if response == "remove"
                    && v.showing.get()
                    && v.owner(&id).as_ref() == Some(&owner)
                    && (v.all_games.get()
                        || v.context
                            .borrow()
                            .as_ref()
                            .is_some_and(|(current, _)| current.key == owner))
                {
                    v.request(Operation::Remove(id.clone()), None);
                }
                v.changed();
            }
        });
        let weak = Rc::downgrade(self);
        dialog.connect_closed(move |_| {
            if let Some(v) = weak.upgrade() {
                v.remove_dialog.take();
                v.changed();
            }
        });
        self.remove_dialog.replace(Some(dialog.clone()));
        dialog.present(Some(&self.content));
        self.changed();
    }
    pub fn finish(&self) {
        if let Some(service) = self.service.take() {
            service.finish();
        }
    }
}
