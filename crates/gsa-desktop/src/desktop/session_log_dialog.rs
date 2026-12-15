//! Guided Proton session log import dialog with safe local `~/steam-<appid>.log` detection.
use super::label;
use crate::{guard::physical_syntax, privacy::PrivatePath};
use adw::prelude::*;
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

const PROTON_LOG_SNIPPET: &str = "PROTON_LOG=1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DetectedSessionLog {
    pub path: PrivatePath,
    pub filename: String,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
}

pub(super) fn present(
    parent: &impl IsA<gtk::Widget>,
    game_title: &str,
    app_id: Option<&str>,
    on_import: impl Fn(PrivatePath) + 'static,
) -> adw::Dialog {
    let home = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    open_with_home(parent, game_title, app_id, home.as_deref(), on_import)
}

pub(super) fn steam_app_id_from_key(key: &str) -> Option<&str> {
    let tail = key
        .strip_prefix("steam-native-")
        .or_else(|| key.strip_prefix("steam-flatpak-"))?;
    let (app_id, hash) = tail.split_once('-')?;
    if !valid_steam_app_id(app_id)
        || hash.len() != 12
        || !hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    Some(app_id)
}

fn valid_steam_app_id(app_id: &str) -> bool {
    !app_id.is_empty()
        && !app_id.starts_with('0')
        && app_id.len() <= 12
        && app_id.bytes().all(|b| b.is_ascii_digit())
        && app_id.parse::<u32>().is_ok_and(|id| id > 0)
}

fn verify_non_symlink_chain(path: &Path) -> Option<PathBuf> {
    if !physical_syntax(path) {
        return None;
    }
    let normalized: PathBuf = path.components().collect();
    let mut cur = PathBuf::new();
    for comp in normalized.components() {
        cur.push(comp);
        let meta = fs::symlink_metadata(&cur).ok()?;
        if meta.file_type().is_symlink() {
            return None;
        }
    }
    Some(normalized)
}

fn verify_non_symlink_dir(dir: &Path) -> Option<PathBuf> {
    let normalized = verify_non_symlink_chain(dir)?;
    let meta = fs::symlink_metadata(&normalized).ok()?;
    let file_type = meta.file_type();
    if file_type.is_symlink() || !file_type.is_dir() {
        return None;
    }
    Some(normalized)
}

fn verify_regular_local_log(path: &Path) -> Option<(u64, Option<SystemTime>)> {
    let meta = fs::symlink_metadata(path).ok()?;
    let file_type = meta.file_type();
    if file_type.is_symlink() || !file_type.is_file() || meta.len() == 0 {
        return None;
    }
    Some((meta.len(), meta.modified().ok()))
}

fn validate_chosen_log_path(path: Option<PathBuf>) -> Result<PrivatePath, &'static str> {
    let Some(path) = path.and_then(|p| PrivatePath::new(p).ok()) else {
        return Err("Choose a local file. Remote locations cannot be imported.");
    };
    if verify_non_symlink_chain(path.for_local_storage()).is_none()
        || verify_regular_local_log(path.for_local_storage()).is_none()
    {
        return Err(
            "Choose a non-empty regular local file. Symlinks and empty files cannot be imported.",
        );
    }
    Ok(path)
}

pub(super) fn detect_session_log_in(
    home: &Path,
    app_id: Option<&str>,
) -> Option<DetectedSessionLog> {
    let app_id = app_id.filter(|id| valid_steam_app_id(id))?;
    let home = verify_non_symlink_dir(home)?;
    let filename = format!("steam-{app_id}.log");
    let candidate = home.join(&filename);
    let (bytes, modified) = verify_regular_local_log(&candidate)?;
    let path = PrivatePath::new(candidate).ok()?;
    Some(DetectedSessionLog {
        path,
        filename,
        bytes,
        modified,
    })
}

pub(super) fn format_size(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * 1024 * 1024;
    if bytes < KIB {
        format!("{bytes} B")
    } else if bytes < MIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else if bytes < GIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else {
        format!("{:.1} GiB", bytes as f64 / GIB as f64)
    }
}

