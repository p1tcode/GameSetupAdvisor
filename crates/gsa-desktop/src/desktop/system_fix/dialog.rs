use adw::prelude::*;

use crate::desktop::{code_preview_block, heading, label, show_toast};
use gsa_actions::system_fix::{
    ApplyTiming, HostSystemEnv, SystemFixOutcome, SystemFixPlan, execute_apply,
};

/// Present the confirmation warning dialog before invoking `pkexec` for a system fix.
pub(in crate::desktop) fn present_apply_dialog(
    parent: &impl IsA<gtk::Widget>,
    plan: SystemFixPlan,
    env: HostSystemEnv,
    on_applied: Option<std::rc::Rc<dyn Fn(bool)>>,
) {
    let dialog = adw::Dialog::builder()
        .title("Apply system setting as administrator")
        .content_width(560)
        .width_request(320)
        .build();
    dialog.set_widget_name("system-fix-confirm-dialog");

    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.set_margin_start(18);
    body.set_margin_end(18);

    body.append(&heading(plan.title, "title-3", 2));
    body.append(&label(plan.why_manual, "body"));

    let timing_note = match plan.timing {
        ApplyTiming::Immediate => {
            "Writes a dedicated drop-in file under /etc/sysctl.d/ and applies it live. Existing system files are not modified, and if sysctl rejects the value the drop-in is automatically deleted."
        }
        ApplyTiming::RequiresReboot => {
            "Writes dedicated systemd drop-in files under /etc/systemd/. Existing system files are not modified. Reboot (or run `sudo systemctl daemon-reexec` and log out/back in) for the new limit to take effect."
        }
        ApplyTiming::RequiresRelogin => {
            "Writes a dedicated PAM drop-in file under /etc/security/limits.d/. Existing system files are not modified. Log out and back in for the new limit to take effect."
        }
    };
    let warn_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    warn_box.add_css_class("gsa-notice-banner");
    warn_box.append(&label(
        "Administrator password required (Polkit / pkexec)",
        "heading",
    ));
    warn_box.append(&label(timing_note, "body"));
    body.append(&warn_box);

    if !plan.files.is_empty() {
        let mut preview_text = String::new();
        for (idx, f) in plan.files.iter().enumerate() {
            if idx > 0 {
                preview_text.push('\n');
            }
            preview_text.push_str(f.path);
            preview_text.push('\n');
            for line in f.contents.lines() {
                preview_text.push_str("  ");
                preview_text.push_str(line);
                preview_text.push('\n');
            }
        }
        body.append(&code_preview_block(
            "Exact drop-in file(s) to write",
            preview_text.trim_end(),
        ));
    }

    body.append(&code_preview_block(
        "Undo / restore distro default",
        &plan.undo_command,
    ));

    let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    btn_row.set_margin_top(6);

    let copy_btn = gtk::Button::with_label(plan.copy_label);
    copy_btn.set_widget_name("system-fix-dialog-copy");
    copy_btn.add_css_class("flat");
    copy_btn.set_tooltip_text(Some("Copy the terminal command to apply this manually"));
    {
        let cmd_text = plan.copy_command.clone();
        copy_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&cmd_text);
            btn.set_label("Copied");
        });
    }
    btn_row.append(&copy_btn);

    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    btn_row.append(&spacer);

    let cancel_btn = gtk::Button::with_label("Cancel");
    cancel_btn.set_widget_name("system-fix-dialog-cancel");
    {
        let dlg = dialog.downgrade();
        cancel_btn.connect_clicked(move |_| {
            if let Some(d) = dlg.upgrade() {
                d.close();
            }
        });
    }
    btn_row.append(&cancel_btn);

    let confirm_btn = gtk::Button::with_label("Apply as admin…");
    confirm_btn.set_widget_name("system-fix-dialog-confirm");
    confirm_btn.add_css_class("suggested-action");
    let host_weak = parent.as_ref().downgrade();
    let overlay_weak = super::super::toast_overlay_for(parent.as_ref()).map(|o| o.downgrade());
    let win_weak = parent
        .as_ref()
        .root()
        .and_then(|r| r.downcast::<gtk::Window>().ok())
        .map(|w| w.downgrade());
    let dlg_weak = dialog.downgrade();
    let cancel_weak = cancel_btn.downgrade();
    confirm_btn.connect_clicked(move |btn| {
        btn.set_sensitive(false);
        btn.set_label("Applying…");
        if let Some(c) = cancel_weak.upgrade() {
            c.set_sensitive(false);
        }
        if let Some(d) = dlg_weak.upgrade() {
            d.set_can_close(false);
        }
        let plan_bg = plan.clone();
        let env_bg = env.clone();
        let plan_ui = plan.clone();
        let btn_weak = btn.downgrade();
        let dlg_w = dlg_weak.clone();
        let host_w = host_weak.clone();
        let overlay_w = overlay_weak.clone();
        let win_w = win_weak.clone();
        let cb = on_applied.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            let outcome = gtk::gio::spawn_blocking(move || execute_apply(&plan_bg, &env_bg))
                .await
                .unwrap_or_else(|_| SystemFixOutcome::Failed {
                    step: "Background worker",
                    detail: "Background administrator task failed unexpectedly.".to_owned(),
                    rolled_back: false,
                });
            if let Some(d) = dlg_w.upgrade() {
                d.set_can_close(true);
                d.close();
            }
            if let Some(b) = btn_weak.upgrade() {
                b.set_sensitive(true);
            }
            let host = host_w
                .upgrade()
                .or_else(|| {
                    overlay_w
                        .as_ref()
                        .and_then(gtk::glib::WeakRef::upgrade)
                        .map(Cast::upcast::<gtk::Widget>)
                })
                .or_else(|| {
                    win_w
                        .as_ref()
                        .and_then(gtk::glib::WeakRef::upgrade)
                        .map(Cast::upcast::<gtk::Widget>)
                });
            match outcome {
                SystemFixOutcome::Applied { message } => {
                    if let Some(h) = &host {
                        show_toast(h, &message);
                    }
                    if let Some(on_ok) = &cb {
                        on_ok(plan_ui.timing == ApplyTiming::Immediate);
                    }
                }
                SystemFixOutcome::Cancelled => {
                    if let Some(h) = &host {
                        show_toast(h, "Cancelled — no system files were changed.");
                    }
                }
                SystemFixOutcome::AuthFailed { detail } => {
                    if let Some(h) = &host {
                        present_error_dialog(
                            h,
                            "Administrator authentication failed",
                            "Polkit authentication",
                            &detail,
                            false,
                            &plan_ui,
                        );
                    }
                }
                SystemFixOutcome::Failed {
                    step,
                    detail,
                    rolled_back,
                } => {
                    if let Some(h) = &host {
                        present_error_dialog(
                            h,
                            "Could not apply system setting",
                            step,
                            &detail,
                            rolled_back,
                            &plan_ui,
                        );
                    }
                }
            }
        });
    });
    btn_row.append(&confirm_btn);
    body.append(&btn_row);

    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_height(true)
        .max_content_height(640)
        .child(&body)
        .build();

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroll));
    dialog.set_child(Some(&toolbar));
    dialog.set_focus(Some(&cancel_btn));
    dialog.present(Some(parent));
}

