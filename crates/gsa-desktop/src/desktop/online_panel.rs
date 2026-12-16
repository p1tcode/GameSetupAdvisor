//! Game workspace card for 1-click ProtonDB/PCGamingWiki links, local `umu-protonfixes`
//! workarounds, and strictly opt-in online lookups with per-session caching.
use super::{
    clear, label,
    save_state::{SaveCompletion, SaveCoordinator, SaveDispatch},
    show_toast,
};
use crate::{
    collection::{LocalProtonfix, ProtonfixSummary},
    network::{
        CurlTransport, NetworkPreferences, ProtonDbResult, ProtonDbSummary, TITLE_ONLY_NOTE,
        UpstreamProtonfixResult, load_preferences, lookup_online, save_preferences,
    },
    workspace::links::WorkspaceLinks,
};
use adw::prelude::*;
use gtk::{accessible::Property, glib};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    rc::{Rc, Weak},
};

pub(super) type OnlineResult = Result<gsa_collect::network::OnlineLookupResult, String>;

struct LookupMsg {
    game_key: String,
    app_id: Option<u32>,
    result: OnlineResult,
}

#[derive(Clone)]
struct ActiveWidgets {
    game_key: String,
    app_id: Option<u32>,
    opt_switch: glib::WeakRef<gtk::Switch>,
    check_btn: glib::WeakRef<gtk::Button>,
    results_box: glib::WeakRef<gtk::Box>,
    compact_badge: Option<glib::WeakRef<gtk::Box>>,
}

#[cfg(test)]
type SavePrefHook = std::sync::Arc<dyn Fn(NetworkPreferences) -> Result<(), String> + Send + Sync>;

pub(super) struct OnlineController {
    self_weak: Weak<Self>,
    opted_in: Cell<bool>,
    user_set_opted_in: Cell<bool>,
    suppress_switch: Cell<bool>,
    save_coord: SaveCoordinator,
    save_toast_anchor: RefCell<Option<glib::WeakRef<gtk::Widget>>>,
    #[cfg(test)]
    save_hook: RefCell<Option<SavePrefHook>>,
    active_game_key: RefCell<Option<String>>,
    in_flight: RefCell<BTreeSet<(String, Option<u32>)>>,
    cache: RefCell<BTreeMap<(String, Option<u32>), OnlineResult>>,
    last_failures: RefCell<BTreeMap<(String, Option<u32>), OnlineResult>>,
    sender: async_channel::Sender<LookupMsg>,
    #[cfg_attr(not(test), allow(dead_code))]
    receiver: async_channel::Receiver<LookupMsg>,
    active_widgets: RefCell<Option<ActiveWidgets>>,
}

fn has_transient_error(result: &OnlineResult) -> bool {
    match result {
        Err(_) => true,
        Ok(res) => {
            matches!(res.protondb, Some(ProtonDbResult::Error(_)))
                || matches!(
                    res.upstream_protonfix,
                    Some(UpstreamProtonfixResult::Error(_))
                )
        }
    }
}

impl OnlineController {
    pub fn new() -> Rc<Self> {
        let ctrl = Self::with_opted_in(false);
        let weak_ctrl = Rc::downgrade(&ctrl);
        glib::MainContext::default().spawn_local(async move {
            let enabled = gtk::gio::spawn_blocking(|| load_preferences().is_ok_and(|p| p.enabled))
                .await
                .unwrap_or(false);
            if let Some(ctrl) = weak_ctrl.upgrade()
                && !ctrl.user_set_opted_in.get()
            {
                ctrl.opted_in.set(enabled);
                ctrl.refresh_active_widgets();
            }
        });
        ctrl
    }

    pub fn with_opted_in(enabled: bool) -> Rc<Self> {
        let (sender, receiver) = async_channel::unbounded();
        let ctrl = Rc::new_cyclic(|weak| Self {
            self_weak: weak.clone(),
            opted_in: Cell::new(enabled),
            user_set_opted_in: Cell::new(false),
            suppress_switch: Cell::new(false),
            save_coord: SaveCoordinator::new(),
            save_toast_anchor: RefCell::new(None),
            #[cfg(test)]
            save_hook: RefCell::new(None),
            active_game_key: RefCell::new(None),
            in_flight: RefCell::new(BTreeSet::new()),
            cache: RefCell::new(BTreeMap::new()),
            last_failures: RefCell::new(BTreeMap::new()),
            sender,
            receiver: receiver.clone(),
            active_widgets: RefCell::new(None),
        });
        let weak_ctrl = Rc::downgrade(&ctrl);
        glib::MainContext::default().spawn_local(async move {
            while let Ok(msg) = receiver.recv().await {
                let Some(ctrl) = weak_ctrl.upgrade() else {
                    break;
                };
                if ctrl.handle_msg(msg) {
                    ctrl.refresh_active_widgets();
                }
            }
        });
        ctrl
    }

    pub fn set_active_game(&self, key: Option<&str>) {
        *self.active_game_key.borrow_mut() = key.map(str::to_owned);
        if key.is_none() {
            *self.active_widgets.borrow_mut() = None;
        }
    }

    #[cfg(test)]
    pub fn active_game(&self) -> Option<String> {
        self.active_game_key.borrow().clone()
    }

    #[cfg(test)]
    pub fn cache_entry(&self, key: &str, app_id: Option<u32>) -> Option<OnlineResult> {
        self.cache.borrow().get(&(key.to_owned(), app_id)).cloned()
    }

    pub fn is_opted_in(&self) -> bool {
        self.opted_in.get()
    }