pub(super) fn format_age_at(modified: Option<SystemTime>, now: SystemTime) -> String {
    let Some(secs) = modified
        .and_then(|time| now.duration_since(time).ok())
        .map(|duration| duration.as_secs())
    else {
        return "Updated recently".to_owned();
    };
    if secs < 60 {
        "Just now".to_owned()
    } else if secs < 3600 {
        format!("{} min ago", secs / 60)
    } else if secs < 86_400 {
        let hours = secs / 3600;
        if hours == 1 {
            "1 hr ago".to_owned()
        } else {
            format!("{hours} hrs ago")
        }
    } else {
        let days = secs / 86_400;
        if days == 1 {
            "1 day ago".to_owned()
        } else {
            format!("{days} days ago")
        }
    }
}

pub(super) fn open_with_home(
    parent: &impl IsA<gtk::Widget>,
    game_title: &str,
    app_id: Option<&str>,
    home: Option<&Path>,
    on_import: impl Fn(PrivatePath) + 'static,
) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title("Import Proton log")
        .content_width(560)
        .content_height(580)
        .width_request(300)
        .height_request(360)
        .build();
    dialog.set_widget_name("session-log-dialog");

    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(false);
    header.set_show_start_title_buttons(false);
    let close = gtk::Button::with_label("Close");
    close.set_widget_name("close-session-log");
    header.pack_end(&close);

    let banner = adw::Banner::builder()
        .use_markup(false)
        .revealed(false)
        .build();
    banner.set_widget_name("session-log-banner");

    let body = super::column();
    body.set_spacing(16);

    // 1. Optional troubleshooting note
    let scope_card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    scope_card.add_css_class("card");
    scope_card.add_css_class("gsa-overview");
    let scope_title = super::heading(
        &format!("Optional troubleshooting for {game_title}"),
        "title-4",
        2,
    );
    let scope_body = label(
        "Importing a Proton log is optional and never needed for setup recommendations. It parses an existing log file for loaded Proton, DXVK, VKD3D, and NVAPI versions, NVIDIA Reflex calls, waitable swapchains, and VKD3D descriptor_heap diagnostics.",
        "body",
    );
    scope_card.append(&scope_title);
    scope_card.append(&scope_body);
    body.append(&scope_card);

    // 2. 3-step PROTON_LOG=1 guide + 1-click copy
    let valid_app_id = app_id.filter(|id| valid_steam_app_id(id));
    let log_name = valid_app_id.map_or_else(
        || "steam-<appid>.log".to_owned(),
        |id| format!("steam-{id}.log"),
    );

    let steps_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    steps_card.add_css_class("card");
    steps_card.add_css_class("gsa-overview");
    let steps_heading = super::heading("How to capture a Proton log", "title-4", 2);
    steps_card.append(&steps_heading);
    for step in [
        "1. Temporarily add PROTON_LOG=1 before %command% in Steam Launch Options (or PROTON_LOG=1 %command% if empty).",
        "2. Launch the game to the menu, then exit completely.",
        &format!("3. Import {log_name} below, then remove PROTON_LOG=1 afterward."),
    ] {
        steps_card.append(&label(step, "body"));
    }

    let copy_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let copy_button = gtk::Button::with_label("Copy PROTON_LOG=1");
    copy_button.set_widget_name("copy-proton-log-env");
    let copied_status = label("", "metadata");
    copied_status.set_widget_name("proton-log-copied-status");
    copied_status.set_valign(gtk::Align::Center);
    copied_status.set_wrap(false);
    copy_row.append(&copy_button);
    copy_row.append(&copied_status);
    steps_card.append(&copy_row);
    body.append(&steps_card);

    {
        let copied_status = copied_status.clone();
        copy_button.connect_clicked(move |btn| {
            btn.clipboard().set_text(PROTON_LOG_SNIPPET);
            copied_status.set_label("Copied");
            super::show_toast(btn, "Copied PROTON_LOG=1");
            super::safe_announce(
                btn,
                "Copied PROTON_LOG=1",
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        });
    }

    // 3. Auto-detected ~/steam-<appid>.log or fallback picker
    let import_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let choose_btn = gtk::Button::with_label("Choose another file…");
    choose_btn.set_widget_name("choose-session-log");
    choose_btn.set_halign(gtk::Align::Start);

    let on_import = Rc::new(on_import);
    let closed_state = Rc::new(Cell::new(false));
    let cancellable = gtk::gio::Cancellable::new();
    {
        let closed_on_close = closed_state.clone();
        let cancellable_on_close = cancellable.clone();
        dialog.connect_closed(move |_| {
            closed_on_close.set(true);
            cancellable_on_close.cancel();
        });
    }
    let detected_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    import_box.append(&detected_slot);
    import_box.append(&choose_btn);
    body.append(&import_box);

    {
        let home_bg = home.map(Path::to_path_buf);
        let app_id_bg = valid_app_id.map(str::to_owned);
        let app_id_msg = app_id_bg.clone();
        let slot_w = detected_slot.downgrade();
        let weak_dialog = dialog.downgrade();
        let on_import = on_import.clone();
        let weak_banner = banner.downgrade();
        let weak_choose = choose_btn.downgrade();
        let closed_for_detect = closed_state.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            let detected = gtk::gio::spawn_blocking(move || {
                home_bg
                    .as_deref()
                    .and_then(|home_dir| detect_session_log_in(home_dir, app_id_bg.as_deref()))
            })
            .await
            .ok()
            .flatten();

            if closed_for_detect.get() {
                return;
            }
            let Some(slot) = slot_w.upgrade() else {
                return;
            };
            if let Some(detected) = detected {
                let detected_card = gtk::Box::new(gtk::Orientation::Vertical, 8);
                detected_card.set_widget_name("detected-session-log");
                detected_card.add_css_class("card");
                detected_card.add_css_class("gsa-overview");

                let detected_heading = super::heading("Detected Proton log", "title-4", 2);
                let filename_label = label(&detected.filename, "body");
                let meta_label = label(
                    &format!(
                        "{} · {}",
                        format_size(detected.bytes),
                        format_age_at(detected.modified, SystemTime::now())
                    ),
                    "metadata",
                );
                let import_btn = gtk::Button::with_label("Import detected log");
                import_btn.set_widget_name("import-detected-session-log");
                import_btn.add_css_class("suggested-action");
                import_btn.set_halign(gtk::Align::Start);

                detected_card.append(&detected_heading);
                detected_card.append(&filename_label);
                detected_card.append(&meta_label);
                detected_card.append(&import_btn);
                slot.append(&detected_card);

                let weak_detected_card = detected_card.downgrade();
                let closed_for_detected = closed_for_detect.clone();
                let validating = Rc::new(Cell::new(false));
                import_btn.connect_clicked(move |btn| {
                    if closed_for_detected.get() || validating.get() {
                        return;
                    }
                    validating.set(true);
                    btn.set_sensitive(false);
                    let log_path = detected.path.for_local_storage().to_path_buf();
                    let detected_path = detected.path.clone();
                    let weak_dialog = weak_dialog.clone();
                    let on_import = on_import.clone();
                    let weak_banner = weak_banner.clone();
                    let weak_choose = weak_choose.clone();
                    let weak_card = weak_detected_card.clone();
                    let btn_w = btn.downgrade();
                    let closed_done = closed_for_detected.clone();
                    let validating_done = validating.clone();
                    gtk::glib::MainContext::default().spawn_local(async move {
                        let still_valid = gtk::gio::spawn_blocking(move || {
                            log_path
                                .parent()
                                .and_then(verify_non_symlink_dir)
                                .is_some()
                                && verify_regular_local_log(&log_path).is_some()
                        })
                        .await
                        .unwrap_or(false);
                        validating_done.set(false);
                        if closed_done.get() {
                            return;
                        }
                        if still_valid {
                            closed_done.set(true);
                            if let Some(d) = weak_dialog.upgrade() {
                                d.close();
                            }
                            on_import(detected_path);
                        } else {
                            if let Some(b) = btn_w.upgrade() {
                                b.set_sensitive(true);
                            }
                            const MSG: &str = "The detected log is no longer available as a regular local file. Capture a new log or choose another file.";
                            if let Some(banner) = weak_banner.upgrade() {
                                banner.set_title(MSG);
                                banner.set_revealed(true);
                            }
                            if let Some(card) = weak_card.upgrade() {
                                card.set_visible(false);
                            }
                            if let Some(choose_btn) = weak_choose.upgrade() {
                                choose_btn.add_css_class("suggested-action");
                                choose_btn.grab_focus();
                                super::safe_announce(
                                    &choose_btn,
                                    MSG,
                                    gtk::AccessibleAnnouncementPriority::Medium,
                                );
                            }
                        }
                    });
                });
            } else {
                let status_text = if let Some(id) = app_id_msg.as_deref() {
                    format!("No steam-{id}.log found in your home folder yet.")
                } else {
                    "Automatic detection is unavailable for this installation.".to_owned()
                };
                let missing_label = label(&status_text, "dim-label");
                missing_label.set_widget_name("session-log-missing-status");
                slot.append(&missing_label);
                if let Some(choose_btn) = weak_choose.upgrade() {
                    choose_btn.add_css_class("suggested-action");
                }
            }
        });
    }

    {
        let weak_parent = parent
            .root()
            .and_then(|r| r.downcast::<gtk::Window>().ok())
            .map(|w| w.downgrade());
        let weak_dialog = dialog.downgrade();
        let weak_banner = banner.downgrade();
        let on_import = on_import.clone();
        let closed_for_picker = closed_state.clone();
        let cancellable = cancellable.clone();
        choose_btn.connect_clicked(move |btn| {
            if closed_for_picker.get() {
                return;
            }
            let picker = gtk::FileDialog::builder()
                .title("Import a Proton session log")
                .modal(true)
                .build();
            let weak_dialog = weak_dialog.clone();
            let weak_banner = weak_banner.clone();
            let on_import = on_import.clone();
            let weak_btn = btn.downgrade();
            let closed_cb = closed_for_picker.clone();
            let parent_window = weak_parent.as_ref().and_then(gtk::glib::WeakRef::upgrade);
            picker.open(parent_window.as_ref(), Some(&cancellable), move |result| {
                if closed_cb.get() {
                    return;
                }
                match result {
                    Ok(file) => {
                        let chosen = file.path();
                        let weak_dialog = weak_dialog.clone();
                        let weak_banner = weak_banner.clone();
                        let on_import = on_import.clone();
                        let weak_btn = weak_btn.clone();
                        let closed_done = closed_cb.clone();
                        gtk::glib::MainContext::default().spawn_local(async move {
                            let validated =
                                gtk::gio::spawn_blocking(move || validate_chosen_log_path(chosen))
                                    .await
                                    .unwrap_or(Err("Could not validate the selected log file."));
                            if closed_done.get() {
                                return;
                            }
                            match validated {
                                Ok(path) => {
                                    closed_done.set(true);
                                    if let Some(d) = weak_dialog.upgrade() {
                                        d.close();
                                    }
                                    on_import(path);
                                }
                                Err(msg) => {
                                    if let Some(banner) = weak_banner.upgrade() {
                                        banner.set_title(msg);
                                        banner.set_revealed(true);
                                    }
                                    if let Some(btn_ref) = weak_btn.upgrade() {
                                        super::safe_announce(
                                            &btn_ref,
                                            msg,
                                            gtk::AccessibleAnnouncementPriority::Medium,
                                        );
                                    }
                                }
                            }
                        });
                    }
                    Err(error)
                        if matches!(
                            error.kind::<gtk::DialogError>(),
                            Some(gtk::DialogError::Cancelled | gtk::DialogError::Dismissed)
                        ) => {}
                    Err(_) => {
                        if let Some(banner) = weak_banner.upgrade() {
                            banner.set_title(
                                "The log picker could not open. You can retry importing the file.",
                            );
                            banner.set_revealed(true);
                        }
                    }
                }
            });
        });
    }

    let weak_dialog = dialog.downgrade();
    close.connect_clicked(move |_| {
        if let Some(d) = weak_dialog.upgrade() {
            d.close();
        }
    });

    let scroller = super::scroll(&body);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&banner);
    content.append(&scroller);

    let shell = adw::ToolbarView::new();
    shell.add_top_bar(&header);
    shell.set_content(Some(&content));

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&shell));
    dialog.set_child(Some(&toast_overlay));
    dialog.present(Some(parent));
    dialog
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn steam_app_id_from_key_validates_steam_keys_strictly() {
        assert_eq!(
            steam_app_id_from_key("steam-native-2183900-0123456789ab"),
            Some("2183900")
        );
        assert_eq!(
            steam_app_id_from_key("steam-flatpak-730-abcdef012345"),
            Some("730")
        );
        assert_eq!(steam_app_id_from_key("lutris-native-0123456789ab"), None);
        assert_eq!(steam_app_id_from_key("steam-native-0-0123456789ab"), None);
        assert_eq!(
            steam_app_id_from_key("steam-native-000730-0123456789ab"),
            None
        );
        assert_eq!(steam_app_id_from_key("steam-native-abc-0123456789ab"), None);
        assert_eq!(steam_app_id_from_key("steam-native-2183900-nothex"), None);
    }

    #[test]
    fn detect_session_log_rejects_symlinks_traversal_zero_byte_and_bad_ids() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir(&home).unwrap();

        // Valid regular non-empty log
        let real_log = home.join("steam-2183900.log");
        fs::write(&real_log, b"Proton 10.0 log line\n").unwrap();
        let detected = detect_session_log_in(&home, Some("2183900")).unwrap();
        assert_eq!(detected.filename, "steam-2183900.log");
        assert_eq!(detected.bytes, 21);
        assert_eq!(format!("{:?}", detected.path), "$GAME");

        // Real $HOME with trailing slash still accepted
        let trailing_real = PathBuf::from(format!("{}/", home.display()));
        let detected_trailing = detect_session_log_in(&trailing_real, Some("2183900")).unwrap();
        assert_eq!(detected_trailing.path.for_local_storage(), real_log);

        // Invalid app_ids (including leading-zero IDs) rejected
        for bad_id in [
            None,
            Some(""),
            Some("0"),
            Some("00"),
            Some("000730"),
            Some("../2183900"),
            Some("2183900/foo"),
            Some("abc"),
            Some("9999999999999"),
            Some("4294967296"),
        ] {
            assert!(
                detect_session_log_in(&home, bad_id).is_none(),
                "expected rejection for app_id {bad_id:?}"
            );
        }

        // Zero-byte log rejected
        let empty_log = home.join("steam-730.log");
        fs::write(&empty_log, b"").unwrap();
        assert!(detect_session_log_in(&home, Some("730")).is_none());

        // Directory target rejected
        let dir_log = home.join("steam-999.log");
        fs::create_dir(&dir_log).unwrap();
        assert!(detect_session_log_in(&home, Some("999")).is_none());

        // Relative or parent-traversal home rejected
        assert!(detect_session_log_in(Path::new("relative/home"), Some("2183900")).is_none());
        let traversal_home = home.join("../home");
        assert!(detect_session_log_in(&traversal_home, Some("2183900")).is_none());

        // Symlinked target file rejected
        let sym_log = home.join("steam-550.log");
        std::os::unix::fs::symlink(&real_log, &sym_log).unwrap();
        assert!(detect_session_log_in(&home, Some("550")).is_none());

        // Symlinked $HOME rejected (both with and without trailing slash)
        let sym_home = dir.path().join("sym_home");
        std::os::unix::fs::symlink(&home, &sym_home).unwrap();
        assert!(detect_session_log_in(&sym_home, Some("2183900")).is_none());
        let trailing_sym_home = PathBuf::from(format!("{}/", sym_home.display()));
        assert!(detect_session_log_in(&trailing_sym_home, Some("2183900")).is_none());

        // FileDialog path validation rejects remote/symlink/empty/directory/traversal picks
        assert!(validate_chosen_log_path(None).is_err());
        assert!(validate_chosen_log_path(Some(sym_log)).is_err());
        assert!(validate_chosen_log_path(Some(empty_log)).is_err());
        assert!(validate_chosen_log_path(Some(dir_log)).is_err());
        assert!(validate_chosen_log_path(Some(home.join("../home/steam-2183900.log"))).is_err());
        assert_eq!(
            validate_chosen_log_path(Some(real_log.clone()))
                .unwrap()
                .for_local_storage(),
            real_log
        );
    }

    #[cfg(unix)]
    #[test]
    fn detect_session_log_and_picker_reject_fifo_without_blocking() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir(&home).unwrap();

        let fifo_log = home.join("steam-2183900.log");
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &fifo_log,
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::from_raw_mode(0o600),
            0,
        )
        .unwrap();

        assert!(verify_regular_local_log(&fifo_log).is_none());
        assert!(detect_session_log_in(&home, Some("2183900")).is_none());
        assert!(validate_chosen_log_path(Some(fifo_log)).is_err());
    }

    #[test]
    fn format_size_and_age_cover_boundary_units() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1024), "1.0 KiB");
        assert_eq!(format_size(1536), "1.5 KiB");
        assert_eq!(format_size(1024 * 1024), "1.0 MiB");
        assert_eq!(format_size(2 * 1024 * 1024 * 1024), "2.0 GiB");

        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(200_000);
        assert_eq!(format_age_at(None, now), "Updated recently");
        assert_eq!(
            format_age_at(Some(now + Duration::from_secs(10)), now),
            "Updated recently"
        );
        assert_eq!(
            format_age_at(Some(now - Duration::from_secs(30)), now),
            "Just now"
        );
        assert_eq!(
            format_age_at(Some(now - Duration::from_secs(120)), now),
            "2 min ago"
        );
        assert_eq!(
            format_age_at(Some(now - Duration::from_secs(3600)), now),
            "1 hr ago"
        );
        assert_eq!(
            format_age_at(Some(now - Duration::from_secs(7200)), now),
            "2 hrs ago"
        );
        assert_eq!(
            format_age_at(Some(now - Duration::from_secs(86_400)), now),
            "1 day ago"
        );
        assert_eq!(
            format_age_at(Some(now - Duration::from_secs(3 * 86_400)), now),
            "3 days ago"
        );
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn session_log_dialog_detects_copies_validates_toctou_and_renders_cleanly() {
        use crate::desktop::tests::{
            all_labels, capture_scene_variants_at, descendants, on_gtk_thread, read_clipboard_text,
            settle, until,
        };
        use std::cell::RefCell;

        on_gtk_thread(|| {
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path().join("PRIVATE_HOME_SECRET");
            fs::create_dir(&home).unwrap();
            let log_path = home.join("steam-2183900.log");
            fs::write(&log_path, b"Proton log sample payload\n").unwrap();

            let window = adw::Window::builder()
                .default_width(1280)
                .default_height(900)
                .content(&gtk::Box::new(gtk::Orientation::Vertical, 0))
                .build();
            window.add_css_class("gsa-workspace");
            window.present();
            until(|| window.is_mapped());
            settle();

            // 1. Detected log flow + Copy PROTON_LOG=1 + no raw HOME path leaked
            let imported: Rc<RefCell<Vec<PrivatePath>>> = Rc::new(RefCell::new(Vec::new()));
            let imported_ref = imported.clone();
            let dialog = open_with_home(
                &window,
                "Space Marine 2",
                Some("2183900"),
                Some(&home),
                move |path| {
                    imported_ref.borrow_mut().push(path);
                },
            );
            settle();

            let widget_tree = descendants(&dialog);
            let visible_text = all_labels(&dialog).join("\n");
            assert!(!visible_text.contains("PRIVATE_HOME_SECRET"));
            assert!(visible_text.contains("steam-2183900.log"));
            assert!(visible_text.contains("never needed"));

            let copy_btn = widget_tree
                .iter()
                .find(|w| w.widget_name() == "copy-proton-log-env")
                .and_then(|w| w.clone().downcast::<gtk::Button>().ok())
                .unwrap();
            copy_btn.emit_clicked();
            settle();
            assert_eq!(
                read_clipboard_text(&copy_btn).as_deref(),
                Some("PROTON_LOG=1")
            );
            assert!(all_labels(&dialog).iter().any(|l| l == "Copied"));
            let copied_status = widget_tree
                .iter()
                .find(|w| w.widget_name() == "proton-log-copied-status")
                .and_then(|w| w.clone().downcast::<gtk::Label>().ok())
                .unwrap();
            assert!(!copied_status.wraps());
            let toast_overlay = widget_tree
                .iter()
                .find_map(|w| w.clone().downcast::<adw::ToastOverlay>().ok())
                .unwrap();
            assert!(
                all_labels(&toast_overlay)
                    .iter()
                    .any(|t| t == "Copied PROTON_LOG=1")
            );

            // Check wide & narrow responsiveness with zero criticals
            capture_scene_variants_at(
                &window,
                "session-log-dialog",
                || {},
                || {
                    assert!(dialog.width() <= window.width());
                },
            );

            let import_btn = widget_tree
                .iter()
                .find(|w| w.widget_name() == "import-detected-session-log")
                .and_then(|w| w.clone().downcast::<gtk::Button>().ok())
                .unwrap();
            assert!(import_btn.has_css_class("suggested-action"));
            import_btn.emit_clicked();
            settle();
            assert_eq!(imported.borrow().len(), 1);
            assert_eq!(imported.borrow()[0].for_local_storage(), log_path);

            // 2. TOCTOU symlink replacement between dialog open and Import click (focus recovery)
            let other_target = dir.path().join("other.log");
            fs::write(&other_target, b"real other log\n").unwrap();
            let toctou_imported: Rc<RefCell<Vec<PrivatePath>>> = Rc::new(RefCell::new(Vec::new()));
            let toctou_ref = toctou_imported.clone();
            let dialog_toctou = open_with_home(
                &window,
                "Space Marine 2",
                Some("2183900"),
                Some(&home),
                move |path| {
                    toctou_ref.borrow_mut().push(path);
                },
            );
            settle();
            let toctou_tree = descendants(&dialog_toctou);
            let detected_card_toctou = toctou_tree
                .iter()
                .find(|w| w.widget_name() == "detected-session-log")
                .unwrap()
                .clone();
            let import_btn_toctou = toctou_tree
                .iter()
                .find(|w| w.widget_name() == "import-detected-session-log")
                .and_then(|w| w.clone().downcast::<gtk::Button>().ok())
                .unwrap();
            let choose_btn_toctou = toctou_tree
                .iter()
                .find(|w| w.widget_name() == "choose-session-log")
                .and_then(|w| w.clone().downcast::<gtk::Button>().ok())
                .unwrap();
            assert!(import_btn_toctou.grab_focus());
            settle();
            assert_eq!(
                gtk::prelude::GtkWindowExt::focus(&window).as_ref(),
                Some(import_btn_toctou.upcast_ref::<gtk::Widget>())
            );
            fs::remove_file(&log_path).unwrap();
            std::os::unix::fs::symlink(&other_target, &log_path).unwrap();
            import_btn_toctou.emit_clicked();
            settle();
            assert!(toctou_imported.borrow().is_empty());
            let banner = toctou_tree
                .iter()
                .find(|w| w.widget_name() == "session-log-banner")
                .and_then(|w| w.clone().downcast::<adw::Banner>().ok())
                .unwrap();
            assert!(banner.is_revealed());
            assert!(banner.title().contains("no longer available"));
            assert!(!detected_card_toctou.is_visible());
            assert!(choose_btn_toctou.has_css_class("suggested-action"));
            assert_eq!(
                gtk::prelude::GtkWindowExt::focus(&window).as_ref(),
                Some(choose_btn_toctou.upcast_ref::<gtk::Widget>())
            );
            dialog_toctou.close();
            settle();

            // 2b. TOCTOU $HOME swapped to a symlink between dialog open and Import click
            let swappable_home = dir.path().join("swappable_home");
            fs::create_dir(&swappable_home).unwrap();
            let swappable_log = swappable_home.join("steam-2183900.log");
            fs::write(&swappable_log, b"initial log\n").unwrap();
            let swap_target_home = dir.path().join("swap_target_home");
            fs::create_dir(&swap_target_home).unwrap();
            fs::write(
                swap_target_home.join("steam-2183900.log"),
                b"swapped home log\n",
            )
            .unwrap();
            let home_toctou_imported: Rc<RefCell<Vec<PrivatePath>>> =
                Rc::new(RefCell::new(Vec::new()));
            let home_toctou_ref = home_toctou_imported.clone();
            let dialog_home_toctou = open_with_home(
                &window,
                "Space Marine 2",
                Some("2183900"),
                Some(&swappable_home),
                move |path| {
                    home_toctou_ref.borrow_mut().push(path);
                },
            );
            settle();
            let home_toctou_tree = descendants(&dialog_home_toctou);
            let import_btn_home_toctou = home_toctou_tree
                .iter()
                .find(|w| w.widget_name() == "import-detected-session-log")
                .and_then(|w| w.clone().downcast::<gtk::Button>().ok())
                .unwrap();
            let choose_btn_home_toctou = home_toctou_tree
                .iter()
                .find(|w| w.widget_name() == "choose-session-log")
                .and_then(|w| w.clone().downcast::<gtk::Button>().ok())
                .unwrap();
            assert!(import_btn_home_toctou.grab_focus());
            settle();
            fs::remove_dir_all(&swappable_home).unwrap();
            std::os::unix::fs::symlink(&swap_target_home, &swappable_home).unwrap();
            import_btn_home_toctou.emit_clicked();
            settle();
            assert!(home_toctou_imported.borrow().is_empty());
            let home_banner = home_toctou_tree
                .iter()
                .find(|w| w.widget_name() == "session-log-banner")
                .and_then(|w| w.clone().downcast::<adw::Banner>().ok())
                .unwrap();
            assert!(home_banner.is_revealed());
            assert_eq!(
                gtk::prelude::GtkWindowExt::focus(&window).as_ref(),
                Some(choose_btn_home_toctou.upcast_ref::<gtk::Widget>())
            );
            dialog_home_toctou.close();
            settle();

            // 3. Missing log fallback: no import button, Choose another file is suggested-action
            let empty_home = dir.path().join("empty_home");
            fs::create_dir(&empty_home).unwrap();
            let dialog_missing = open_with_home(
                &window,
                "Space Marine 2",
                Some("2183900"),
                Some(&empty_home),
                |_| {},
            );
            settle();
            let missing_tree = descendants(&dialog_missing);
            assert!(
                !missing_tree
                    .iter()
                    .any(|w| w.widget_name() == "import-detected-session-log")
            );
            let choose_btn = missing_tree
                .iter()
                .find(|w| w.widget_name() == "choose-session-log")
                .and_then(|w| w.clone().downcast::<gtk::Button>().ok())
                .unwrap();
            assert!(choose_btn.has_css_class("suggested-action"));
            dialog_missing.close();
            settle();

            // 4. present() entry point works cleanly when app_id is None
            let dialog_present = present(&window, "Space Marine 2", None, |_| {});
            settle();
            let present_tree = descendants(&dialog_present);
            let close_btn = present_tree
                .iter()
                .find(|w| w.widget_name() == "close-session-log")
                .and_then(|w| w.clone().downcast::<gtk::Button>().ok())
                .unwrap();
            close_btn.emit_clicked();
            settle();

            window.close();
            settle();
        });
    }
}