fn present_error_dialog(
    parent: &impl IsA<gtk::Widget>,
    heading_text: &str,
    step: &str,
    detail: &str,
    rolled_back: bool,
    plan: &SystemFixPlan,
) {
    let mut body = format!("Step: {step}\n\n{detail}");
    if rolled_back {
        body.push_str(
            "\n\nSafety rollback: any newly created drop-in file was automatically removed, so your system configuration is unchanged.",
        );
    }
    let alert = adw::AlertDialog::builder()
        .heading(heading_text)
        .body(&body)
        .build();
    alert.set_widget_name("system-fix-error-dialog");
    alert.add_responses(&[("copy", plan.copy_label), ("close", "Close")]);
    alert.set_default_response(Some("close"));
    alert.set_close_response("close");
    alert.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
    let cmd = plan.copy_command.clone();
    let host = parent.as_ref().downgrade();
    alert.connect_response(Some("copy"), move |_, _| {
        if let Some(w) = host.upgrade() {
            w.clipboard().set_text(&cmd);
            show_toast(&w, "Copied terminal command");
        }
    });
    alert.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_actions::system_fix::{DROPIN_VM_MAX_MAP_COUNT, SystemFixKind, build_plan};
    use std::path::PathBuf;

    fn systemd_host(is_steamos: bool) -> HostSystemEnv {
        HostSystemEnv {
            is_flatpak: false,
            is_nixos: false,
            is_steamos,
            is_ostree: false,
            has_systemd: true,
            has_limits_d: true,
            pkexec_path: Some(PathBuf::from("/usr/bin/pkexec")),
            has_sysctl: true,
            has_vm_max_map_count_knob: true,
            has_split_lock_knob: true,
        }
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn system_fix_confirm_and_error_dialogs_render_copy_and_cancel_cleanly() {
        use crate::desktop::settings_view::SettingsView;
        use crate::desktop::tests::{
            all_labels, button_by_label, descendants, on_gtk_thread, read_clipboard_text,
            rich_steam_report, screenshot, settle, until,
        };
        use crate::desktop::theme::ThemePalette;

        on_gtk_thread(|| {
            let app = adw::Application::builder()
                .application_id("io.github.p1tcode.GameSetupAdvisor.SystemFixTest")
                .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
                .build();
            app.register(None::<&gtk::gio::Cancellable>).unwrap();
            let display = gtk::gdk::Display::default().expect("display");
            let css = gtk::CssProvider::new();
            css.load_from_string(include_str!("../style.css"));
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
            let theme = crate::desktop::theme::ThemeState::new(&display);
            theme.set_color_scheme(adw::ColorScheme::ForceDark);
            theme.set_palette(ThemePalette::default());

            let mut report = rich_steam_report();
            if let Some(caps) = report.system.host_capabilities.as_mut() {
                // cpu.rlimit_nofile is suppressed on kernels with /dev/ntsync (NTSync
                // does not depend on ESync eventfd descriptors) or active FSync (>= 5.16).
                caps.ntsync_device = false;
            }
            report.system.kernel = Some("5.10.0".into());
            report.system.telemetry = Some(gsa_collect::collection::system::HostTelemetry {
                vm_max_map_count: Some(65_530),
                split_lock_mitigate: Some(1),
                rlimit_nofile: Some(gsa_collect::collection::system::RlimitNofile {
                    soft: Some(1024),
                    hard: Some(4096),
                }),
                ..Default::default()
            });
            report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
            let view = gsa_workspace::ReportView::project(report, gsa_workspace::AttemptToken(1))
                .expect("projected report view");

            let settings = SettingsView::new();
            let assess_btn = gtk::Button::with_label("Assess");
            settings.render_with_recheck(
                &view,
                |_| {},
                Some((std::rc::Rc::new(|_, _| {}), &assess_btn)),
                Some(std::rc::Rc::new(|| {})),
                None,
                None,
                None,
            );

            let overlay = adw::ToastOverlay::new();
            let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
            settings.root.set_vexpand(true);
            root.append(&settings.root);
            overlay.set_child(Some(&root));

            let win = adw::ApplicationWindow::builder()
                .application(&app)
                .default_width(960)
                .default_height(880)
                .content(&overlay)
                .build();
            win.add_css_class("gsa-workspace");
            win.present();
            until(|| win.is_mapped());
            settle();

            let card_labels = all_labels(&settings.root).join("\n");
            assert!(card_labels.contains("System setting · Admin required"));
            assert!(card_labels.contains("vm.max_map_count = 65530"));
            assert!(card_labels.contains("vm.max_map_count = 2147483642"));
            assert!(card_labels.contains("RLIMIT_NOFILE hard = 4096"));
            screenshot(&win, "system-fix-cards.png");

            let env = systemd_host(false);
            let plan = build_plan(SystemFixKind::VmMaxMapCount, &env);
            present_apply_dialog(&root, plan.clone(), env, None);
            until(|| {
                descendants(&win)
                    .into_iter()
                    .any(|w| w.widget_name() == "system-fix-confirm-dialog" && w.is_mapped())
            });
            settle();
            screenshot(&win, "system-fix-confirm-dialog.png");

            let dlg = descendants(&win)
                .into_iter()
                .find(|w| w.widget_name() == "system-fix-confirm-dialog")
                .and_then(|w| w.downcast::<adw::Dialog>().ok())
                .expect("system-fix-confirm-dialog");
            let text = all_labels(&dlg).join("\n");
            assert!(text.contains("Administrator password required"));
            assert!(text.contains(DROPIN_VM_MAX_MAP_COUNT));
            assert!(text.contains("Undo / restore distro default"));

            let copy_btn = descendants(&dlg)
                .into_iter()
                .find(|w| w.widget_name() == "system-fix-dialog-copy")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("copy command button");
            copy_btn.emit_clicked();
            settle();
            let clip = read_clipboard_text(&copy_btn).unwrap_or_default();
            assert!(clip.contains(DROPIN_VM_MAX_MAP_COUNT));
            assert!(clip.contains("sysctl -p"));

            button_by_label(&dlg, "Cancel").emit_clicked();
            until(|| !dlg.is_mapped());
            settle();

            present_error_dialog(
                &root,
                "Could not apply system setting",
                "Applying sysctl",
                "sysctl: permission denied",
                true,
                &plan,
            );
            until(|| {
                descendants(&win)
                    .into_iter()
                    .any(|w| w.widget_name() == "system-fix-error-dialog" && w.is_mapped())
            });
            settle();
            let err_dlg = descendants(&win)
                .into_iter()
                .find(|w| w.widget_name() == "system-fix-error-dialog")
                .and_then(|w| w.downcast::<adw::AlertDialog>().ok())
                .expect("system-fix-error-dialog");
            assert!(err_dlg.body().contains("Safety rollback"));
            assert!(err_dlg.body().contains("sysctl: permission denied"));
            err_dlg.close();
            until(|| !err_dlg.is_mapped());

            theme.set_color_scheme(adw::ColorScheme::Default);
            win.close();
            settle();
        });
    }
}