    pub fn set_opted_in(&self, enabled: bool, host: Option<&gtk::Widget>) {
        self.user_set_opted_in.set(true);
        self.opted_in.set(enabled);
        self.refresh_active_widgets();
        *self.save_toast_anchor.borrow_mut() = host.map(glib::object::ObjectExt::downgrade);
        self.spawn_next_save();
    }

    fn spawn_next_save(&self) {
        let SaveDispatch::Start { seq } = self.save_coord.request_save() else {
            return;
        };
        let host_w = self.save_toast_anchor.borrow().clone();
        let prefs = NetworkPreferences {
            schema_version: 1,
            enabled: self.opted_in.get(),
        };
        let write_lock = self.save_coord.write_lock().clone();
        #[cfg(test)]
        let save_hook = self.save_hook.borrow().clone();
        let ctrl_w = self.self_weak.clone();
        glib::MainContext::default().spawn_local(async move {
            let res = gtk::gio::spawn_blocking(move || {
                SaveCoordinator::try_write_sequenced(&write_lock, seq, || {
                    #[cfg(test)]
                    if let Some(hook) = save_hook {
                        return hook(prefs);
                    }
                    save_preferences(&prefs).map_err(|e| e.to_string())
                })
            })
            .await
            .unwrap_or_else(|_| Err("Background preference save failed.".to_owned()));
            let Some(ctrl) = ctrl_w.upgrade() else {
                return;
            };
            let completion = ctrl.save_coord.complete_save(seq);
            if completion == SaveCompletion::StaleIgnored {
                return;
            }
            if let Err(err) = res
                && let Some(widget) = host_w.and_then(|w| w.upgrade())
            {
                show_toast(
                    &widget,
                    &format!("Could not save network preference: {err}"),
                );
            }
            if completion == SaveCompletion::Retrigger {
                ctrl.spawn_next_save();
            }
        });
    }

    pub fn flush_pending_save(&self) {
        let Some(seq) = self.save_coord.begin_flush() else {
            return;
        };
        self.save_toast_anchor.borrow_mut().take();
        let prefs = NetworkPreferences {
            schema_version: 1,
            enabled: self.opted_in.get(),
        };
        #[cfg(test)]
        let save_hook = self.save_hook.borrow().clone();
        if let Err(err) =
            SaveCoordinator::try_write_sequenced(self.save_coord.write_lock(), seq, || {
                #[cfg(test)]
                if let Some(hook) = save_hook {
                    return hook(prefs);
                }
                save_preferences(&prefs).map_err(|e| e.to_string())
            })
        {
            tracing::warn!(%err, "failed to flush network preference on quit");
        }
    }

