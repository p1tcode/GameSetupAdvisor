//! Explicit user-confirmed Import to GOverlay dialog with installation auto-detection,
//! custom folder selection, individual setting toggles, Global vs Per-Game scope controls,
//! and live change preview.
use super::label;
use crate::{
    collection::environment::GoverlayScope,
    workspace::{
        GoverlayAction, GoverlayItem, GoverlayScopeAdvice,
        goverlay_export::{
            GoverlayImportOutcome, GoverlayImportPlan, GoverlayInstall, apply_import_plan,
            build_import_plan, discover_goverlay_installs, inspect_custom_folder,
            match_existing_profile, preview_plan, sanitize_profile_name,
        },
    },
};
use adw::prelude::*;
use gtk::accessible::Property;
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum BannerAction {
    SwitchToPerGame,
    UseGlobalInstead,
    UseOneProfile,
    AlsoUpdatePerGame(String),
    CopyBgmodPath(String),
}

#[derive(Clone)]
struct NoticeBanner {
    revealer: gtk::Revealer,
    row: gtk::Box,
    icon: gtk::Image,
    text: gtk::Label,
    button: gtk::Button,
}

#[derive(Clone)]
struct WeakNoticeBanner {
    revealer: gtk::glib::WeakRef<gtk::Revealer>,
    row: gtk::glib::WeakRef<gtk::Box>,
    icon: gtk::glib::WeakRef<gtk::Image>,
    text: gtk::glib::WeakRef<gtk::Label>,
    button: gtk::glib::WeakRef<gtk::Button>,
}

impl NoticeBanner {
    fn new() -> Self {
        let icon = gtk::Image::from_icon_name("dialog-warning-symbolic");
        icon.set_valign(gtk::Align::Start);
        icon.set_margin_top(2);

        let text = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .hexpand(true)
            .build();
        text.add_css_class("gsa-goverlay-notice-text");

        let button = gtk::Button::new();
        button.set_widget_name("goverlay-banner-action");
        button.add_css_class("gsa-goverlay-notice-btn");
        button.set_valign(gtk::Align::Center);
        button.set_visible(false);

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.set_widget_name("goverlay-import-banner");
        row.add_css_class("gsa-goverlay-notice");
        row.append(&icon);
        row.append(&text);
        row.append(&button);

        let revealer = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideDown)
            .reveal_child(false)
            .child(&row)
            .build();

        Self {
            revealer,
            row,
            icon,
            text,
            button,
        }
    }

    fn downgrade(&self) -> WeakNoticeBanner {
        WeakNoticeBanner {
            revealer: self.revealer.downgrade(),
            row: self.row.downgrade(),
            icon: self.icon.downgrade(),
            text: self.text.downgrade(),
            button: self.button.downgrade(),
        }
    }

    fn show_warning(&self, message: &str, button_label: Option<&str>) {
        self.row.remove_css_class("gsa-error");
        self.icon.set_icon_name(Some("dialog-warning-symbolic"));
        self.text.set_label(message);
        if let Some(label) = button_label {
            self.button.set_label(label);
            self.button.set_visible(true);
        } else {
            self.button.set_visible(false);
        }
        self.revealer.set_reveal_child(true);
    }

    fn show_error(&self, message: &str) {
        self.row.add_css_class("gsa-error");
        self.icon.set_icon_name(Some("dialog-error-symbolic"));
        self.text.set_label(message);
        self.button.set_visible(false);
        self.revealer.set_reveal_child(true);
    }

    fn hide(&self) {
        self.button.set_visible(false);
        self.revealer.set_reveal_child(false);
    }
}

impl WeakNoticeBanner {
    fn upgrade(&self) -> Option<NoticeBanner> {
        Some(NoticeBanner {
            revealer: self.revealer.upgrade()?,
            row: self.row.upgrade()?,
            icon: self.icon.upgrade()?,
            text: self.text.upgrade()?,
            button: self.button.upgrade()?,
        })
    }
}

fn format_item_title(item: &GoverlayItem) -> String {
    match item.action {
        GoverlayAction::Disable => {
            if item.control.is_premade()
                && (matches!(item.name.as_str(), "gamemoderun" | "mangohud")
                    || item.value.as_deref() == Some("0"))
            {
                format!("Turn off {}", item.name)
            } else {
                format!("Remove {}", item.name)
            }
        }
        GoverlayAction::Enable | GoverlayAction::Keep => match &item.value {
            Some(val) => format!("{}={val}", item.name),
            None => item.name.clone(),
        },
    }
}

