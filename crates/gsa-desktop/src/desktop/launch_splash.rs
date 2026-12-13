//! Compact, non-blocking launch splash window shown briefly by `gsa-run` before a game starts
//! (and previewable directly from the Global Launch Profile page).
use super::theme::ThemeState;
use adw::prelude::*;
use gsa_launch::launch_profile::{
    GsaLaunchReceipt, GsaProfileStore, ProfileScope, validate_receipt_key,
};
use gtk::glib;
use std::time::{Duration, Instant};

const SPLASH_DURATION_MS: u64 = 3000;

/// Standalone CLI entry point for `gsadvisor-desktop --launch-splash <receipt-key>`.
pub fn run_launch_splash(receipt_key: &str) -> glib::ExitCode {
    if validate_receipt_key(receipt_key).is_err() {
        eprintln!("Invalid launch splash key.");
        return glib::ExitCode::from(2);
    }
    let receipt = match GsaProfileStore::from_environment()
        .and_then(|store| store.load_receipt(receipt_key))
    {
        Ok(Some(r)) if r.total_overrides() > 0 => r,
        _ => return glib::ExitCode::SUCCESS,
    };

    gtk::gdk::set_allowed_backends("wayland,x11");
    if adw::init().is_err() || gtk::gdk::Display::default().is_none() {
        return glib::ExitCode::SUCCESS;
    }

    let app = adw::Application::builder()
        .application_id("io.github.p1tcode.GameSetupAdvisor.LaunchSplash")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let receipt_clone = receipt.clone();
    let theme_holder: std::rc::Rc<std::cell::RefCell<Option<std::rc::Rc<ThemeState>>>> =
        std::rc::Rc::new(std::cell::RefCell::new(None));
    let theme_activate = theme_holder.clone();
    app.connect_activate(move |app| {
        if let Some(win) = app.active_window() {
            win.present();
            return;
        }
        theme_activate.replace(install_splash_styles());
        let subtitle = match &receipt_clone.profile_id {
            Some(id) => format!("Profile: {id}"),
            None => "Global Launch Profile".to_owned(),
        };
        let win = build_splash_window(Some(app), &subtitle, &receipt_clone, true);
        win.present();
    });

    let code = app.run_with_args::<&str>(&[]);
    drop(theme_holder);
    code
}

/// Preview the exact launch splash card inside the running desktop app.
pub fn present_preview(parent: &impl IsA<gtk::Widget>, subtitle: &str, receipt: &GsaLaunchReceipt) {
    let transient = parent.root().and_then(|r| r.downcast::<gtk::Window>().ok());
    let win = build_splash_window(None, subtitle, receipt, true);
    if let Some(parent_win) = transient.as_ref() {
        win.set_transient_for(Some(parent_win));
    }
    win.present();
}