    fn handle_msg(&self, msg: LookupMsg) -> bool {
        let lookup_key = (msg.game_key.clone(), msg.app_id);
        self.in_flight.borrow_mut().remove(&lookup_key);
        let cache_key = lookup_key;
        if has_transient_error(&msg.result) {
            self.last_failures
                .borrow_mut()
                .insert(cache_key, msg.result);
        } else {
            self.last_failures.borrow_mut().remove(&cache_key);
            self.cache.borrow_mut().insert(cache_key, msg.result);
        }
        // Stale-key guard: only mutate GTK widgets when active_game_key still matches.
        self.active_game_key.borrow().as_deref() == Some(msg.game_key.as_str())
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn poll(&self) {
        let mut updated = false;
        while let Ok(msg) = self.receiver.try_recv() {
            if self.handle_msg(msg) {
                updated = true;
            }
        }
        if updated {
            self.refresh_active_widgets();
        }
    }

    pub fn start_lookup(self: &Rc<Self>, game_key: String, app_id: Option<u32>) {
        if !self.opted_in.get() {
            self.refresh_active_widgets();
            return;
        }
        if self.active_game_key.borrow().as_deref() != Some(game_key.as_str()) {
            return;
        }
        if self
            .cache
            .borrow()
            .contains_key(&(game_key.clone(), app_id))
        {
            self.refresh_active_widgets();
            return;
        }
        let lookup_key = (game_key.clone(), app_id);
        if self.in_flight.borrow().contains(&lookup_key) {
            return;
        }

        // Title-only fallback needs no network thread or curl subprocess.
        if app_id.filter(|&id| id > 0).is_none() {
            let res = Ok(gsa_collect::network::OnlineLookupResult {
                app_id: None,
                note: Some(TITLE_ONLY_NOTE.to_owned()),
                protondb: None,
                upstream_protonfix: None,
            });
            self.cache.borrow_mut().insert((game_key, app_id), res);
            self.refresh_active_widgets();
            return;
        }

        self.in_flight.borrow_mut().insert(lookup_key.clone());
        self.last_failures.borrow_mut().remove(&lookup_key);
        self.refresh_active_widgets();

        let tx = self.sender.clone();
        let req_key = game_key;
        gtk::gio::spawn_blocking(move || {
            let result =
                lookup_online(&CurlTransport::new(), true, app_id).map_err(|e| e.to_string());
            let _ = tx.send_blocking(LookupMsg {
                game_key: req_key,
                app_id,
                result,
            });
        });
    }

    #[cfg(test)]
    pub fn deliver_test_message(&self, game_key: &str, app_id: Option<u32>, result: OnlineResult) {
        let _ = self.sender.try_send(LookupMsg {
            game_key: game_key.to_owned(),
            app_id,
            result,
        });
        self.poll();
    }

    fn refresh_active_widgets(&self) {
        let Some(widgets) = self.active_widgets.borrow().clone() else {
            return;
        };
        if self.active_game_key.borrow().as_deref() != Some(widgets.game_key.as_str()) {
            return;
        }
        let opted_in = self.opted_in.get();
        let is_loading = self
            .in_flight
            .borrow()
            .contains(&(widgets.game_key.clone(), widgets.app_id));

        if let Some(sw) = widgets.opt_switch.upgrade()
            && (sw.is_active() != opted_in || sw.state() != opted_in)
        {
            self.suppress_switch.set(true);
            sw.set_active(opted_in);
            sw.set_state(opted_in);
            self.suppress_switch.set(false);
        }
        if let Some(btn) = widgets.check_btn.upgrade() {
            btn.set_sensitive(opted_in && !is_loading);
            btn.set_label(if is_loading {
                "Checking…"
            } else {
                "Check Online Sources"
            });
        }
        if let Some(results_box) = widgets.results_box.upgrade() {
            clear(&results_box);
            if is_loading {
                results_box.append(&label(
                    "Checking ProtonDB and upstream umu-protonfixes…",
                    "metadata",
                ));
            } else if let Some(cached) = self
                .cache
                .borrow()
                .get(&(widgets.game_key.clone(), widgets.app_id))
            {
                render_online_result(&results_box, cached);
            } else if opted_in
                && let Some(failure) = self
                    .last_failures
                    .borrow()
                    .get(&(widgets.game_key.clone(), widgets.app_id))
            {
                render_online_result(&results_box, failure);
                let retry_btn = gtk::Button::with_label("Retry");
                retry_btn.set_widget_name("gsa-online-retry-btn");
                retry_btn.set_halign(gtk::Align::Start);
                retry_btn.add_css_class("suggested-action");
                retry_btn.update_property(&[Property::Description("Retry online lookup")]);
                let weak_ctrl = self.self_weak.clone();
                let req_key = widgets.game_key.clone();
                let req_app_id = widgets.app_id;
                retry_btn.connect_clicked(move |_| {
                    if let Some(ctrl) = weak_ctrl.upgrade() {
                        ctrl.start_lookup(req_key.clone(), req_app_id);
                    }
                });
                results_box.append(&retry_btn);
            } else if !opted_in {
                results_box.append(&label(
                    "Offline by default. Enable online lookups above to fetch ProtonDB ratings and upstream umu-protonfixes.",
                    "metadata",
                ));
            } else {
                results_box.append(&label(
                    "Click Check Online Sources to fetch ProtonDB ratings and upstream umu-protonfixes for this game.",
                    "metadata",
                ));
            }
        }
        if let Some(badge_box) = widgets
            .compact_badge
            .as_ref()
            .and_then(glib::WeakRef::upgrade)
        {
            clear(&badge_box);
            let mut has_badge = false;
            if is_loading {
                let chip = label("Checking…", "gsa-tweak-micro-chip");
                chip.add_css_class("gsa-neutral");
                badge_box.append(&chip);
                has_badge = true;
            } else if let Some(Ok(res)) = self
                .cache
                .borrow()
                .get(&(widgets.game_key.clone(), widgets.app_id))
                && let Some(ProtonDbResult::Found(summary)) = &res.protondb
            {
                let chip = label(
                    &format!("ProtonDB: {}", summary.tier.to_ascii_uppercase()),
                    "gsa-tweak-micro-chip",
                );
                chip.add_css_class(protondb_badge_tone(&summary.tier));
                if let Some(score) = summary.score {
                    chip.set_tooltip_text(Some(&format!(
                        "ProtonDB {} · score {:.0}% ({} reports)",
                        summary.tier,
                        score * 100.0,
                        summary.total.unwrap_or(0)
                    )));
                }
                badge_box.append(&chip);
                has_badge = true;
            }
            badge_box.set_visible(has_badge);
        }
    }
}

pub(super) fn format_protonfix_summary(summary: &ProtonfixSummary) -> String {
    let mut parts = Vec::new();
    if !summary.vkd3d_config_tokens.is_empty() {
        parts.push(format!(
            "VKD3D_CONFIG=[{}]",
            summary.vkd3d_config_tokens.join(", ")
        ));
    }
    if !summary.env_vars.is_empty() {
        let vars = summary
            .env_vars
            .iter()
            .map(|e| format!("{}={}", e.key, e.value))
            .collect::<Vec<_>>()
            .join(", ");
        parts.push(format!("env: {vars}"));
    }
    if !summary.protontricks.is_empty() {
        parts.push(format!("protontricks: {}", summary.protontricks.join(", ")));
    }
    if !summary.winedll_overrides.is_empty() {
        parts.push(format!("winedll: {}", summary.winedll_overrides.join(", ")));
    }
    if !summary.flags.is_empty() {
        parts.push(format!("flags: {}", summary.flags.join(", ")));
    }
    if parts.is_empty() {
        if summary.has_fix {
            "Gamefix script present (no recognized static tokens)".into()
        } else {
            "No recognized workarounds".into()
        }
    } else {
        parts.join(" · ")
    }
}

fn protondb_badge_tone(tier: &str) -> &'static str {
    match tier.to_ascii_lowercase().as_str() {
        "platinum" | "native" => "gsa-good",
        "gold" | "silver" => "gsa-accent",
        "bronze" => "gsa-medium",
        "borked" => "gsa-high",
        _ => "gsa-neutral",
    }
}