fn format_item_subtitle(item: &GoverlayItem) -> String {
    format!("{} · {}", item.scope.label(), item.scope_reason)
}

pub(super) fn present(
    parent: &impl IsA<gtk::Widget>,
    launcher: &str,
    game_title: &str,
    game_key: &str,
    active_scope: Option<GoverlayScope>,
    items: Vec<GoverlayItem>,
    on_imported: impl Fn(GoverlayImportOutcome) + 'static,
) -> adw::Dialog {
    let installs = discover_goverlay_installs();
    open_with_installs_and_scope(
        parent,
        launcher,
        game_title,
        game_key,
        active_scope,
        items,
        installs,
        on_imported,
    )
}

#[cfg(test)]
pub(super) fn open_with_installs(
    parent: &impl IsA<gtk::Widget>,
    game_title: &str,
    game_key: &str,
    items: Vec<GoverlayItem>,
    initial_installs: Vec<GoverlayInstall>,
    on_imported: impl Fn(GoverlayImportOutcome) + 'static,
) -> adw::Dialog {
    open_with_installs_and_scope(
        parent,
        "Steam",
        game_title,
        game_key,
        None,
        items,
        initial_installs,
        on_imported,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn open_with_installs_and_scope(
    parent: &impl IsA<gtk::Widget>,
    launcher: &str,
    game_title: &str,
    game_key: &str,
    active_scope: Option<GoverlayScope>,
    items: Vec<GoverlayItem>,
    initial_installs: Vec<GoverlayInstall>,
    on_imported: impl Fn(GoverlayImportOutcome) + 'static,
) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title("Import to GOverlay")
        .content_width(600)
        .content_height(700)
        .build();
    dialog.set_widget_name("goverlay-import-dialog");

    let cancel = gtk::Button::with_label("Cancel");
    let confirm = gtk::Button::with_label("Import");
    confirm.set_widget_name("confirm-goverlay-import");
    confirm.add_css_class("suggested-action");
    confirm.set_sensitive(false);

    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(false);
    header.set_show_start_title_buttons(false);
    header.pack_start(&cancel);
    header.pack_end(&confirm);

    let banner = NoticeBanner::new();

    let body = super::column();
    body.set_spacing(16);

    // 1. GOverlay installation selector + custom folder picker
    let location_group = super::preferences_group(
        "GOverlay location",
        Some(
            "Auto-detected Native and Flatpak GOverlay folders, or choose a custom install folder.",
        ),
    );
    let installs_state = Rc::new(RefCell::new(initial_installs));
    let install_model = gtk::StringList::new(&[]);
    let install_row = adw::ComboRow::builder()
        .title("GOverlay installation")
        .use_markup(false)
        .model(&install_model)
        .build();
    install_row.set_widget_name("goverlay-install-combo");
    location_group.add(&install_row);

    let choose_btn = gtk::Button::with_label("Choose folder…");
    choose_btn.set_widget_name("goverlay-choose-folder");
    choose_btn.set_valign(gtk::Align::Center);
    let choose_row = super::action_row(
        "Custom folder",
        Some("Select your GOverlay or gameconfig directory if installed elsewhere"),
    );
    choose_row.add_suffix(&choose_btn);
    choose_row.set_activatable_widget(Some(&choose_btn));
    location_group.add(&choose_row);
    body.append(&location_group);

    // 2. Individual setting toggles (Global defaults first, then game-specific items)
    let mut ordered_items = items;
    ordered_items.sort_by_key(|it| it.scope);
    let total_count = ordered_items.len();

    let items_group = super::preferences_group(
        "Settings to import",
        Some(&format!(
            "{total_count} of {total_count} selected — toggle off anything you prefer to skip."
        )),
    );
    let select_all = gtk::Button::with_label("All");
    select_all.add_css_class("flat");
    select_all.set_widget_name("goverlay-select-all");
    select_all.update_property(&[Property::Label("Select all settings to import")]);
    select_all.set_sensitive(false);

    let select_none = gtk::Button::with_label("None");
    select_none.add_css_class("flat");
    select_none.set_widget_name("goverlay-select-none");
    select_none.update_property(&[Property::Label("Deselect all settings to import")]);
    select_none.set_sensitive(total_count > 0);

    if total_count >= 2 {
        let bulk_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        bulk_box.set_valign(gtk::Align::Center);
        bulk_box.append(&select_all);
        bulk_box.append(&select_none);
        items_group.set_header_suffix(Some(&bulk_box));
    }

    let mut item_toggles: Vec<(GoverlayItem, adw::SwitchRow)> = Vec::with_capacity(total_count);
    for (idx, item) in ordered_items.iter().enumerate() {
        let row = adw::SwitchRow::builder()
            .title(format_item_title(item))
            .subtitle(format_item_subtitle(item))
            .use_markup(false)
            .active(true)
            .build();
        row.set_widget_name(&format!("goverlay-item-toggle-{idx}"));
        items_group.add(&row);
        item_toggles.push((item.clone(), row));
    }
    body.append(&items_group);

    // 3. Scope & profile options
    let global_count = ordered_items
        .iter()
        .filter(|it| it.scope == GoverlayScopeAdvice::GlobalDefault)
        .count();
    let per_game_count = ordered_items
        .iter()
        .filter(|it| it.scope == GoverlayScopeAdvice::PerGameOnly)
        .count();
    let default_profile_targets = move |g_count: usize, p_count: usize| -> (bool, bool) {
        let needs_per_game = active_scope == Some(GoverlayScope::PerGame) || p_count > 0;
        if needs_per_game {
            (false, g_count + p_count > 0)
        } else {
            (g_count > 0, false)
        }
    };
    let (init_global, init_per_game) = default_profile_targets(global_count, per_game_count);

    let scope_group = super::preferences_group(
        "Profiles to update",
        Some(
            "GOverlay profiles are standalone (per-game profiles do not inherit Global). You only need one profile per game: Global is enough when all selected settings are global; a per-game profile is only needed for game-specific settings. Existing unrelated settings are preserved with a .bak backup.",
        ),
    );

    let apply_global = adw::SwitchRow::builder()
        .title("Global profile (most games)")
        .subtitle(format!(
            "Update gameconfig/global/bgmod.conf ({global_count} global item{})",
            if global_count == 1 { "" } else { "s" }
        ))
        .use_markup(false)
        .active(init_global)
        .sensitive(global_count > 0)
        .build();
    apply_global.set_widget_name("goverlay-apply-global");
    scope_group.add(&apply_global);

    let apply_per_game = adw::SwitchRow::builder()
        .title("Per-game profile")
        .subtitle(format!(
            "Update a game-specific profile for {game_title} ({per_game_count} game-specific item{})",
            if per_game_count == 1 { "" } else { "s" }
        ))
        .use_markup(false)
        .active(init_per_game)
        .build();
    apply_per_game.set_widget_name("goverlay-apply-per-game");
    scope_group.add(&apply_per_game);

    let profile_model = gtk::StringList::new(&["Create new profile"]);
    let profile_combo = adw::ComboRow::builder()
        .title("Per-game profile folder")
        .use_markup(false)
        .model(&profile_model)
        .build();
    profile_combo.set_widget_name("goverlay-profile-combo");
    scope_group.add(&profile_combo);

    let profile_entry = super::entry_row("New profile folder name");
    profile_entry.set_widget_name("goverlay-profile-entry");
    profile_entry.set_text(&sanitize_profile_name(game_title));
    scope_group.add(&profile_entry);

    let include_global_in_per_game = adw::SwitchRow::builder()
        .title("Copy Global items into per-game profile")
        .subtitle("Recommended: GOverlay per-game profiles do not inherit Global [Env] entries")
        .use_markup(false)
        .active(global_count > 0)
        .build();
    include_global_in_per_game.set_widget_name("goverlay-include-global");
    scope_group.add(&include_global_in_per_game);

    let enable_tweaks = adw::SwitchRow::builder()
        .title("Enable Tweaks gate (GOVERLAY_TWEAKS=1)")
        .subtitle("Ensures GOverlay applies the [Env] section when launching via bgmod")
        .use_markup(false)
        .active(true)
        .build();
    enable_tweaks.set_widget_name("goverlay-enable-tweaks");
    scope_group.add(&enable_tweaks);
    body.append(&scope_group);

    // 3. Live preview
    let preview_group = gtk::Box::new(gtk::Orientation::Vertical, 6);
    preview_group.append(&label("Changes preview", "gsa-value-caption"));
    let preview_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    preview_box.add_css_class("gsa-code-block");
    let preview_label = label("", "gsa-value");
    preview_label.set_selectable(true);
    preview_label.set_widget_name("goverlay-import-preview");
    preview_box.append(&preview_label);
    preview_group.append(&preview_box);
    body.append(&preview_group);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&banner.revealer);
    content.append(&super::scroll(&body));

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&content));
    dialog.set_child(Some(&toolbar));

    let current_plan: Rc<RefCell<Option<GoverlayImportPlan>>> = Rc::new(RefCell::new(None));
    let banner_action: Rc<RefCell<Option<BannerAction>>> = Rc::new(RefCell::new(None));
    let item_toggles_weak: Rc<Vec<(GoverlayItem, gtk::glib::WeakRef<adw::SwitchRow>)>> = Rc::new(
        item_toggles
            .iter()
            .map(|(item, row)| (item.clone(), row.downgrade()))
            .collect(),
    );
    let suppress_refresh = Rc::new(Cell::new(false));
    let user_overrode_profiles = Rc::new(Cell::new(false));
    let closed_state = Rc::new(Cell::new(false));
    let submitted = Rc::new(Cell::new(false));
    let cancellable = gtk::gio::Cancellable::new();
    {
        let closed_on_close = closed_state.clone();
        let cancellable_on_close = cancellable.clone();
        dialog.connect_closed(move |_| {
            closed_on_close.set(true);
            cancellable_on_close.cancel();
        });
    }
    let launcher_rc = Rc::new(launcher.to_owned());
    let game_title_rc = Rc::new(game_title.to_owned());
    let game_key_rc = Rc::new(game_key.to_owned());

    let refresh_profiles = {
        let installs_state = installs_state.clone();
        let weak_install_row = install_row.downgrade();
        let weak_profile_model = profile_model.downgrade();
        let weak_profile_combo = profile_combo.downgrade();
        let game_title_rc = game_title_rc.clone();
        let game_key_rc = game_key_rc.clone();
        Rc::new(move || {
            let (Some(install_row), Some(profile_model), Some(profile_combo)) = (
                weak_install_row.upgrade(),
                weak_profile_model.upgrade(),
                weak_profile_combo.upgrade(),
            ) else {
                return;
            };
            let installs = installs_state.borrow();
            let selected_idx = install_row.selected() as usize;
            let profiles: Vec<String> = installs
                .get(selected_idx)
                .map(|i| i.profiles.clone())
                .unwrap_or_default();
            let mut entries = vec!["Create new profile".to_owned()];
            entries.extend(profiles.iter().cloned());
            let refs: Vec<&str> = entries.iter().map(String::as_str).collect();
            profile_model.splice(0, profile_model.n_items(), &refs);
            let matched = match_existing_profile(&profiles, &game_title_rc, &game_key_rc)
                .and_then(|name| profiles.iter().position(|p| p == name))
                .map_or(0u32, |idx| (idx + 1) as u32);
            profile_combo.set_selected(matched);
        })
    };

    let refresh_preview = {
        let installs_state = installs_state.clone();
        let weak_install_row = install_row.downgrade();
        let weak_items_group = items_group.downgrade();
        let weak_select_all = select_all.downgrade();
        let weak_select_none = select_none.downgrade();
        let weak_apply_global = apply_global.downgrade();
        let weak_apply_per_game = apply_per_game.downgrade();
        let weak_profile_combo = profile_combo.downgrade();
        let weak_profile_model = profile_model.downgrade();
        let weak_profile_entry = profile_entry.downgrade();
        let weak_include_global = include_global_in_per_game.downgrade();
        let weak_enable_tweaks = enable_tweaks.downgrade();
        let weak_preview_label = preview_label.downgrade();
        let weak_confirm = confirm.downgrade();
        let weak_banner = banner.downgrade();
        let current_plan = current_plan.clone();
        let banner_action = banner_action.clone();
        let item_toggles_weak = item_toggles_weak.clone();
        let launcher_rc = launcher_rc.clone();
        let game_title_rc = game_title_rc.clone();
        let game_key_for_preview = game_key_rc.clone();
        let submitted_check = submitted.clone();
        let suppress_in_refresh = suppress_refresh.clone();
        let user_overrode_in_refresh = user_overrode_profiles.clone();
        Rc::new(move || {
            let (
                Some(install_row),
                Some(items_group),
                Some(select_all),
                Some(select_none),
                Some(apply_global),
                Some(apply_per_game),
                Some(profile_combo),
                Some(profile_model),
                Some(profile_entry),
                Some(include_global),
                Some(enable_tweaks),
                Some(preview_label),
                Some(confirm),
                Some(banner),
            ) = (
                weak_install_row.upgrade(),
                weak_items_group.upgrade(),
                weak_select_all.upgrade(),
                weak_select_none.upgrade(),
                weak_apply_global.upgrade(),
                weak_apply_per_game.upgrade(),
                weak_profile_combo.upgrade(),
                weak_profile_model.upgrade(),
                weak_profile_entry.upgrade(),
                weak_include_global.upgrade(),
                weak_enable_tweaks.upgrade(),
                weak_preview_label.upgrade(),
                weak_confirm.upgrade(),
                weak_banner.upgrade(),
            )
            else {
                return;
            };
            let selected_items: Vec<GoverlayItem> = item_toggles_weak
                .iter()
                .filter(|(_, weak_toggle)| weak_toggle.upgrade().is_some_and(|t| t.is_active()))
                .map(|(item, _)| item.clone())
                .collect();
            let selected_total = selected_items.len();
            let selected_global_count = selected_items
                .iter()
                .filter(|it| it.scope == GoverlayScopeAdvice::GlobalDefault)
                .count();
            let selected_per_game_count = selected_items
                .iter()
                .filter(|it| it.scope == GoverlayScopeAdvice::PerGameOnly)
                .count();

            items_group.set_description(Some(&format!(
                "{selected_total} of {total_count} selected — toggle off anything you prefer to skip."
            )));
            select_all.set_sensitive(selected_total < total_count);
            select_none.set_sensitive(selected_total > 0);

            if !user_overrode_in_refresh.get() {
                let (want_global, want_per_game) =
                    default_profile_targets(selected_global_count, selected_per_game_count);
                suppress_in_refresh.set(true);
                if apply_global.is_active() != want_global {
                    apply_global.set_active(want_global);
                }
                if apply_per_game.is_active() != want_per_game {
                    apply_per_game.set_active(want_per_game);
                }
                suppress_in_refresh.set(false);
            }

            apply_global.set_subtitle(&format!(
                "Update gameconfig/global/bgmod.conf ({selected_global_count} global item{})",
                if selected_global_count == 1 { "" } else { "s" }
            ));
            apply_global.set_sensitive(selected_global_count > 0);

            apply_per_game.set_subtitle(&format!(
                "Update a game-specific profile for {} ({selected_per_game_count} game-specific item{})",
                game_title_rc,
                if selected_per_game_count == 1 { "" } else { "s" }
            ));
            apply_per_game.set_sensitive(selected_total > 0);

            let per_game_on = apply_per_game.is_active() && selected_total > 0;
            let create_new = profile_combo.selected() == 0;
            profile_combo.set_visible(per_game_on);
            profile_entry.set_visible(per_game_on && create_new);
            include_global.set_visible(per_game_on && selected_global_count > 0);

            let installs = installs_state.borrow();
            let Some(install) = installs.get(install_row.selected() as usize) else {
                current_plan.replace(None);
                banner_action.replace(None);
                confirm.set_sensitive(false);
                preview_label.set_label(
                    "No GOverlay installation detected automatically. Use Choose folder… above to pick your GOverlay directory.",
                );
                banner.hide();
                return;
            };

            let profile_name = if per_game_on {
                if create_new {
                    Some(profile_entry.text().to_string())
                } else {
                    profile_model
                        .string(profile_combo.selected())
                        .map(|s| s.to_string())
                }
            } else {
                None
            };

            match build_import_plan(
                install,
                &selected_items,
                apply_global.is_active() && selected_global_count > 0,
                per_game_on,
                include_global.is_active() && selected_global_count > 0,
                profile_name.as_deref(),
                enable_tweaks.is_active(),
            ) {
                Ok(plan) => {
                    let matched_existing = match_existing_profile(
                        &install.profiles,
                        &game_title_rc,
                        &game_key_for_preview,
                    );
                    let notice_and_action: Option<(String, Option<(&'static str, BannerAction)>)> =
                        if plan.global_path.is_some() && plan.per_game_path.is_some() {
                            Some((
                                "Updating both Global and Per-game profiles: GOverlay per-game profiles do not inherit Global, so Global settings will be written to both files.".into(),
                                Some(("Use one profile", BannerAction::UseOneProfile)),
                            ))
                        } else if plan.per_game_path.is_some()
                            && active_scope != Some(GoverlayScope::PerGame)
                        {
                            if selected_per_game_count == 0 && selected_global_count > 0 {
                                Some((
                                    format!(
                                        "All selected settings are global — updating Global alone is enough for this {launcher_rc} entry."
                                    ),
                                    Some(("Use Global instead", BannerAction::UseGlobalInstead)),
                                ))
                            } else {
                                let existing_bgmod = plan
                                    .per_game_path
                                    .as_deref()
                                    .and_then(Path::parent)
                                    .map(|dir| dir.join("bgmod"))
                                    .filter(|p| p.is_file());
                                if let Some(bgmod_path) = existing_bgmod {
                                    Some((
                                        format!(
                                            "This {launcher_rc} entry does not use this per-game profile yet — replace only global/bgmod with this profile’s bgmod in {launcher_rc} to keep your other launch options."
                                        ),
                                        Some((
                                            "Copy bgmod path",
                                            BannerAction::CopyBgmodPath(
                                                bgmod_path.to_string_lossy().into_owned(),
                                            ),
                                        )),
                                    ))
                                } else {
                                    Some((
                                        match active_scope {
                                            Some(GoverlayScope::Global) => format!(
                                                "This {launcher_rc} entry currently uses GOverlay’s Global profile — switch it to this per-game profile in GOverlay after importing (other launchers using Global stay unaffected)."
                                            ),
                                            _ => format!(
                                                "GOverlay per-game profiles are standalone — select this profile for this {launcher_rc} entry in GOverlay so it launches its bgmod wrapper (other launchers using Global stay unaffected)."
                                            ),
                                        },
                                        None,
                                    ))
                                }
                            }
                        } else if plan.global_path.is_some()
                            && active_scope == Some(GoverlayScope::PerGame)
                        {
                            Some((
                                format!(
                                    "This {launcher_rc} entry uses a per-game GOverlay profile, which does not inherit Global — update its per-game profile instead to affect this launcher."
                                ),
                                Some(("Switch to per-game", BannerAction::SwitchToPerGame)),
                            ))
                        } else if plan.global_path.is_some()
                            && let Some(existing_profile) = matched_existing
                        {
                            Some((
                                format!(
                                    "A separate per-game GOverlay profile ({existing_profile}) also exists for this game. Any launcher pointing at that per-game profile will ignore Global changes."
                                ),
                                Some((
                                    "Update both",
                                    BannerAction::AlsoUpdatePerGame(existing_profile.to_owned()),
                                )),
                            ))
                        } else {
                            None
                        };
                    preview_label.set_label(&preview_plan(&plan));
                    current_plan.replace(Some(plan));
                    confirm.set_sensitive(!submitted_check.get());
                    if let Some((notice, action)) = notice_and_action {
                        if let Some((btn_label, act)) = action {
                            banner.show_warning(&notice, Some(btn_label));
                            banner_action.replace(Some(act));
                        } else {
                            banner.show_warning(&notice, None);
                            banner_action.replace(None);
                        }
                    } else {
                        banner_action.replace(None);
                        banner.hide();
                    }
                }
                Err(message) => {
                    current_plan.replace(None);
                    banner_action.replace(None);
                    confirm.set_sensitive(false);
                    preview_label.set_label(&message);
                    banner.hide();
                }
            }
        })
    };

    let populate_installs = {
        let installs_state = installs_state.clone();
        let weak_install_model = install_model.downgrade();
        let weak_install_row = install_row.downgrade();
        let refresh_profiles = refresh_profiles.clone();
        let refresh_preview = refresh_preview.clone();
        Rc::new(move |select_index: u32| {
            let (Some(install_model), Some(install_row)) =
                (weak_install_model.upgrade(), weak_install_row.upgrade())
            else {
                return;
            };
            let installs = installs_state.borrow();
            if installs.is_empty() {
                install_model.splice(0, install_model.n_items(), &["No GOverlay folder detected"]);
                install_row.set_sensitive(false);
                install_row.set_selected(0);
            } else {
                let labels: Vec<&str> = installs.iter().map(|i| i.label.as_str()).collect();
                install_model.splice(0, install_model.n_items(), &labels);
                install_row.set_sensitive(true);
                install_row.set_selected(select_index.min((installs.len() - 1) as u32));
            }
            drop(installs);
            refresh_profiles();
            refresh_preview();
        })
    };

    populate_installs(0);

    {
        let refresh_profiles = refresh_profiles.clone();
        let refresh_preview = refresh_preview.clone();
        install_row.connect_selected_notify(move |_| {
            refresh_profiles();
            refresh_preview();
        });
    }
    for (_, toggle) in &item_toggles {
        let refresh_preview = refresh_preview.clone();
        let suppress_refresh = suppress_refresh.clone();
        toggle.connect_active_notify(move |_| {
            if !suppress_refresh.get() {
                refresh_preview();
            }
        });
    }
    {
        let item_toggles_weak = item_toggles_weak.clone();
        let suppress_refresh = suppress_refresh.clone();
        let refresh_preview = refresh_preview.clone();
        select_all.connect_clicked(move |_| {
            suppress_refresh.set(true);
            for (_, weak_toggle) in item_toggles_weak.iter() {
                if let Some(toggle) = weak_toggle.upgrade() {
                    toggle.set_active(true);
                }
            }
            suppress_refresh.set(false);
            refresh_preview();
        });
    }
    {
        let item_toggles_weak = item_toggles_weak.clone();
        let suppress_refresh = suppress_refresh.clone();
        let refresh_preview = refresh_preview.clone();
        select_none.connect_clicked(move |_| {
            suppress_refresh.set(true);
            for (_, weak_toggle) in item_toggles_weak.iter() {
                if let Some(toggle) = weak_toggle.upgrade() {
                    toggle.set_active(false);
                }
            }
            suppress_refresh.set(false);
            refresh_preview();
        });
    }
    for toggle in [&apply_global, &apply_per_game] {
        let refresh_preview = refresh_preview.clone();
        let suppress_refresh = suppress_refresh.clone();
        let user_overrode_profiles = user_overrode_profiles.clone();
        toggle.connect_active_notify(move |_| {
            if !suppress_refresh.get() {
                user_overrode_profiles.set(true);
                refresh_preview();
            }
        });
    }
    for toggle in [&include_global_in_per_game, &enable_tweaks] {
        let refresh_preview = refresh_preview.clone();
        toggle.connect_active_notify(move |_| refresh_preview());
    }
    {
        let refresh_preview = refresh_preview.clone();
        profile_combo.connect_selected_notify(move |_| refresh_preview());
    }
    {
        let refresh_preview = refresh_preview.clone();
        profile_entry.connect_changed(move |_| refresh_preview());
    }
    {
        let banner_action = banner_action.clone();
        let weak_banner = banner.downgrade();
        let weak_apply_global = apply_global.downgrade();
        let weak_apply_per_game = apply_per_game.downgrade();
        let weak_include_global = include_global_in_per_game.downgrade();
        let weak_profile_combo = profile_combo.downgrade();
        let weak_profile_model = profile_model.downgrade();
        let suppress_refresh = suppress_refresh.clone();
        let user_overrode_profiles = user_overrode_profiles.clone();
        let refresh_preview = refresh_preview.clone();
        banner.button.connect_clicked(move |_| {
            let Some(action) = banner_action.borrow().clone() else {
                return;
            };
            let (
                Some(banner),
                Some(apply_global),
                Some(apply_per_game),
                Some(include_global),
                Some(profile_combo),
                Some(profile_model),
            ) = (
                weak_banner.upgrade(),
                weak_apply_global.upgrade(),
                weak_apply_per_game.upgrade(),
                weak_include_global.upgrade(),
                weak_profile_combo.upgrade(),
                weak_profile_model.upgrade(),
            )
            else {
                return;
            };
            let select_profile_by_name = |target: &str| {
                for idx in 1..profile_model.n_items() {
                    if profile_model
                        .string(idx)
                        .is_some_and(|s| s.as_str() == target)
                    {
                        profile_combo.set_selected(idx);
                        break;
                    }
                }
            };
            match action {
                BannerAction::SwitchToPerGame => {
                    suppress_refresh.set(true);
                    user_overrode_profiles.set(true);
                    apply_global.set_active(false);
                    apply_per_game.set_active(true);
                    include_global.set_active(true);
                    suppress_refresh.set(false);
                    refresh_preview();
                }
                BannerAction::UseGlobalInstead => {
                    suppress_refresh.set(true);
                    user_overrode_profiles.set(true);
                    apply_global.set_active(true);
                    apply_per_game.set_active(false);
                    suppress_refresh.set(false);
                    refresh_preview();
                }
                BannerAction::UseOneProfile => {
                    user_overrode_profiles.set(false);
                    refresh_preview();
                }
                BannerAction::AlsoUpdatePerGame(profile_name) => {
                    suppress_refresh.set(true);
                    user_overrode_profiles.set(true);
                    apply_global.set_active(true);
                    apply_per_game.set_active(true);
                    include_global.set_active(true);
                    select_profile_by_name(&profile_name);
                    suppress_refresh.set(false);
                    refresh_preview();
                }
                BannerAction::CopyBgmodPath(path) => {
                    banner.button.clipboard().set_text(&path);
                    banner.button.set_label("Copied");
                }
            }
        });
    }

    // Custom folder picker
    {
        let weak_parent = parent
            .root()
            .and_then(|r| r.downcast::<gtk::Window>().ok())
            .map(|w| w.downgrade());
        let installs_state = installs_state.clone();
        let populate_installs = populate_installs.clone();
        let weak_banner = banner.downgrade();
        let closed_for_picker = closed_state.clone();
        let cancellable = cancellable.clone();
        choose_btn.connect_clicked(move |btn| {
            if closed_for_picker.get() {
                return;
            }
            let picker = gtk::FileDialog::builder()
                .title("Select GOverlay or gameconfig folder")
                .modal(true)
                .build();
            let installs_state = installs_state.clone();
            let populate_installs = populate_installs.clone();
            let weak_banner = weak_banner.clone();
            let weak_btn = btn.downgrade();
            let closed_cb = closed_for_picker.clone();
            let parent_window = weak_parent.as_ref().and_then(gtk::glib::WeakRef::upgrade);
            picker.select_folder(parent_window.as_ref(), Some(&cancellable), move |result| {
                if closed_cb.get() {
                    return;
                }
                let announce_error = |msg: &str| {
                    if let Some(banner) = weak_banner.upgrade() {
                        banner.show_error(msg);
                    }
                    if let Some(b) = weak_btn.upgrade() {
                        b.announce(msg, gtk::AccessibleAnnouncementPriority::Medium);
                    }
                };
                match result {
                    Ok(file) => {
                        let Some(path) = file.path() else {
                            announce_error("Choose a local folder on disk.");
                            return;
                        };
                        match inspect_custom_folder(&path) {
                            Ok(install) => {
                                if let Some(banner) = weak_banner.upgrade() {
                                    banner.hide();
                                }
                                let idx = {
                                    let mut list = installs_state.borrow_mut();
                                    if let Some(pos) = list
                                        .iter()
                                        .position(|i| i.gameconfig_dir == install.gameconfig_dir)
                                    {
                                        list[pos] = install;
                                        pos as u32
                                    } else {
                                        list.push(install);
                                        (list.len() - 1) as u32
                                    }
                                };
                                populate_installs(idx);
                            }
                            Err(msg) => announce_error(&msg),
                        }
                    }
                    Err(error)
                        if matches!(
                            error.kind::<gtk::DialogError>(),
                            Some(gtk::DialogError::Cancelled | gtk::DialogError::Dismissed)
                        ) => {}
                    Err(_) => announce_error("Could not open the folder picker."),
                }
            });
        });
    }

    let weak_dialog = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(d) = weak_dialog.upgrade() {
            d.close();
        }
    });

    let on_imported = Rc::new(on_imported);
    let weak_dialog = dialog.downgrade();
    let weak_banner = banner.downgrade();
    confirm.connect_clicked(move |btn| {
        if submitted.get() || closed_state.get() {
            return;
        }
        let Some(plan) = current_plan.borrow_mut().take() else {
            return;
        };
        submitted.set(true);
        btn.set_sensitive(false);
        match apply_import_plan(&plan) {
            Ok(outcome) => {
                closed_state.set(true);
                if let Some(d) = weak_dialog.upgrade() {
                    d.close();
                }
                on_imported(outcome);
            }
            Err(error) => {
                submitted.set(false);
                current_plan.replace(Some(plan));
                btn.set_sensitive(true);
                if let Some(banner) = weak_banner.upgrade() {
                    banner.show_error(&error);
                }
                btn.announce(&error, gtk::AccessibleAnnouncementPriority::Medium);
            }
        }
    });

    dialog.present(Some(parent));
    dialog
}