fn install_splash_styles() -> Option<std::rc::Rc<ThemeState>> {
    let display = gtk::gdk::Display::default()?;
    let css = gtk::CssProvider::new();
    css.load_from_string(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(
        &display,
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    Some(ThemeState::new(&display))
}

fn build_splash_window(
    app: Option<&adw::Application>,
    subtitle: &str,
    receipt: &GsaLaunchReceipt,
    auto_close: bool,
) -> adw::Window {
    let mut builder = adw::Window::builder()
        .title("gsa-run · Applying launch profile")
        .default_width(420)
        .resizable(false)
        .decorated(false);
    if let Some(a) = app {
        builder = builder.application(a);
    }
    let window = builder.build();
    window.add_css_class("gsa-workspace");
    window.add_css_class("gsa-launch-splash-win");
    window.set_widget_name("gsa-launch-splash-window");
    window.set_focus_on_click(false);
    window.set_focus_visible(false);
    if app.is_some() {
        window.set_can_focus(false);
    }

    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("gsa-launch-splash-card");
    card.update_property(&[gtk::accessible::Property::Label(
        "gsa-run launch profile summary",
    )]);

    // Header strip
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    head.set_valign(gtk::Align::Center);
    let icon = gtk::Image::from_icon_name("preferences-system-symbolic");
    icon.set_pixel_size(18);
    icon.add_css_class("gsa-splash-icon");
    head.append(&icon);

    let title_col = gtk::Box::new(gtk::Orientation::Vertical, 1);
    title_col.set_hexpand(true);
    let title_lbl = gtk::Label::builder()
        .label("gsa-run · Loading launch options")
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    title_lbl.add_css_class("gsa-splash-title");
    title_col.append(&title_lbl);

    let sub_lbl = gtk::Label::builder()
        .label(subtitle)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    sub_lbl.add_css_class("gsa-splash-subtitle");
    title_col.append(&sub_lbl);
    head.append(&title_col);

    let total = receipt.total_overrides();
    let badge_text = if total == 1 {
        "1 active".to_owned()
    } else {
        format!("{total} active")
    };
    let count_pill = gtk::Label::new(Some(&badge_text));
    count_pill.add_css_class("gsa-active-pill");
    count_pill.set_valign(gtk::Align::Center);
    head.append(&count_pill);
    card.append(&head);

    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    card.append(&sep);

    // Applied overrides list
    let list_box = gtk::Box::new(gtk::Orientation::Vertical, 5);
    if total == 0 {
        let empty = gtk::Label::builder()
            .label("No active overrides configured yet — enable tweaks in Global Profile or a game's Tweaks Catalog.")
            .xalign(0.0)
            .wrap(true)
            .build();
        empty.add_css_class("dim-label");
        list_box.append(&empty);
    } else {
        if let Some(gs_scope) = receipt.gamescope_scope {
            let cmd = if receipt.gamescope_args.is_empty() {
                "gamescope --".to_owned()
            } else {
                format!("gamescope {} --", receipt.gamescope_args.join(" "))
            };
            list_box.append(&splash_item_row(&cmd, "Gamescope", "gsa-good", gs_scope));
        }
        for w in &receipt.wrappers {
            list_box.append(&splash_item_row(
                w.wrapper.binary_name(),
                "Wrapper",
                "gsa-good",
                w.scope,
            ));
        }
        for (key, entry) in receipt.env.iter().chain(receipt.custom_env.iter()) {
            let assignment = format!("{key}={}", entry.value);
            let scope_cls = match entry.scope {
                ProfileScope::Global => "gsa-accent",
                ProfileScope::PerGame => "gsa-good",
            };
            list_box.append(&splash_item_row(
                &assignment,
                entry.scope.short_label(),
                scope_cls,
                entry.scope,
            ));
        }
        for key in &receipt.unset {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.add_css_class("gsa-splash-row");
            let token = gtk::Label::builder()
                .label(format!("unset {key}"))
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .width_chars(0)
                .hexpand(true)
                .build();
            token.add_css_class("gsa-splash-token");
            row.append(&token);
            let chip = gtk::Label::new(Some("Unset"));
            chip.add_css_class("gsa-tweak-micro-chip");
            chip.add_css_class("gsa-medium");
            row.append(&chip);
            list_box.append(&row);
        }
    }

    if total > 7 {
        let sc = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(240)
            .child(&list_box)
            .build();
        card.append(&sc);
    } else {
        card.append(&list_box);
    }

    // Countdown progress bar & hint
    let progress = gtk::ProgressBar::new();
    progress.add_css_class("gsa-splash-progress");
    progress.set_fraction(1.0);
    card.append(&progress);

    let hint = gtk::Label::builder()
        .label("Starting game · auto-closes in 3s (click or press Esc to dismiss)")
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    hint.add_css_class("gsa-splash-hint");
    card.append(&hint);

    window.set_content(Some(&card));

    // Dismiss on click (released) unless interacting with a scrollbar, or on Escape
    let click = gtk::GestureClick::new();
    let win_click = window.downgrade();
    let card_pick = card.downgrade();
    click.connect_released(move |_, n_press, x, y| {
        if n_press != 1 {
            return;
        }
        if let Some(card_w) = card_pick.upgrade()
            && let Some(hit) = card_w.pick(x, y, gtk::PickFlags::DEFAULT)
            && (hit.is::<gtk::Scrollbar>() || hit.ancestor(gtk::Scrollbar::static_type()).is_some())
        {
            return;
        }
        if let Some(w) = win_click.upgrade() {
            w.close();
        }
    });
    card.add_controller(click);

    let key_ctl = gtk::EventControllerKey::new();
    let win_key = window.downgrade();
    key_ctl.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            if let Some(w) = win_key.upgrade() {
                w.close();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key_ctl);

    if auto_close {
        let start = Instant::now();
        let total_dur = Duration::from_millis(SPLASH_DURATION_MS);
        let prog_w = progress.downgrade();
        let win_w = window.downgrade();
        glib::timeout_add_local(Duration::from_millis(50), move || {
            let Some(w) = win_w.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let elapsed = start.elapsed();
            if elapsed >= total_dur {
                w.close();
                return glib::ControlFlow::Break;
            }
            if let Some(p) = prog_w.upgrade() {
                let remaining =
                    1.0 - (elapsed.as_secs_f64() / total_dur.as_secs_f64()).clamp(0.0, 1.0);
                p.set_fraction(remaining);
            }
            glib::ControlFlow::Continue
        });
    }

    window
}

fn splash_item_row(text: &str, badge: &str, badge_cls: &str, scope: ProfileScope) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.add_css_class("gsa-splash-row");
    let token = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .hexpand(true)
        .build();
    token.add_css_class("gsa-splash-token");
    row.append(&token);

    let chip = gtk::Label::new(Some(badge));
    chip.add_css_class("gsa-tweak-micro-chip");
    chip.add_css_class(badge_cls);
    chip.set_tooltip_text(Some(scope.label()));
    row.append(&chip);
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::tests::{all_labels, on_gtk_thread, settle};
    use gsa_launch::launch_profile::{GsaLaunchProfile, RECEIPT_SCHEMA_VERSION};

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn build_splash_window_renders_custom_env_when_only_custom_env_is_set() {
        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let game_key = "steam-native-777-custom-env";

            let mut profile = GsaLaunchProfile::new_empty();
            profile
                .set_custom_env("WINEDLLOVERRIDES", "dxgi=n,b")
                .unwrap();
            store.save_game(game_key, &profile).unwrap();
            let eff = store.load_effective(Some(game_key)).unwrap();

            let rcpt = GsaLaunchReceipt {
                schema_version: RECEIPT_SCHEMA_VERSION,
                timestamp_ms: 0,
                mode: "preview".into(),
                profile_id: Some(game_key.into()),
                env: eff.env,
                custom_env: eff.custom_env,
                unset: eff.unset,
                wrappers: eff.wrappers,
                skipped_wrappers: Vec::new(),
                gamescope_args: Vec::new(),
                gamescope_scope: None,
            };
            assert_eq!(rcpt.total_overrides(), 1);

            let win = build_splash_window(None, "Custom Env", &rcpt, false);
            let labels = all_labels(&win);
            assert!(labels.iter().any(|l| l == "1 active"), "{labels:?}");
            assert!(
                labels.iter().any(|l| l == "WINEDLLOVERRIDES=dxgi=n,b"),
                "{labels:?}"
            );
            assert!(
                !labels
                    .iter()
                    .any(|l| l.contains("No active overrides configured yet")),
                "{labels:?}"
            );

            win.close();
            settle();
        });
    }
}