fn render_protondb_summary(container: &gtk::Box, summary: &ProtonDbSummary) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let tier_label = summary.tier.to_ascii_uppercase();
    let badge = label(&format!("ProtonDB: {tier_label}"), "gsa-diag-chip");
    badge.add_css_class(protondb_badge_tone(&summary.tier));
    badge.set_wrap(false);
    badge.set_valign(gtk::Align::Center);
    row.append(&badge);

    let mut details = Vec::new();
    if let Some(score) = summary.score {
        details.push(format!("score {:.0}%", score * 100.0));
    }
    if let Some(total) = summary.total {
        details.push(format!("{total} reports"));
    }
    if let Some(conf) = &summary.confidence {
        details.push(format!("confidence: {conf}"));
    }
    if let Some(trend) = &summary.trending_tier {
        details.push(format!("trending: {trend}"));
    }
    if !details.is_empty() {
        let info = label(&details.join(" · "), "metadata");
        info.set_hexpand(true);
        info.set_valign(gtk::Align::Center);
        row.append(&info);
    }
    container.append(&row);
}

fn render_online_result(container: &gtk::Box, result: &OnlineResult) {
    match result {
        Ok(res) => {
            if let Some(note) = &res.note {
                container.append(&label(note, "metadata"));
            }
            if let Some(pdb) = &res.protondb {
                match pdb {
                    ProtonDbResult::Found(summary) => render_protondb_summary(container, summary),
                    ProtonDbResult::NotFound => {
                        container.append(&label("ProtonDB: no summary found.", "metadata"));
                    }
                    ProtonDbResult::Error(err) => {
                        container
                            .append(&label(&format!("ProtonDB lookup error: {err}"), "metadata"));
                    }
                }
            }
            if let Some(fix) = &res.upstream_protonfix {
                match fix {
                    UpstreamProtonfixResult::Found(summary) => {
                        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 2);
                        box_.add_css_class("gsa-kv-row");
                        box_.append(&label("Upstream umu-protonfixes", "gsa-setting-title"));
                        box_.append(&label(&format_protonfix_summary(summary), "metadata"));
                        container.append(&box_);
                    }
                    UpstreamProtonfixResult::NotFound => {
                        container.append(&label(
                            "Upstream umu-protonfixes: no gamefix script found.",
                            "metadata",
                        ));
                    }
                    UpstreamProtonfixResult::Error(err) => {
                        container.append(&label(
                            &format!("Upstream umu-protonfixes error: {err}"),
                            "metadata",
                        ));
                    }
                }
            }
        }
        Err(err) => {
            container.append(&label(&format!("Online lookup error: {err}"), "metadata"));
        }
    }
}

#[cfg(test)]
fn link_button(caption: &str, url: &str, widget_name: &str) -> gtk::Button {
    let lbl = gtk::Label::builder()
        .label(caption)
        .single_line_mode(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .halign(gtk::Align::Center)
        .build();
    let btn = gtk::Button::builder().child(&lbl).build();
    btn.set_widget_name(widget_name);
    btn.add_css_class("gsa-link-btn");
    btn.set_hexpand(true);
    btn.set_halign(gtk::Align::Fill);
    btn.set_tooltip_text(Some(url));
    btn.update_property(&[
        Property::Label(&format!("Open {caption}")),
        Property::Description(url),
    ]);
    let target_url = url.to_owned();
    btn.connect_clicked(move |button| {
        let parent = button.root().and_then(|r| r.downcast::<gtk::Window>().ok());
        gtk::UriLauncher::new(&target_url).launch(
            parent.as_ref(),
            gtk::gio::Cancellable::NONE,
            |_| {},
        );
    });
    btn
}

/// Build the game workspace card containing 1-click links, local `umu-protonfixes`
/// workarounds, and opt-in online lookup controls.
#[cfg(test)]
pub(super) fn build_panel(
    controller: &Rc<OnlineController>,
    game_key: &str,
    app_id: Option<u32>,
    links: &WorkspaceLinks,
    local_protonfixes: &[LocalProtonfix],
    is_live: bool,
) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    card.add_css_class("card");
    card.add_css_class("gsa-overview");
    card.set_widget_name("gsa-online-links-card");

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = label("Community & Protonfixes", "heading");
    title.set_hexpand(true);
    head.append(&title);
    if let Some(id) = app_id.filter(|&i| i > 0) {
        let id_chip = label(&format!("AppID {id}"), "gsa-diag-chip");
        id_chip.set_wrap(false);
        id_chip.set_valign(gtk::Align::Center);
        head.append(&id_chip);
    }
    card.append(&head);

    // 1-click links (available immediately, even before Assess)
    let links_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    links_row.set_hexpand(true);
    links_row.set_halign(gtk::Align::Fill);
    links_row.set_widget_name("gsa-workspace-links-row");
    for btn in [
        Some(link_button(
            links.protondb_label,
            &links.protondb_url,
            "gsa-link-protondb",
        )),
        Some(link_button(
            links.pcgamingwiki_label,
            &links.pcgamingwiki_url,
            "gsa-link-pcgamingwiki",
        )),
        links
            .upstream_protonfixes_url
            .as_ref()
            .map(|url| link_button("umu-protonfixes", url, "gsa-link-protonfixes")),
    ]
    .into_iter()
    .flatten()
    {
        links_row.append(&btn);
    }
    card.append(&links_row);

    // Local umu-protonfixes workarounds (after Assess)
    if !local_protonfixes.is_empty() {
        let local_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        local_box.set_widget_name("gsa-local-protonfixes-box");
        local_box.append(&label("Local umu-protonfixes workarounds", "metadata"));
        for fix in local_protonfixes {
            let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
            row.add_css_class("gsa-kv-row");
            row.append(&label(&fix.source_kind, "gsa-setting-title"));
            row.append(&label(
                &format_protonfix_summary(&fix.workarounds),
                "metadata",
            ));
            local_box.append(&row);
        }
        card.append(&local_box);
    }

    if is_live {
        card.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        let toggle_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let switch_lbl = label("Enable online ProtonDB & umu-protonfixes lookups", "body");
        switch_lbl.set_hexpand(true);
        switch_lbl.set_valign(gtk::Align::Center);

        let opt_switch = gtk::Switch::new();
        opt_switch.set_widget_name("gsa-online-opt-in-switch");
        opt_switch.set_valign(gtk::Align::Center);
        opt_switch.set_active(controller.opted_in.get());
        opt_switch.update_property(&[Property::Label(
            "Enable online ProtonDB and umu-protonfixes lookups",
        )]);
        toggle_row.append(&switch_lbl);
        toggle_row.append(&opt_switch);
        card.append(&toggle_row);

        let action_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let check_btn = gtk::Button::with_label("Check Online Sources");
        check_btn.set_widget_name("gsa-check-online-btn");
        check_btn.add_css_class("suggested-action");
        check_btn.set_halign(gtk::Align::Start);
        check_btn.set_sensitive(controller.opted_in.get());
        check_btn.update_property(&[Property::Label("Check Online Sources")]);
        action_row.append(&check_btn);
        card.append(&action_row);

        let results_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        results_box.set_widget_name("gsa-online-results");
        card.append(&results_box);

        controller.set_active_game(Some(game_key));
        *controller.active_widgets.borrow_mut() = Some(ActiveWidgets {
            game_key: game_key.to_owned(),
            app_id,
            opt_switch: opt_switch.downgrade(),
            check_btn: check_btn.downgrade(),
            results_box: results_box.downgrade(),
            compact_badge: None,
        });
        controller.refresh_active_widgets();

        let ctrl_sw = Rc::downgrade(controller);
        opt_switch.connect_state_set(move |sw, state| {
            if let Some(ctrl) = ctrl_sw.upgrade() {
                if ctrl.suppress_switch.get() {
                    return glib::Propagation::Proceed;
                }
                ctrl.set_opted_in(state, Some(sw.upcast_ref()));
            }
            glib::Propagation::Proceed
        });

        let ctrl_btn = Rc::downgrade(controller);
        let req_key = game_key.to_owned();
        check_btn.connect_clicked(move |_| {
            if let Some(ctrl) = ctrl_btn.upgrade() {
                ctrl.start_lookup(req_key.clone(), app_id);
            }
        });
    }

    card
}

