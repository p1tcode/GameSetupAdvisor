//! Shared suppression/in-flight state and async read-back helpers for profile `gtk::Switch` controls.
use adw::prelude::*;
use gtk::glib;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

#[derive(Clone)]
pub(super) struct ProfileSwitchGuard {
    suppress: Rc<Cell<bool>>,
    next_id: Rc<Cell<u64>>,
    flights: Rc<RefCell<BTreeMap<u64, Option<String>>>>,
}

impl ProfileSwitchGuard {
    pub fn new() -> Self {
        Self {
            suppress: Rc::new(Cell::new(false)),
            next_id: Rc::new(Cell::new(1)),
            flights: Rc::new(RefCell::new(BTreeMap::new())),
        }
    }

    pub fn is_suppressed(&self) -> bool {
        self.suppress.get()
    }

    pub fn should_ignore_signal(&self) -> bool {
        self.suppress.get() || self.is_in_flight()
    }

    pub fn is_in_flight(&self) -> bool {
        !self.flights.borrow().is_empty()
    }

    pub fn is_in_flight_for(&self, key: &str) -> bool {
        self.flights
            .borrow()
            .values()
            .any(|k| k.as_deref() == Some(key))
    }

    fn is_in_flight_for_opt(&self, key: Option<&str>) -> bool {
        match key {
            Some(k) => self.is_in_flight_for(k),
            None => self.is_in_flight(),
        }
    }

    pub fn begin_flight(&self, switch: &gtk::Switch) {
        let _ = self.begin_flight_for(switch, None);
    }

    pub fn begin_flight_for(&self, switch: &gtk::Switch, key: Option<&str>) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id.saturating_add(1));
        self.flights.borrow_mut().insert(id, key.map(str::to_owned));
        switch.set_sensitive(false);
        id
    }

    pub fn end_flight(&self, switch: Option<&gtk::Switch>) {
        self.flights.borrow_mut().clear();
        if let Some(sw) = switch {
            sw.set_sensitive(true);
        }
    }

    pub fn end_flight_id(&self, id: u64, active_key: Option<&str>, switch: Option<&gtk::Switch>) {
        self.flights.borrow_mut().remove(&id);
        if let Some(sw) = switch {
            sw.set_sensitive(!self.is_in_flight_for_opt(active_key));
        }
    }

    pub fn set_synced(&self, switch: &gtk::Switch, active: bool) {
        self.suppress.set(true);
        switch.set_active(active);
        switch.set_state(active);
        self.suppress.set(false);
    }

    /// Finish an in-flight switch toggle by loading authoritative state on a blocking thread,
    /// clearing `in_flight` + restoring sensitivity, and invoking `on_ready` on the GTK main thread.
    pub fn finish_with_blocking_read<T: Send + 'static>(
        &self,
        switch: glib::WeakRef<gtk::Switch>,
        res: Result<(), String>,
        read_fn: impl FnOnce() -> T + Send + 'static,
        on_ready: impl FnOnce(Option<gtk::Switch>, Result<(), String>, T) + 'static,
    ) {
        let guard = self.clone();
        glib::MainContext::default().spawn_local(async move {
            let loaded = gtk::gio::spawn_blocking(read_fn).await;
            let sw_opt = switch.upgrade();
            guard.end_flight(sw_opt.as_ref());
            match loaded {
                Ok(value) => on_ready(sw_opt, res, value),
                Err(_) => {
                    if let Some(sw) = sw_opt
                        && let Err(err) = res
                    {
                        super::show_toast(&sw, &format!("Could not update setting: {err}"));
                    }
                }
            }
        });
    }

    /// Finish a keyed in-flight switch toggle, preserving sensitivity if the user switched games.
    pub fn finish_with_blocking_read_for<T: Send + 'static>(
        &self,
        id: u64,
        switch: glib::WeakRef<gtk::Switch>,
        res: Result<(), String>,
        active_key_fn: impl FnOnce() -> Option<String> + 'static,
        read_fn: impl FnOnce() -> T + Send + 'static,
        on_ready: impl FnOnce(Option<gtk::Switch>, Result<(), String>, T) + 'static,
    ) {
        let guard = self.clone();
        glib::MainContext::default().spawn_local(async move {
            let loaded = gtk::gio::spawn_blocking(read_fn).await;
            let sw_opt = switch.upgrade();
            let active_key = active_key_fn();
            guard.end_flight_id(id, active_key.as_deref(), sw_opt.as_ref());
            match loaded {
                Ok(value) => on_ready(sw_opt, res, value),
                Err(_) => {
                    if let Some(sw) = sw_opt
                        && let Err(err) = res
                    {
                        super::show_toast(&sw, &format!("Could not update setting: {err}"));
                    }
                }
            }
        });
    }
}
