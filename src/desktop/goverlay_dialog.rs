//! Explicit user-confirmed Import to GOverlay dialog with installation auto-detection,
//! custom folder selection, individual setting toggles, Global vs Per-Game scope controls,
//! and live change preview.
use super::label;
use crate::workspace::{
    GoverlayAction, GoverlayItem, GoverlayScopeAdvice,
    goverlay_export::{
        GoverlayImportOutcome, GoverlayImportPlan, GoverlayInstall, apply_import_plan,
        build_import_plan, discover_goverlay_installs, inspect_custom_folder,
        match_existing_profile, preview_plan, sanitize_profile_name,
    },
};
use adw::prelude::*;
use gtk::accessible::Property;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn format_item_title(item: &GoverlayItem) -> String {
    match item.action {
        GoverlayAction::Disable => {
            if item.control.is_premade() && matches!(item.name.as_str(), "gamemoderun" | "mangohud")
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
    game_title: &str,
    game_key: &str,
    items: Vec<GoverlayItem>,
    on_imported: impl Fn(GoverlayImportOutcome) + 'static,
) -> adw::Dialog {
    let installs = discover_goverlay_installs();
    open_with_installs(parent, game_title, game_key, items, installs, on_imported)
}

pub(super) fn open_with_installs(
    parent: &impl IsA<gtk::Widget>,
    game_title: &str,
    game_key: &str,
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

    let banner = adw::Banner::builder()
        .use_markup(false)
        .revealed(false)
        .build();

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

    let scope_group = super::preferences_group(
        "Profiles to update",
        Some(
            "Existing unrelated settings and comments in bgmod.conf are preserved. A .bak backup is created before overwriting.",
        ),
    );

    let apply_global = adw::SwitchRow::builder()
        .title("Global profile (most games)")
        .subtitle(format!(
            "Update gameconfig/global/bgmod.conf ({global_count} global item{})",
            if global_count == 1 { "" } else { "s" }
        ))
        .use_markup(false)
        .active(global_count > 0)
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
        .active(per_game_count > 0)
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
    content.append(&banner);
    content.append(&super::scroll(&body));

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&content));
    dialog.set_child(Some(&toolbar));

    let current_plan: Rc<RefCell<Option<GoverlayImportPlan>>> = Rc::new(RefCell::new(None));
    let item_toggles_rc = Rc::new(item_toggles);
    let suppress_refresh = Rc::new(Cell::new(false));
    let game_title_rc = Rc::new(game_title.to_owned());
    let game_key_rc = Rc::new(game_key.to_owned());

    let refresh_profiles = {
        let installs_state = installs_state.clone();
        let install_row = install_row.clone();
        let profile_model = profile_model.clone();
        let profile_combo = profile_combo.clone();
        let game_title_rc = game_title_rc.clone();
        let game_key_rc = game_key_rc.clone();
        Rc::new(move || {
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
        let install_row = install_row.clone();
        let items_group = items_group.clone();
        let select_all = select_all.clone();
        let select_none = select_none.clone();
        let apply_global = apply_global.clone();
        let apply_per_game = apply_per_game.clone();
        let profile_combo = profile_combo.clone();
        let profile_model = profile_model.clone();
        let profile_entry = profile_entry.clone();
        let include_global = include_global_in_per_game.clone();
        let enable_tweaks = enable_tweaks.clone();
        let preview_label = preview_label.clone();
        let confirm = confirm.clone();
        let banner = banner.clone();
        let current_plan = current_plan.clone();
        let item_toggles_rc = item_toggles_rc.clone();
        let game_title_rc = game_title_rc.clone();
        Rc::new(move || {
            let selected_items: Vec<GoverlayItem> = item_toggles_rc
                .iter()
                .filter(|(_, toggle)| toggle.is_active())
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
                confirm.set_sensitive(false);
                preview_label.set_label(
                    "No GOverlay installation detected automatically. Use Choose folder… above to pick your GOverlay directory.",
                );
                banner.set_revealed(false);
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
                    preview_label.set_label(&preview_plan(&plan));
                    current_plan.replace(Some(plan));
                    confirm.set_sensitive(true);
                    banner.set_revealed(false);
                }
                Err(message) => {
                    current_plan.replace(None);
                    confirm.set_sensitive(false);
                    preview_label.set_label(&message);
                    banner.set_revealed(false);
                }
            }
        })
    };

    let populate_installs = {
        let installs_state = installs_state.clone();
        let install_model = install_model.clone();
        let install_row = install_row.clone();
        let refresh_profiles = refresh_profiles.clone();
        let refresh_preview = refresh_preview.clone();
        Rc::new(move |select_index: u32| {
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
    for (_, toggle) in item_toggles_rc.iter() {
        let refresh_preview = refresh_preview.clone();
        let suppress_refresh = suppress_refresh.clone();
        toggle.connect_active_notify(move |_| {
            if !suppress_refresh.get() {
                refresh_preview();
            }
        });
    }
    {
        let item_toggles_rc = item_toggles_rc.clone();
        let suppress_refresh = suppress_refresh.clone();
        let refresh_preview = refresh_preview.clone();
        select_all.connect_clicked(move |_| {
            suppress_refresh.set(true);
            for (_, toggle) in item_toggles_rc.iter() {
                toggle.set_active(true);
            }
            suppress_refresh.set(false);
            refresh_preview();
        });
    }
    {
        let item_toggles_rc = item_toggles_rc.clone();
        let suppress_refresh = suppress_refresh.clone();
        let refresh_preview = refresh_preview.clone();
        select_none.connect_clicked(move |_| {
            suppress_refresh.set(true);
            for (_, toggle) in item_toggles_rc.iter() {
                toggle.set_active(false);
            }
            suppress_refresh.set(false);
            refresh_preview();
        });
    }
    for toggle in [
        &apply_global,
        &apply_per_game,
        &include_global_in_per_game,
        &enable_tweaks,
    ] {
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

    // Custom folder picker
    {
        let parent_window = parent.root().and_then(|r| r.downcast::<gtk::Window>().ok());
        let installs_state = installs_state.clone();
        let populate_installs = populate_installs.clone();
        let banner = banner.clone();
        choose_btn.connect_clicked(move |_| {
            let picker = gtk::FileDialog::builder()
                .title("Select GOverlay or gameconfig folder")
                .modal(true)
                .build();
            let installs_state = installs_state.clone();
            let populate_installs = populate_installs.clone();
            let banner = banner.clone();
            picker.select_folder(
                parent_window.as_ref(),
                None::<&gtk::gio::Cancellable>,
                move |result| match result {
                    Ok(file) => {
                        let Some(path) = file.path() else {
                            banner.set_title("Choose a local folder on disk.");
                            banner.set_revealed(true);
                            return;
                        };
                        match inspect_custom_folder(&path) {
                            Ok(install) => {
                                banner.set_revealed(false);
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
                            Err(msg) => {
                                banner.set_title(&msg);
                                banner.set_revealed(true);
                            }
                        }
                    }
                    Err(error)
                        if matches!(
                            error.kind::<gtk::DialogError>(),
                            Some(gtk::DialogError::Cancelled | gtk::DialogError::Dismissed)
                        ) => {}
                    Err(_) => {
                        banner.set_title("Could not open the folder picker.");
                        banner.set_revealed(true);
                    }
                },
            );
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
    confirm.connect_clicked(move |_| {
        let Some(plan) = current_plan.borrow().clone() else {
            return;
        };
        match apply_import_plan(&plan) {
            Ok(outcome) => {
                if let Some(d) = weak_dialog.upgrade() {
                    d.close();
                }
                on_imported(outcome);
            }
            Err(error) => {
                banner.set_title(&error);
                banner.set_revealed(true);
            }
        }
    });

    dialog.present(Some(parent));
    dialog
}