fn compact_link_button(title: &str, url: &str, widget_name: &str) -> gtk::Button {
    let lbl = gtk::Label::builder()
        .label(title)
        .single_line_mode(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    let btn = gtk::Button::builder().child(&lbl).build();
    btn.set_widget_name(widget_name);
    btn.add_css_class("flat");
    btn.add_css_class("gsa-compact-link-btn");
    btn.set_valign(gtk::Align::Center);
    btn.update_property(&[Property::Label(&format!("Open {title} in browser"))]);
    btn.set_tooltip_text(Some(url));
    let url_owned = url.to_owned();
    btn.connect_clicked(move |b| {
        if !url_owned.starts_with("https://") {
            show_toast(b, "Blocked non-HTTPS link");
            return;
        }
        let launcher = gtk::UriLauncher::new(&url_owned);
        let parent = b.root().and_then(|r| r.downcast::<gtk::Window>().ok());
        let anchor = b.clone();
        launcher.launch(parent.as_ref(), gtk::gio::Cancellable::NONE, move |res| {
            if let Err(err) = res {
                show_toast(&anchor, &format!("Could not open browser: {err}"));
            }
        });
    });
    btn
}

/// Compact horizontal Community & Protonfixes bar for the Option A single-column Advice header.
pub(super) fn build_compact_bar(
    controller: &Rc<OnlineController>,
    game_key: &str,
    app_id: Option<u32>,
    links: &WorkspaceLinks,
    local_protonfixes: &[LocalProtonfix],
    is_live: bool,
) -> gtk::Box {
    let outer = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    outer.set_widget_name("gsa-community-panel");
    outer.set_valign(gtk::Align::Center);
    outer.add_css_class("gsa-compact-community-bar");

    let badge_slot = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    badge_slot.set_valign(gtk::Align::Center);
    badge_slot.set_visible(false);
    outer.append(&badge_slot);

    let links_row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    links_row.set_widget_name("gsa-workspace-links-row");
    links_row.set_valign(gtk::Align::Center);
    links_row.append(&compact_link_button(
        "ProtonDB",
        &links.protondb_url,
        "gsa-link-protondb",
    ));
    links_row.append(&compact_link_button(
        "PCGW",
        &links.pcgamingwiki_url,
        "gsa-link-pcgamingwiki",
    ));
    if let Some(url) = &links.upstream_protonfixes_url {
        links_row.append(&compact_link_button(
            "Protonfixes",
            url,
            "gsa-link-protonfixes",
        ));
    }
    outer.append(&links_row);

    if is_live {
        let pop_body = gtk::Box::new(gtk::Orientation::Vertical, 8);
        pop_body.set_margin_top(10);
        pop_body.set_margin_bottom(10);
        pop_body.set_margin_start(12);
        pop_body.set_margin_end(12);
        pop_body.set_width_request(320);

        let pop_head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let title = label("Community & Protonfixes", "heading");
        title.set_hexpand(true);
        pop_head.append(&title);
        if let Some(id) = app_id.filter(|&v| v > 0) {
            let pill = label(&format!("AppID {id}"), "gsa-scope-pill");
            pill.set_valign(gtk::Align::Center);
            pop_head.append(&pill);
        }
        pop_body.append(&pop_head);

        if !local_protonfixes.is_empty() {
            let local_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            local_box.set_widget_name("gsa-local-protonfixes-box");
            local_box.append(&label("Local umu-protonfixes workarounds", "metadata"));
            for fix in local_protonfixes {
                let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
                row.add_css_class("gsa-kv-row");
                row.append(&label(&fix.source_kind, "gsa-setting-title"));
                row.append(&label(
                    &format_protonfix_summary(&fix.workarounds),
                    "metadata",
                ));
                local_box.append(&row);
            }
            pop_body.append(&local_box);
        }

        let toggle_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let switch_lbl = label("Online ProtonDB & protonfixes lookups", "body");
        switch_lbl.set_hexpand(true);
        switch_lbl.set_valign(gtk::Align::Center);

        let opt_switch = gtk::Switch::new();
        opt_switch.set_widget_name("gsa-online-opt-in-switch");
        opt_switch.set_valign(gtk::Align::Center);
        opt_switch.set_active(controller.opted_in.get());
        opt_switch.update_property(&[Property::Label(
            "Enable online ProtonDB and umu-protonfixes lookups",
        )]);
        toggle_row.append(&switch_lbl);
        toggle_row.append(&opt_switch);
        pop_body.append(&toggle_row);

        let check_btn = gtk::Button::with_label("Check Online Sources");
        check_btn.set_widget_name("gsa-check-online-btn");
        check_btn.add_css_class("suggested-action");
        check_btn.set_halign(gtk::Align::Start);
        check_btn.set_sensitive(controller.opted_in.get());
        check_btn.update_property(&[Property::Label("Check Online Sources")]);
        pop_body.append(&check_btn);

        let results_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        results_box.set_widget_name("gsa-online-results");
        pop_body.append(&results_box);

        let popover = gtk::Popover::builder().child(&pop_body).build();
        let online_menu = gtk::MenuButton::builder()
            .icon_name("globe-symbolic")
            .tooltip_text("Check ProtonDB ratings & umu-protonfixes")
            .popover(&popover)
            .build();
        online_menu.add_css_class("flat");
        online_menu.set_valign(gtk::Align::Center);
        online_menu.set_widget_name("gsa-online-popover-btn");
        online_menu.update_property(&[Property::Label("Online ProtonDB and Protonfixes")]);
        outer.append(&online_menu);

        controller.set_active_game(Some(game_key));
        *controller.active_widgets.borrow_mut() = Some(ActiveWidgets {
            game_key: game_key.to_owned(),
            app_id,
            opt_switch: opt_switch.downgrade(),
            check_btn: check_btn.downgrade(),
            results_box: results_box.downgrade(),
            compact_badge: Some(badge_slot.downgrade()),
        });
        controller.refresh_active_widgets();

        let ctrl_sw = Rc::downgrade(controller);
        opt_switch.connect_state_set(move |sw, state| {
            if let Some(ctrl) = ctrl_sw.upgrade() {
                if ctrl.suppress_switch.get() {
                    return glib::Propagation::Proceed;
                }
                ctrl.set_opted_in(state, Some(sw.upcast_ref()));
            }
            glib::Propagation::Proceed
        });

        let ctrl_btn = Rc::downgrade(controller);
        let req_key = game_key.to_owned();
        check_btn.connect_clicked(move |_| {
            if let Some(ctrl) = ctrl_btn.upgrade() {
                ctrl.start_lookup(req_key.clone(), app_id);
            }
        });
    }

    outer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        network::{OnlineLookupResult, ProtonDbResult, ProtonDbSummary, UpstreamProtonfixResult},
        workspace::links::build_links,
    };

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn stale_game_key_result_caches_but_does_not_mutate_wrong_active_widgets() {
        crate::desktop::tests::on_gtk_thread(|| {
            let ctrl = OnlineController::with_opted_in(true);
            let links_a = build_links(Some(1091500), "Game A");
            let links_b = build_links(Some(2183900), "Game B");

            let _card_a = build_panel(
                &ctrl,
                "steam-native-1091500-000000000001",
                Some(1091500),
                &links_a,
                &[],
                true,
            );
            // Switch active game to Game B before Game A's response arrives.
            let card_b = build_panel(
                &ctrl,
                "steam-native-2183900-000000000002",
                Some(2183900),
                &links_b,
                &[],
                true,
            );
            assert_eq!(
                ctrl.active_game().as_deref(),
                Some("steam-native-2183900-000000000002")
            );

            ctrl.deliver_test_message(
                "steam-native-1091500-000000000001",
                Some(1091500),
                Ok(OnlineLookupResult {
                    app_id: Some(1091500),
                    note: None,
                    protondb: Some(ProtonDbResult::Found(ProtonDbSummary {
                        tier: "gold".into(),
                        score: Some(0.8),
                        confidence: Some("good".into()),
                        trending_tier: None,
                        best_reported_tier: None,
                        total: Some(10),
                    })),
                    upstream_protonfix: Some(UpstreamProtonfixResult::NotFound),
                }),
            );

            // Cached under Game A, while Game B's widget still shows the prompt (not Game A's Gold rating).
            assert!(
                ctrl.cache_entry("steam-native-1091500-000000000001", Some(1091500))
                    .is_some()
            );
            fn collect_text(w: &gtk::Widget, out: &mut Vec<String>) {
                if let Ok(lbl) = w.clone().downcast::<gtk::Label>() {
                    out.push(lbl.text().into());
                }
                let mut c = w.first_child();
                while let Some(child) = c {
                    collect_text(&child, out);
                    c = child.next_sibling();
                }
            }
            let mut texts = Vec::new();
            collect_text(card_b.upcast_ref(), &mut texts);
            assert!(!texts.iter().any(|t| t.contains("GOLD")));
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn failed_lookup_is_never_cached_and_renders_retry_button() {
        crate::desktop::tests::on_gtk_thread(|| {
            let ctrl = OnlineController::with_opted_in(true);
            let key = "steam-native-2183900-0123456789ab";
            let links = build_links(Some(2183900), "Space Marine 2");
            let card = build_panel(&ctrl, key, Some(2183900), &links, &[], true);

            fn find_retry_btn(w: &gtk::Widget) -> Option<gtk::Button> {
                if let Ok(btn) = w.clone().downcast::<gtk::Button>()
                    && btn.widget_name() == "gsa-online-retry-btn"
                {
                    return Some(btn);
                }
                let mut c = w.first_child();
                while let Some(child) = c {
                    if let Some(found) = find_retry_btn(&child) {
                        return Some(found);
                    }
                    c = child.next_sibling();
                }
                None
            }

            // 1. Top-level Err must NOT be inserted into self.cache and must display Retry.
            ctrl.deliver_test_message(key, Some(2183900), Err("Network request timed out".into()));
            assert!(ctrl.cache_entry(key, Some(2183900)).is_none());
            assert!(find_retry_btn(card.upcast_ref()).is_some());

            // 2. Partial/transient Error inside OnlineLookupResult must NOT be cached either.
            ctrl.deliver_test_message(
                key,
                Some(2183900),
                Ok(OnlineLookupResult {
                    app_id: Some(2183900),
                    note: None,
                    protondb: Some(ProtonDbResult::Error("Transport error: offline".into())),
                    upstream_protonfix: Some(UpstreamProtonfixResult::NotFound),
                }),
            );
            assert!(ctrl.cache_entry(key, Some(2183900)).is_none());
            assert!(find_retry_btn(card.upcast_ref()).is_some());

            // 3. Subsequent successful retry caches cleanly and clears Retry button.
            ctrl.deliver_test_message(
                key,
                Some(2183900),
                Ok(OnlineLookupResult {
                    app_id: Some(2183900),
                    note: None,
                    protondb: Some(ProtonDbResult::Found(ProtonDbSummary {
                        tier: "gold".into(),
                        score: Some(0.85),
                        confidence: Some("strong".into()),
                        trending_tier: None,
                        best_reported_tier: None,
                        total: Some(25),
                    })),
                    upstream_protonfix: Some(UpstreamProtonfixResult::NotFound),
                }),
            );
            assert!(ctrl.cache_entry(key, Some(2183900)).is_some());
            assert!(find_retry_btn(card.upcast_ref()).is_none());
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn concurrent_in_flight_lookups_preserve_loading_state_across_game_switches() {
        crate::desktop::tests::on_gtk_thread(|| {
            let ctrl = OnlineController::with_opted_in(true);
            let key_a = "steam-native-111-aaaaaaaaaaaa";
            let key_b = "steam-native-222-bbbbbbbbbbbb";
            let links_a = build_links(Some(111), "Game A");
            let links_b = build_links(Some(222), "Game B");

            fn find_check_btn(w: &gtk::Widget) -> gtk::Button {
                find_check_btn_opt(w).expect("gsa-check-online-btn not found")
            }
            fn find_check_btn_opt(w: &gtk::Widget) -> Option<gtk::Button> {
                if let Ok(btn) = w.clone().downcast::<gtk::Button>()
                    && btn.widget_name() == "gsa-check-online-btn"
                {
                    return Some(btn);
                }
                let mut c = w.first_child();
                while let Some(child) = c {
                    if let Some(found) = find_check_btn_opt(&child) {
                        return Some(found);
                    }
                    c = child.next_sibling();
                }
                None
            }

            // Render Game A and simulate an active in-flight lookup for Game A.
            let card_a = build_panel(&ctrl, key_a, Some(111), &links_a, &[], true);
            ctrl.in_flight
                .borrow_mut()
                .insert((key_a.to_owned(), Some(111)));
            ctrl.refresh_active_widgets();
            assert!(!find_check_btn(card_a.upcast_ref()).is_sensitive());

            // Switch to Game B and start an in-flight lookup for Game B too.
            let card_b = build_panel(&ctrl, key_b, Some(222), &links_b, &[], true);
            ctrl.in_flight
                .borrow_mut()
                .insert((key_b.to_owned(), Some(222)));
            ctrl.refresh_active_widgets();
            assert!(!find_check_btn(card_b.upcast_ref()).is_sensitive());

            // Switching back to Game A must still show loading state while A is in flight,
            // and start_lookup for A must deduplicate without re-triggering.
            let card_a2 = build_panel(&ctrl, key_a, Some(111), &links_a, &[], true);
            assert!(
                ctrl.in_flight
                    .borrow()
                    .contains(&(key_a.to_owned(), Some(111)))
            );
            assert!(
                ctrl.in_flight
                    .borrow()
                    .contains(&(key_b.to_owned(), Some(222)))
            );
            assert!(!find_check_btn(card_a2.upcast_ref()).is_sensitive());
            ctrl.start_lookup(key_a.to_owned(), Some(111));
            assert_eq!(ctrl.in_flight.borrow().len(), 2);

            // Completing Game B leaves Game A still in flight and keeps Game A loading.
            ctrl.deliver_test_message(
                key_b,
                Some(222),
                Ok(OnlineLookupResult {
                    app_id: Some(222),
                    note: None,
                    protondb: Some(ProtonDbResult::NotFound),
                    upstream_protonfix: Some(UpstreamProtonfixResult::NotFound),
                }),
            );
            assert!(
                ctrl.in_flight
                    .borrow()
                    .contains(&(key_a.to_owned(), Some(111)))
            );
            assert!(
                !ctrl
                    .in_flight
                    .borrow()
                    .contains(&(key_b.to_owned(), Some(222)))
            );
            assert!(!find_check_btn(card_a2.upcast_ref()).is_sensitive());

            // Completing Game A clears A's loading state and re-enables the button.
            ctrl.deliver_test_message(
                key_a,
                Some(111),
                Ok(OnlineLookupResult {
                    app_id: Some(111),
                    note: None,
                    protondb: Some(ProtonDbResult::NotFound),
                    upstream_protonfix: Some(UpstreamProtonfixResult::NotFound),
                }),
            );
            assert!(ctrl.in_flight.borrow().is_empty());
            assert!(find_check_btn(card_a2.upcast_ref()).is_sensitive());
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn rapid_set_opted_in_flips_serialize_and_coalesce_to_latest_value() {
        use std::sync::{Arc, Mutex, mpsc};

        use crate::desktop::tests::{on_gtk_thread, until};

        on_gtk_thread(|| {
            let ctrl = OnlineController::with_opted_in(false);
            let persisted = Arc::new(Mutex::new(Vec::<bool>::new()));
            let (first_started_tx, first_started_rx) = mpsc::channel::<()>();
            let (release_first_tx, release_first_rx) = mpsc::channel::<()>();
            let release_first_rx = Arc::new(Mutex::new(release_first_rx));
            let first_started_tx = Arc::new(Mutex::new(Some(first_started_tx)));

            let persisted_bg = persisted.clone();
            *ctrl.save_hook.borrow_mut() = Some(Arc::new(move |prefs| {
                if let Some(tx) = first_started_tx.lock().unwrap().take() {
                    let _ = tx.send(());
                    let _ = release_first_rx.lock().unwrap().recv();
                }
                persisted_bg.lock().unwrap().push(prefs.enabled);
                Ok(())
            }));

            // First toggle (ON) starts immediately and blocks inside the first save.
            ctrl.set_opted_in(true, None);
            until(|| first_started_rx.try_recv().is_ok());
            assert!(ctrl.save_coord.is_in_flight());

            // Rapidly flip OFF -> ON -> OFF while the first save is still in flight.
            // Intermediate flips coalesce cleanly so the final write is guaranteed to be OFF.
            ctrl.set_opted_in(false, None);
            ctrl.set_opted_in(true, None);
            ctrl.set_opted_in(false, None);
            assert!(ctrl.save_coord.is_in_flight());
            assert!(!ctrl.is_opted_in());

            // Allow the first save to finish; the coalesced write runs serially afterward.
            release_first_tx.send(()).unwrap();
            until(|| !ctrl.save_coord.is_in_flight());

            assert_eq!(*persisted.lock().unwrap(), vec![true, false]);
            assert!(!ctrl.is_opted_in());
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn flush_pending_save_supersedes_inflight_write_and_ignores_stale_completion() {
        use std::sync::{Arc, Mutex, mpsc};
        use std::time::Duration;

        use crate::desktop::tests::{on_gtk_thread, settle, until};

        on_gtk_thread(|| {
            let ctrl = OnlineController::with_opted_in(false);
            let persisted = Arc::new(Mutex::new(Vec::<bool>::new()));
            let (first_started_tx, first_started_rx) = mpsc::channel::<()>();
            let (release_first_tx, release_first_rx) = mpsc::channel::<()>();
            let release_first_rx = Arc::new(Mutex::new(release_first_rx));
            let first_started_tx = Arc::new(Mutex::new(Some(first_started_tx)));

            let persisted_bg = persisted.clone();
            *ctrl.save_hook.borrow_mut() = Some(Arc::new(move |prefs| {
                if let Some(tx) = first_started_tx.lock().unwrap().take() {
                    let _ = tx.send(());
                    let _ = release_first_rx.lock().unwrap().recv();
                }
                persisted_bg.lock().unwrap().push(prefs.enabled);
                Ok(())
            }));

            // 1. Start first save (ON -> seq=1) and block inside save_hook.
            ctrl.set_opted_in(true, None);
            until(|| first_started_rx.try_recv().is_ok());
            assert!(ctrl.save_coord.is_in_flight());

            // 2. Queue OFF while seq=1 is in flight, then flush synchronously.
            //    Unblock seq=1 from a worker thread so write_lock hands off cleanly
            //    to flush_pending_save(seq=2) without deadlocking the main thread.
            ctrl.set_opted_in(false, None);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(25));
                let _ = release_first_tx.send(());
            });
            ctrl.flush_pending_save();

            // 3. Pump main loop: seq=1's completion sees StaleIgnored and never retriggers.
            settle();
            assert!(!ctrl.save_coord.is_in_flight());
            assert!(!ctrl.is_opted_in());
            assert_eq!(*persisted.lock().unwrap(), vec![true, false]);

            // 4. Any late pre-flush sequenced write (seq=1 <= *last=2) is skipped cleanly.
            let mut late_ran = false;
            SaveCoordinator::try_write_sequenced(ctrl.save_coord.write_lock(), 1, || {
                late_ran = true;
                Ok(())
            })
            .unwrap();
            assert!(!late_ran);
        });
    }
}
