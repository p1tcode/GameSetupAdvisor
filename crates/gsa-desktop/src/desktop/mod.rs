//! Native presentation. Only owned workspace projections cross into widget properties.
mod apply_profile_dialog;
mod attempt_view;
mod detail_view;
mod gamescope_section;
mod global_profile_view;
mod history_view;
mod ignored_rules;
mod launch_splash;
mod launcher_actions;
mod library_view;
mod online_panel;
mod profile_switch;
mod session_log_dialog;
mod settings_view;
mod system_fix;
#[cfg(test)]
mod tests;
mod theme;
mod tweaks_view;
mod workspace_rail;
use adw::prelude::*;
use attempt_view::AttemptView;
use gsa_workspace::*;
use gtk::{accessible::Property, glib};
pub use launch_splash::run_launch_splash;
pub use library_view::LibraryView;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use theme::{ThemePalette, ThemeState};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct DesktopPreferences {
    pub color_scheme: String,
    pub palette: String,
    pub library_sort: String,
    pub default_tweaks_filter: String,
    pub onboarding_dismissed: bool,
}

impl Default for DesktopPreferences {
    fn default() -> Self {
        Self {
            color_scheme: "system".to_owned(),
            palette: palette_key(ThemePalette::MidnightTelemetry).to_owned(),
            library_sort: library_view::LibrarySort::TitleAsc.key().to_owned(),
            default_tweaks_filter: "recommended_active".to_owned(),
            onboarding_dismissed: false,
        }
    }
}

impl DesktopPreferences {
    pub fn load_from(path: &Path) -> Self {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return Self::default();
        };
        if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 64 * 1024 {
            return Self::default();
        }
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| format!("serialize preferences: {e}"))?;
        gsa_storage::atomic::write_private_file(path, body.as_bytes())
    }

    fn resolved_color_scheme(&self) -> adw::ColorScheme {
        match self.color_scheme.as_str() {
            "light" => adw::ColorScheme::ForceLight,
            "dark" => adw::ColorScheme::ForceDark,
            _ => adw::ColorScheme::Default,
        }
    }

    fn set_color_scheme(&mut self, scheme: adw::ColorScheme) {
        self.color_scheme = match scheme {
            adw::ColorScheme::ForceLight => "light",
            adw::ColorScheme::ForceDark => "dark",
            _ => "system",
        }
        .to_owned();
    }

    fn resolved_palette(&self) -> ThemePalette {
        palette_from_key(&self.palette)
    }

    fn resolved_sort(&self) -> library_view::LibrarySort {
        library_view::LibrarySort::from_key(&self.library_sort)
    }

    fn resolved_tweaks_filter(&self) -> tweaks_view::CatalogFilter {
        match self.default_tweaks_filter.as_str() {
            "compatible" => tweaks_view::CatalogFilter::Compatible,
            "all" => tweaks_view::CatalogFilter::All,
            _ => tweaks_view::CatalogFilter::RecommendedAndActive,
        }
    }
}

fn default_preferences_path() -> Option<PathBuf> {
    gsa_storage::xdg_config_home()
        .ok()
        .map(|base| base.join(gsa_storage::TOOL_ID).join("desktop.json"))
}

const fn palette_key(palette: ThemePalette) -> &'static str {
    match palette {
        ThemePalette::MidnightTelemetry => "midnight-telemetry",
        ThemePalette::ConsoleNavy => "console-navy",
        ThemePalette::CachyOsTeal => "cachyos-teal",
        ThemePalette::ObsidianCopper => "obsidian-copper",
        ThemePalette::AdwaitaNeutral => "adwaita-neutral",
    }
}

fn palette_from_key(key: &str) -> ThemePalette {
    match key {
        "console-navy" => ThemePalette::ConsoleNavy,
        "cachyos-teal" => ThemePalette::CachyOsTeal,
        "obsidian-copper" => ThemePalette::ObsidianCopper,
        "adwaita-neutral" => ThemePalette::AdwaitaNeutral,
        _ => ThemePalette::MidnightTelemetry,
    }
}

pub fn run() -> glib::ExitCode {
    gtk::gdk::set_allowed_backends("wayland,x11");
    if adw::init().is_err() {
        eprintln!("GSA_DISPLAY_UNAVAILABLE");
        return glib::ExitCode::FAILURE;
    }
    let Some(display) = gtk::gdk::Display::default() else {
        return glib::ExitCode::FAILURE;
    };
    let (backend, label) = match display.type_().name() {
        "GdkWaylandDisplay" => ("wayland", "Display backend: Wayland"),
        "GdkX11Display" => ("x11", "Display backend: X11"),
        _ => {
            eprintln!("GSA_DISPLAY_UNAVAILABLE");
            return glib::ExitCode::FAILURE;
        }
    };
    eprintln!("GSA_DISPLAY_BACKEND={backend}");
    let fallback = backend == "x11" && std::env::var_os("GDK_BACKEND").is_none();
    let flags = if std::env::var_os("GSA_DESKTOP_NON_UNIQUE").as_deref()
        == Some(std::ffi::OsStr::new("1"))
    {
        gtk::gio::ApplicationFlags::NON_UNIQUE
    } else {
        gtk::gio::ApplicationFlags::FLAGS_NONE
    };
    let app = adw::Application::builder()
        .application_id("io.github.p1tcode.GameSetupAdvisor")
        .flags(flags)
        .build();
    // Retain the service until after the main loop, where clean cancel + join is safe.
    let owner = Rc::new(RefCell::new(None::<Rc<DesktopController>>));
    let activated_owner = owner.clone();
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        activated_owner.replace(Some(DesktopController::new(app, label, fallback)));
    });
    let result = app.run_with_args::<&str>(&[]);
    if let Some(controller) = owner.take() {
        controller.flush_pending_saves();
        controller.remove_source();
        controller.history.finish();
        if let Some(service) = controller.service.take() {
            service.shutdown();
        }
    }
    result
}

fn label(text: &str, class: &str) -> gtk::Label {
    let widget = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build();
    widget.add_css_class(class);
    widget
}
fn heading(text: &str, class: &str, level: i32) -> gtk::Label {
    let widget = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .accessible_role(gtk::AccessibleRole::Heading)
        .build();
    widget.add_css_class(class);
    widget.update_property(&[Property::Level(level)]);
    widget
}
fn column() -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 16);
    box_.set_margin_top(20);
    box_.set_margin_bottom(24);
    box_.set_margin_start(16);
    box_.set_margin_end(16);
    box_
}
fn clear(box_: &gtk::Box) {
    while let Some(child) = box_.first_child() {
        box_.remove(&child);
    }
}
fn clamp(child: &impl IsA<gtk::Widget>) -> adw::Clamp {
    adw::Clamp::builder()
        .maximum_size(1080)
        .tightening_threshold(860)
        .child(child)
        .build()
}
fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .hexpand(true)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build()
}

pub(super) fn show_toast(widget: &impl IsA<gtk::Widget>, message: &str) {
    show_toast_for(widget, message, 2);
}

/// Run a fallible blocking operation on `gio::spawn_blocking` and deliver
/// `Result<T, String>` back to the GTK main context.
pub(in crate::desktop) fn run_bg_result<T, F, C>(work: F, on_done: C)
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
    C: FnOnce(Result<T, String>) + 'static,
{
    glib::MainContext::default().spawn_local(async move {
        let res = gtk::gio::spawn_blocking(work)
            .await
            .unwrap_or_else(|_| Err("Background task failed unexpectedly.".to_owned()));
        on_done(res);
    });
}

pub(super) fn code_preview_block(caption: &str, text: &str) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let cap = label(caption, "caption");
    cap.add_css_class("dim-label");
    section.append(&cap);

    let frame = gtk::Box::new(gtk::Orientation::Vertical, 4);
    frame.add_css_class("gsa-code-block");
    let preview = label(text, "monospace");
    preview.set_selectable(true);
    preview.set_can_focus(false);
    preview.set_wrap(true);
    preview.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    preview.set_hexpand(true);
    frame.append(&preview);
    section.append(&frame);
    section
}

pub(super) fn can_announce_on(
    realized: bool,
    dbus_addr: Option<&std::ffi::OsStr>,
    gtk_a11y: Option<&std::ffi::OsStr>,
) -> bool {
    realized
        && dbus_addr.is_some_and(|v| !v.is_empty())
        && gtk_a11y != Some(std::ffi::OsStr::new("none"))
}

pub(super) fn safe_announce(
    widget: &impl IsA<gtk::Widget>,
    message: &str,
    priority: gtk::AccessibleAnnouncementPriority,
) {
    let widget = widget.as_ref();
    let dbus_addr = std::env::var_os("DBUS_SESSION_BUS_ADDRESS");
    let gtk_a11y = std::env::var_os("GTK_A11Y");
    if can_announce_on(
        widget.is_realized(),
        dbus_addr.as_deref(),
        gtk_a11y.as_deref(),
    ) {
        widget.announce(message, priority);
    }
}

pub(super) fn toast_overlay_for(widget: &impl IsA<gtk::Widget>) -> Option<adw::ToastOverlay> {
    widget
        .clone()
        .upcast::<gtk::Widget>()
        .downcast::<adw::ToastOverlay>()
        .ok()
        .or_else(|| {
            widget
                .ancestor(adw::ToastOverlay::static_type())
                .and_then(|w| w.downcast::<adw::ToastOverlay>().ok())
        })
}

pub(super) fn show_undo_toast(
    widget: &impl IsA<gtk::Widget>,
    message: &str,
    on_undo: impl Fn() + 'static,
) {
    let Some(overlay) = toast_overlay_for(widget) else {
        return;
    };
    let toast = adw::Toast::builder()
        .title(message)
        .button_label("Undo")
        .timeout(6)
        .use_markup(false)
        .build();
    toast.connect_button_clicked(move |_| on_undo());
    overlay.add_toast(toast);
}

fn show_toast_for(widget: &impl IsA<gtk::Widget>, message: &str, timeout: u32) {
    let Some(overlay) = toast_overlay_for(widget) else {
        return;
    };
    let toast = adw::Toast::builder()
        .title(message)
        .timeout(timeout)
        .use_markup(false)
        .build();
    overlay.add_toast(toast);
}

pub(super) fn action_row(title: &str, subtitle: Option<&str>) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .use_markup(false)
        .title_lines(0)
        .subtitle_lines(0)
        .build();
    if let Some(subtitle) = subtitle {
        row.set_subtitle(subtitle);
    }
    row
}

pub(super) fn expander_row(title: &str, subtitle: Option<&str>) -> adw::ExpanderRow {
    let row = adw::ExpanderRow::builder()
        .title(title)
        .use_markup(false)
        .title_lines(0)
        .subtitle_lines(0)
        .build();
    if let Some(subtitle) = subtitle {
        row.set_subtitle(subtitle);
    }
    row
}

pub(super) fn configure_expander(expander: &gtk::Expander) {
    let sync = |expander: &gtk::Expander| {
        if let Some(child) = expander.child() {
            child.set_visible(expander.is_expanded());
        }
    };
    sync(expander);
    expander.connect_expanded_notify(sync);
    expander.connect_child_notify(sync);
}

pub(super) fn expander(label: &str) -> gtk::Expander {
    let widget = gtk::Expander::builder().label(label).build();
    configure_expander(&widget);
    widget
}

pub(super) fn preferences_group(title: &str, description: Option<&str>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(title))
        .build();
    if let Some(description) = description {
        group.set_description(Some(&glib::markup_escape_text(description)));
    }
    group
}

pub(super) fn empty_state(
    icon_name: &str,
    title: &str,
    description: &str,
    child: Option<&impl IsA<gtk::Widget>>,
) -> gtk::Box {
    let container = gtk::Box::new(gtk::Orientation::Vertical, 10);
    container.add_css_class("gsa-empty-state");
    container.set_halign(gtk::Align::Fill);
    container.set_valign(gtk::Align::Center);
    container.set_hexpand(true);
    let icon = gtk::Image::builder()
        .icon_name(icon_name)
        .pixel_size(48)
        .halign(gtk::Align::Center)
        .build();
    icon.add_css_class("dim-label");
    container.append(&icon);
    let heading_label = heading(title, "title-2", 2);
    heading_label.set_justify(gtk::Justification::Center);
    heading_label.set_halign(gtk::Align::Center);
    container.append(&heading_label);
    if !description.is_empty() {
        let desc = label(description, "dim-label");
        desc.set_justify(gtk::Justification::Center);
        desc.set_halign(gtk::Align::Center);
        container.append(&desc);
    }
    if let Some(child) = child {
        container.append(child);
    }
    container
}

fn appearance(
    backend: &str,
    backend_fallback: bool,
    theme: &Rc<ThemeState>,
    on_scheme: impl Fn(adw::ColorScheme) + Clone + 'static,
    on_palette: impl Fn(ThemePalette) + Clone + 'static,
) -> gtk::MenuButton {
    let menu = gtk::MenuButton::builder()
        .icon_name("applications-graphics-symbolic")
        .tooltip_text("Appearance and display")
        .build();
    menu.update_property(&[Property::Label("Appearance")]);
    let popover = gtk::Popover::new();
    let content = column();
    content.set_spacing(10);
    content.append(&label(
        "Appearance preferences are saved automatically.",
        "metadata",
    ));
    let manager = adw::StyleManager::default();
    let scheme_heading = label("Appearance mode", "gsa-theme-section");
    content.append(&scheme_heading);
    let system = gtk::CheckButton::with_label("System");
    let light = gtk::CheckButton::with_label("Light");
    let dark = gtk::CheckButton::with_label("Dark");
    light.set_group(Some(&system));
    dark.set_group(Some(&system));
    match manager.color_scheme() {
        adw::ColorScheme::ForceLight | adw::ColorScheme::PreferLight => light.set_active(true),
        adw::ColorScheme::ForceDark | adw::ColorScheme::PreferDark => dark.set_active(true),
        _ => system.set_active(true),
    }
    for (choice, scheme) in [
        (&system, adw::ColorScheme::Default),
        (&light, adw::ColorScheme::ForceLight),
        (&dark, adw::ColorScheme::ForceDark),
    ] {
        content.append(choice);
        theme.register_scheme_button(scheme, choice);
        let theme = Rc::downgrade(theme);
        let on_scheme = on_scheme.clone();
        choice.connect_toggled(move |choice| {
            if choice.is_active()
                && let Some(theme) = theme.upgrade()
                && !theme.is_syncing()
            {
                theme.set_color_scheme(scheme);
                on_scheme(scheme);
            }
        });
    }
    let fallback = label(
        "System preference unavailable\nSystem is using the light fallback. Choose Light or Dark to override it.",
        "body",
    );
    fallback.set_visible(system.is_active() && !manager.system_supports_color_schemes());
    let weak = fallback.downgrade();
    let system_choice = system.downgrade();
    manager.connect_system_supports_color_schemes_notify(move |manager| {
        if let (Some(fallback), Some(system)) = (weak.upgrade(), system_choice.upgrade()) {
            fallback.set_visible(system.is_active() && !manager.system_supports_color_schemes());
        }
    });
    let weak = fallback.downgrade();
    system.connect_toggled(move |system| {
        if let Some(fallback) = weak.upgrade() {
            fallback.set_visible(
                system.is_active() && !adw::StyleManager::default().system_supports_color_schemes(),
            );
        }
    });
    content.append(&fallback);

    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&label("Color theme", "gsa-theme-section"));
    let mut palette_group: Option<gtk::CheckButton> = None;
    let active_palette = theme.palette();
    for palette in ThemePalette::ALL {
        let choice = gtk::CheckButton::new();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_valign(gtk::Align::Center);
        let swatch = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        swatch.set_valign(gtk::Align::Center);
        swatch.add_css_class("gsa-theme-swatch");
        swatch.add_css_class(palette.swatch_class());
        row.append(&swatch);
        let caption = label(palette.label(), "body");
        caption.set_wrap(false);
        row.append(&caption);
        choice.set_child(Some(&row));
        choice.update_property(&[Property::Label(palette.label())]);
        if let Some(group) = &palette_group {
            choice.set_group(Some(group));
        } else {
            palette_group = Some(choice.clone());
        }
        if palette == active_palette {
            choice.set_active(true);
        }
        theme.register_palette_button(palette, &choice);
        let theme = Rc::downgrade(theme);
        let on_palette = on_palette.clone();
        choice.connect_toggled(move |choice| {
            if choice.is_active()
                && let Some(theme) = theme.upgrade()
                && !theme.is_syncing()
            {
                theme.set_palette(palette);
                on_palette(palette);
            }
        });
        content.append(&choice);
    }

    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&label(backend, "metadata"));
    if backend_fallback {
        content.append(&label(
            "Wayland could not be opened. Using X11.",
            "metadata",
        ));
    }
    popover.set_child(Some(&content));
    menu.set_popover(Some(&popover));
    menu
}

fn about_dialog() -> adw::AboutDialog {
    let icon = gtk::gdk::Display::default()
        .filter(|display| {
            gtk::IconTheme::for_display(display).has_icon("io.github.p1tcode.GameSetupAdvisor")
        })
        .map_or(
            "input-gaming-symbolic",
            |_| "io.github.p1tcode.GameSetupAdvisor",
        );
    adw::AboutDialog::builder()
        .application_name("GameSetupAdvisor")
        .application_icon(icon)
        .developer_name("GameSetupAdvisor contributors")
        .version(env!("CARGO_PKG_VERSION"))
        .comments("Understand your Linux game's settings and review documented guidance.")
        .website(env!("CARGO_PKG_REPOSITORY"))
        .issue_url("https://github.com/p1tcode/GameSetupAdvisor/issues")
        .license_type(gtk::License::MitX11)
        .build()
}

fn about_button(window: &adw::ApplicationWindow) -> gtk::Button {
    let about = gtk::Button::builder()
        .icon_name("help-about-symbolic")
        .tooltip_text("About GameSetupAdvisor")
        .build();
    about.update_property(&[Property::Label("About GameSetupAdvisor")]);
    let parent = window.downgrade();
    about.connect_clicked(move |_| {
        if let Some(parent) = parent.upgrade() {
            about_dialog().present(Some(&parent));
        }
    });
    about
}

fn find_widget_by_name(widget: &impl IsA<gtk::Widget>, name: &str) -> Option<gtk::Widget> {
    if widget.widget_name() == name {
        return Some(widget.upcast_ref::<gtk::Widget>().clone());
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if let Some(found) = find_widget_by_name(&node, name) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn has_visible_focusable_descendant(widget: &gtk::Widget) -> bool {
    let mut child = widget.first_child();
    while let Some(node) = child {
        if node.get_visible() && node.get_sensitive() && node.can_focus() {
            if let Some(banner) = node.downcast_ref::<adw::Banner>() {
                if banner.is_revealed() && has_visible_focusable_descendant(&node) {
                    return true;
                }
            } else if let Some(revealer) = node.downcast_ref::<gtk::Revealer>() {
                if revealer.reveals_child() && has_visible_focusable_descendant(&node) {
                    return true;
                }
            } else if let Some(expander) = node.downcast_ref::<gtk::Expander>() {
                if expander.is_focusable() {
                    return true;
                }
                if expander.is_expanded() && has_visible_focusable_descendant(&node) {
                    return true;
                }
            } else if node.is_focusable() || has_visible_focusable_descendant(&node) {
                return true;
            }
        }
        child = node.next_sibling();
    }
    false
}

fn sync_banners_state(
    banners_scroll: &gtk::ScrolledWindow,
    banners: &gtk::Box,
    availability: &adw::Banner,
    attempt_root: &gtk::Box,
    outcome: &gtk::Box,
) {
    let any_banner =
        availability.is_revealed() || attempt_root.get_visible() || outcome.get_visible();
    banners_scroll.set_visible(any_banner);
    banners_scroll
        .set_can_focus(any_banner && has_visible_focusable_descendant(banners.upcast_ref()));
}

pub struct DesktopController {
    window: adw::ApplicationWindow,
    nav: adw::NavigationView,
    global_profile: global_profile_view::GlobalProfilePage,
    workspace_page: adw::NavigationPage,
    workspace_rail: workspace_rail::WorkspaceRail,
    workspace_title: adw::WindowTitle,
    back: gtk::Button,
    library: LibraryView,
    banners: gtk::Box,
    banners_scroll: gtk::ScrolledWindow,
    availability: adw::Banner,
    outcome: gtk::Box,
    settings: settings_view::SettingsView,
    detail: detail_view::DetailView,
    history: Rc<history_view::HistoryView>,
    assess: gtk::Button,
    compact_assess: gtk::Button,
    launch_game: gtk::Button,
    open_folder: gtk::Button,
    more_menu: gtk::MenuButton,
    more_popover: gtk::Popover,
    import_log: gtk::Button,
    collection_details: gtk::Button,
    refresh: gtk::Button,
    attempt: AttemptView,
    library_attempt: AttemptView,
    rendered: RefCell<Option<(String, Option<AttemptToken>)>>,
    summary: RefCell<String>,
    selected_item: RefCell<Option<String>>,
    service: RefCell<Option<WorkspaceService>>,
    session: RefCell<WorkspaceSession>,
    batch: RefCell<Option<BatchAssess>>,
    /// Kept alive for the window lifetime so theme signals and CSS provider cleanup stay scoped.
    #[cfg_attr(not(test), allow(dead_code))]
    theme: Rc<ThemeState>,
    prefs: RefCell<DesktopPreferences>,
    prefs_path: Option<PathBuf>,
    prefs_save_in_flight: Cell<bool>,
    prefs_save_dirty: Cell<bool>,
    prefs_save_seq: Cell<u64>,
    prefs_save_lock: std::sync::Arc<std::sync::Mutex<u64>>,
    ignored_rules: Rc<RefCell<ignored_rules::IgnoredRules>>,
    ignored_rules_path: Option<PathBuf>,
    ignored_save_in_flight: Cell<bool>,
    ignored_save_dirty: Cell<bool>,
    ignored_save_seq: Cell<u64>,
    ignored_save_lock: std::sync::Arc<std::sync::Mutex<u64>>,
    prefs_dialog: RefCell<Option<adw::PreferencesDialog>>,
    shortcuts_dialog: RefCell<Option<adw::Dialog>>,
    source: RefCell<Option<glib::SourceId>>,
    quit_dialog: RefCell<Option<adw::AlertDialog>>,
    discard_dialog: RefCell<Option<adw::AlertDialog>>,
    force_close: Cell<bool>,
    popping_workspace: Cell<bool>,
    pending_workspace_push: Cell<bool>,
    pending_after_restart: RefCell<Option<PendingAfterRestart>>,
    service_generation: Cell<u64>,
    badge_refresh_seq: Cell<u64>,
    recs_refresh_seq: Cell<u64>,
}

enum PendingAfterRestart {
    Intent(SessionIntent),
    Batch,
}
impl DesktopController {
    pub fn new(app: &adw::Application, backend: &str, fallback: bool) -> Rc<Self> {
        Self::with_service(app, backend, fallback, WorkspaceService::spawn().ok())
    }
    fn with_service(
        app: &adw::Application,
        backend: &str,
        fallback: bool,
        service: Option<WorkspaceService>,
    ) -> Rc<Self> {
        Self::with_services_and_prefs(
            app,
            backend,
            fallback,
            service,
            history::Service::spawn().ok(),
            default_preferences_path(),
        )
    }
    #[cfg(test)]
    fn with_test_services(
        app: &adw::Application,
        backend: &str,
        fallback: bool,
        service: Option<WorkspaceService>,
        history_service: Option<history::Service>,
    ) -> Rc<Self> {
        Self::with_services_and_prefs(app, backend, fallback, service, history_service, None)
    }
    fn with_services_and_prefs(
        app: &adw::Application,
        backend: &str,
        fallback: bool,
        service: Option<WorkspaceService>,
        history_service: Option<history::Service>,
        prefs_path: Option<PathBuf>,
    ) -> Rc<Self> {
        let display = gtk::gdk::Display::default().expect("initialized display");
        let provider = gtk::CssProvider::new();
        provider.load_from_string(include_str!("style.css"));
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let initial_prefs = prefs_path
            .as_deref()
            .map(DesktopPreferences::load_from)
            .unwrap_or_default();
        let ignored_rules_path = prefs_path
            .as_ref()
            .and_then(|_| ignored_rules::default_ignored_rules_path());
        let ignored_rules = Rc::new(RefCell::new(
            ignored_rules_path
                .as_deref()
                .map(ignored_rules::IgnoredRules::load_from)
                .unwrap_or_default(),
        ));
        let theme = ThemeState::new(&display);
        theme.set_color_scheme(initial_prefs.resolved_color_scheme());
        theme.set_palette(initial_prefs.resolved_palette());
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("GameSetupAdvisor")
            .default_width(1340)
            .default_height(840)
            .width_request(360)
            .height_request(360)
            .build();
        window.add_css_class("gsa-workspace");

        let back = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text("Game library")
            .visible(false)
            .build();
        back.update_property(&[Property::Label("Library")]);
        let refresh = gtk::Button::builder()
            .icon_name("view-refresh-symbolic")
            .tooltip_text("Refresh library")
            .build();
        refresh.update_property(&[Property::Label("Refresh library")]);

        let import_log = gtk::Button::with_label("Import Proton log…");
        import_log.set_widget_name("import-proton-log");
        import_log.add_css_class("flat");
        import_log.set_sensitive(false);
        import_log.set_tooltip_text(Some("Optional: add context from an existing local Proton log. Assess works without a log; no game is launched and no settings are changed."));

        let controller_slot: Rc<RefCell<Option<std::rc::Weak<Self>>>> = Rc::new(RefCell::new(None));
        let on_scheme_pref = {
            let slot = controller_slot.clone();
            move |scheme: adw::ColorScheme| {
                if let Some(c) = slot.borrow().as_ref().and_then(std::rc::Weak::upgrade) {
                    c.prefs.borrow_mut().set_color_scheme(scheme);
                    c.save_preferences();
                }
            }
        };
        let on_palette_pref = {
            let slot = controller_slot.clone();
            move |palette: ThemePalette| {
                if let Some(c) = slot.borrow().as_ref().and_then(std::rc::Weak::upgrade) {
                    c.prefs.borrow_mut().palette = palette_key(palette).to_owned();
                    c.save_preferences();
                }
            }
        };
        let library_appearance = appearance(
            backend,
            fallback,
            &theme,
            on_scheme_pref.clone(),
            on_palette_pref.clone(),
        );
        let library_about = about_button(&window);
        let library_prefs = gtk::Button::builder()
            .icon_name("preferences-system-symbolic")
            .tooltip_text("Preferences (Ctrl+,)")
            .build();
        library_prefs.set_widget_name("library-preferences");
        library_prefs.update_property(&[Property::Label("Preferences")]);

        let library = LibraryView::new();
        library.set_ignored_rules(ignored_rules.clone());
        library.set_sort(initial_prefs.resolved_sort());
        library.set_onboarding_dismissed(initial_prefs.onboarding_dismissed);
        library.attach_chrome_controls(
            &refresh,
            &library_prefs,
            &library_appearance,
            &library_about,
        );

        // Quiet minimal top window bar on wide screens (window controls only — all navigation,
        // filters, refresh, and settings live cleanly in the Left Navigation Rail).
        // On narrow screens (<= 760sp), reveals a sidebar drawer toggle + compact title.
        let library_header = adw::HeaderBar::new();
        library_header.add_css_class("gsa-quiet-header");
        let library_sidebar_toggle = gtk::ToggleButton::builder()
            .icon_name("sidebar-show-symbolic")
            .tooltip_text("Toggle library navigation sidebar")
            .visible(false)
            .build();
        library_sidebar_toggle.set_widget_name("library-sidebar-toggle");
        library_sidebar_toggle.update_property(&[Property::Label("Library navigation")]);
        library
            .split
            .bind_property("show-sidebar", &library_sidebar_toggle, "active")
            .bidirectional()
            .sync_create()
            .build();
        library_header.pack_start(&library_sidebar_toggle);
        let library_compact_title = adw::WindowTitle::new("GameSetupAdvisor", "");
        library_compact_title.set_visible(false);
        library_header.set_title_widget(Some(&library_compact_title));

        let library_attempt = AttemptView::new();
        library.prepend_status(&library_attempt.root);
        let library_toolbar = adw::ToolbarView::new();
        library_toolbar.add_top_bar(&library_header);
        library_toolbar.set_content(Some(&library.root));
        let library_bp_bin = adw::BreakpointBin::builder()
            .width_request(320)
            .height_request(200)
            .hexpand(true)
            .vexpand(true)
            .child(&library_toolbar)
            .build();
        let library_narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            760.0,
            adw::LengthUnit::Sp,
        ));
        library_narrow.add_setter(&library_sidebar_toggle, "visible", Some(&true.to_value()));
        library_narrow.add_setter(&library_compact_title, "visible", Some(&true.to_value()));
        library_bp_bin.add_breakpoint(library_narrow);
        let library_page = adw::NavigationPage::builder()
            .title("Library")
            .tag("library")
            .child(&library_bp_bin)
            .build();

        let history = history_view::HistoryView::with_service(&window, history_service);
        history.detach_controls();
        history.save.add_css_class("flat");
        history.open.add_css_class("flat");
        history.status.set_margin_top(4);
        history.status.set_margin_start(8);
        history.status.set_margin_end(8);

        let collection_details = gtk::Button::with_label("Collection details");
        collection_details.set_widget_name("collection-details");
        collection_details.add_css_class("flat");
        collection_details.set_tooltip_text(Some(
            "Inspect assessment status, guard diagnostics, and collection summary",
        ));
        collection_details.set_sensitive(false);

        let launch_game = gtk::Button::with_label("Launch Game");
        launch_game.set_widget_name("workspace-launch-game");
        launch_game.add_css_class("flat");
        launch_game.set_tooltip_text(Some("Launch this game via Steam"));
        launch_game.update_property(&[Property::Label("Launch Game")]);
        launch_game.set_sensitive(false);

        let open_folder = gtk::Button::with_label("Open Game Folder");
        open_folder.set_widget_name("workspace-open-folder");
        open_folder.add_css_class("flat");
        open_folder.set_tooltip_text(Some("Open this game's installation folder"));
        open_folder.update_property(&[Property::Label("Open Game Folder")]);
        open_folder.set_sensitive(false);

        let saved_overrides = gtk::Button::with_label("Saved per-game overrides…");
        saved_overrides.set_widget_name("workspace-saved-overrides");
        saved_overrides.add_css_class("flat");
        saved_overrides.set_tooltip_text(Some(
            "Inspect, toggle, or delete saved Global and per-game GSA launch profiles",
        ));

        let more_prefs_btn = gtk::Button::with_label("Preferences…");
        more_prefs_btn.set_widget_name("workspace-more-preferences");
        more_prefs_btn.add_css_class("flat");
        more_prefs_btn.set_tooltip_text(Some("Open Preferences (Ctrl+,)"));

        let more_shortcuts_btn = gtk::Button::with_label("Keyboard Shortcuts");
        more_shortcuts_btn.set_widget_name("workspace-more-shortcuts");
        more_shortcuts_btn.add_css_class("flat");
        more_shortcuts_btn.set_tooltip_text(Some("View keyboard shortcuts (Ctrl+?)"));

        let more_profile_active_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        more_profile_active_row.set_margin_start(6);
        more_profile_active_row.set_margin_end(6);
        more_profile_active_row.set_margin_top(2);
        more_profile_active_row.set_margin_bottom(2);
        let more_pa_lbl = label("Profile active", "body");
        more_pa_lbl.set_hexpand(true);
        more_pa_lbl.set_valign(gtk::Align::Center);
        let more_pa_switch = gtk::Switch::new();
        more_pa_switch.set_valign(gtk::Align::Center);
        more_pa_switch.set_widget_name("workspace-more-profile-active");
        more_pa_switch
            .update_property(&[Property::Label("Apply GSA launch profile for this game")]);
        more_profile_active_row.append(&more_pa_lbl);
        more_profile_active_row.append(&more_pa_switch);

        let more_profile_sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        let more_content = gtk::Box::new(gtk::Orientation::Vertical, 4);
        more_content.set_margin_top(8);
        more_content.set_margin_bottom(8);
        more_content.set_margin_start(8);
        more_content.set_margin_end(8);
        more_content.append(&more_profile_active_row);
        more_content.append(&more_profile_sep);
        more_content.append(&launch_game);
        more_content.append(&open_folder);
        more_content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        more_content.append(&import_log);
        more_content.append(&history.save);
        more_content.append(&history.open);
        more_content.append(&saved_overrides);
        more_content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        more_content.append(&collection_details);
        more_content.append(&more_prefs_btn);
        more_content.append(&more_shortcuts_btn);
        more_content.append(&history.status);

        let more_popover = gtk::Popover::new();
        more_popover.set_child(Some(&more_content));
        let more_menu = gtk::MenuButton::builder()
            .icon_name("view-more-horizontal-symbolic")
            .tooltip_text("More actions")
            .popover(&more_popover)
            .build();
        more_menu.update_property(&[Property::Label("More")]);
        more_menu.set_widget_name("workspace-more-menu");

        let workspace = gtk::Box::new(gtk::Orientation::Vertical, 0);
        workspace.set_hexpand(true);
        workspace.set_vexpand(true);

        let banners = gtk::Box::new(gtk::Orientation::Vertical, 0);
        banners.set_hexpand(true);

        let availability = adw::Banner::builder()
            .title("Installation unavailable — Choose Refresh library and select the installation again. Your earlier result, if shown, is unchanged.")
            .use_markup(false)
            .revealed(false)
            .build();
        banners.append(&availability);
        let mut attempt = AttemptView::new();
        attempt.set_quiet_on_clean_success(true);
        {
            let collection_details = collection_details.downgrade();
            attempt.use_details_button(move || {
                if let Some(button) = collection_details.upgrade() {
                    button.emit_clicked();
                }
            });
        }
        attempt.root.set_margin_start(16);
        attempt.root.set_margin_end(16);
        attempt.root.set_margin_top(10);
        banners.append(&attempt.root);
        let outcome = gtk::Box::new(gtk::Orientation::Vertical, 8);
        outcome.set_widget_name("report-summary");
        outcome.set_margin_start(16);
        outcome.set_margin_end(16);
        outcome.set_margin_top(6);
        outcome.set_visible(false);
        banners.append(&outcome);

        let banners_clamp = adw::Clamp::builder()
            .maximum_size(980)
            .tightening_threshold(780)
            .child(&banners)
            .build();
        let banners_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .propagate_natural_height(true)
            .min_content_height(0)
            .hexpand(true)
            .vexpand(false)
            .focusable(false)
            .child(&banners_clamp)
            .build();
        banners_scroll.set_widget_name("workspace-banners-scroll");
        let sync_banners = {
            let banners_scroll = banners_scroll.downgrade();
            let banners = banners.downgrade();
            let availability = availability.downgrade();
            let attempt_root = attempt.root.downgrade();
            let outcome = outcome.downgrade();
            move || {
                if let (Some(scroll), Some(banners), Some(avail), Some(att), Some(out)) = (
                    banners_scroll.upgrade(),
                    banners.upgrade(),
                    availability.upgrade(),
                    attempt_root.upgrade(),
                    outcome.upgrade(),
                ) {
                    sync_banners_state(&scroll, &banners, &avail, &att, &out);
                }
            }
        };
        sync_banners();
        {
            let sync = sync_banners.clone();
            availability.connect_revealed_notify(move |_| sync());
        }
        {
            let sync = sync_banners.clone();
            attempt.root.connect_visible_notify(move |_| sync());
        }
        outcome.connect_visible_notify(move |_| sync_banners());
        workspace.append(&banners_scroll);

        let settings = settings_view::SettingsView::new();
        settings.set_default_tweaks_filter(initial_prefs.resolved_tweaks_filter());
        settings.root.set_vexpand(true);
        workspace.append(&settings.root);
        let detail = detail_view::DetailView::new();

        // Option A Left Navigation Rail (holds back, cover/title, 4 tabs, gsa-run status,
        // always-live Profile active + Gamescope toggles, and Assess).
        let rail_back_slot = controller_slot.clone();
        let rail_assess_slot = controller_slot.clone();
        let rail_gs_slot = controller_slot.clone();
        let rail_active_slot = controller_slot.clone();
        let workspace_rail = workspace_rail::WorkspaceRail::new(
            &settings.stack,
            move || {
                if let Some(c) = rail_back_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                {
                    c.request_pop_page();
                }
            },
            move || {
                if let Some(c) = rail_assess_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                {
                    c.submit(false);
                }
            },
            move |gamescope_target| {
                if let Some(c) = rail_gs_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                {
                    c.refresh_global_profile_badge();
                    if let Some((target_key, was_wrapper_active)) = gamescope_target
                        && !c.session.borrow().library_visible()
                        && c.visible_page_tag().as_deref() == Some("workspace")
                        && c.session
                            .borrow()
                            .selected()
                            .is_some_and(|s| s.key == target_key)
                    {
                        c.settings.reload_active_tweaks_after_gamescope();
                        if was_wrapper_active
                            && !c.settings.has_unsaved_edits()
                            && !c.session.borrow().busy()
                            && !c.history.busy()
                            && c.batch.borrow().is_none()
                        {
                            c.submit_intent(SessionIntent::Assess);
                        }
                    }
                }
            },
            move |active_target| {
                if let Some(c) = rail_active_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                {
                    c.refresh_global_profile_badge();
                    if let Some(target_key) = active_target
                        && !c.session.borrow().library_visible()
                        && c.visible_page_tag().as_deref() == Some("workspace")
                        && c.session
                            .borrow()
                            .selected()
                            .is_some_and(|s| s.key == target_key)
                    {
                        c.settings.reload_active_tweaks();
                    }
                }
            },
        );
        workspace_rail
            .profile_active_row()
            .bind_property("visible", &more_profile_active_row, "visible")
            .sync_create()
            .build();
        workspace_rail
            .profile_active_row()
            .bind_property("visible", &more_profile_sep, "visible")
            .sync_create()
            .build();
        workspace_rail
            .profile_active_switch()
            .bind_property("active", &more_pa_switch, "active")
            .bidirectional()
            .sync_create()
            .build();
        workspace_rail
            .profile_active_switch()
            .bind_property("sensitive", &more_pa_switch, "sensitive")
            .sync_create()
            .build();
        {
            let pending_slot = controller_slot.clone();
            settings.set_on_pending_changed(move |count| {
                if let Some(c) = pending_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                {
                    c.workspace_rail.set_tweaks_staged_count(count);
                }
            });
        }
        {
            let saved_slot = controller_slot.clone();
            settings.set_on_profile_saved(move |target_key, launcher_state| {
                if let Some(c) = saved_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                {
                    c.refresh_global_profile_badge();
                    let is_current = target_key.as_deref().is_none_or(|k| {
                        !c.session.borrow().library_visible()
                            && c.visible_page_tag().as_deref() == Some("workspace")
                            && c.session.borrow().selected().is_some_and(|s| s.key == k)
                    });
                    if is_current && let Some(active) = launcher_state {
                        c.workspace_rail.set_wrapper_active(active);
                    }
                }
            });
        }
        let assess = workspace_rail.assess_btn.clone();
        assess.set_sensitive(false);

        let workspace_appearance =
            appearance(backend, fallback, &theme, on_scheme_pref, on_palette_pref);
        let workspace_about = about_button(&window);
        workspace_appearance.set_visible(false);
        workspace_about.set_visible(false);
        let workspace_about_slot = adw::Bin::builder().child(&workspace_about).build();

        let workspace_title = adw::WindowTitle::new("", "");
        workspace_title.set_visible(false);

        let view_switcher_bar = adw::ViewSwitcherBar::builder()
            .stack(&settings.stack)
            .reveal(false)
            .visible(false)
            .build();
        view_switcher_bar.set_widget_name("workspace-view-switcher-bar");

        // Quiet minimal top window header on wide screens (window controls only; no tabs or nav clutter).
        // On narrow screens (<= 760sp), the rail collapses and this header reveals compact Back + Title.
        let workspace_header = adw::HeaderBar::new();
        workspace_header.set_show_back_button(false);
        workspace_header.set_show_title(true);
        workspace_header.add_css_class("gsa-quiet-header");
        workspace_header.set_title_widget(Some(&workspace_title));
        workspace_header.pack_start(&back);
        workspace_header.pack_end(&workspace_about_slot);
        workspace_header.pack_end(&workspace_appearance);
        workspace_header.pack_end(&more_menu);

        let compact_assess = gtk::Button::with_label("Assess");
        compact_assess.add_css_class("suggested-action");
        assess
            .bind_property("label", &compact_assess, "label")
            .sync_create()
            .build();
        assess
            .bind_property("sensitive", &compact_assess, "sensitive")
            .sync_create()
            .build();
        assess
            .bind_property("tooltip-text", &compact_assess, "tooltip-text")
            .sync_create()
            .build();
        let assess_ref = assess.downgrade();
        compact_assess.connect_clicked(move |_| {
            if let Some(a) = assess_ref.upgrade() {
                a.emit_clicked();
            }
        });

        let compact_about = about_button(&window);
        compact_about.set_visible(false);

        let compact_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        compact_bar.set_halign(gtk::Align::Center);
        compact_bar.set_margin_top(6);
        compact_bar.set_margin_bottom(6);
        compact_bar.set_margin_start(12);
        compact_bar.set_margin_end(12);
        compact_bar.set_visible(false);
        compact_bar.append(&compact_assess);
        compact_bar.append(&compact_about);

        let workspace_split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        workspace_split.set_hexpand(true);
        workspace_split.set_vexpand(true);
        workspace_split.append(&workspace_rail.root);
        workspace_split.append(&workspace);

        let workspace_toolbar = adw::ToolbarView::new();
        workspace_toolbar.add_top_bar(&workspace_header);
        workspace_toolbar.add_bottom_bar(&compact_bar);
        workspace_toolbar.add_bottom_bar(&view_switcher_bar);
        workspace_toolbar.set_content(Some(&workspace_split));
        let workspace_page = adw::NavigationPage::builder()
            .title("Workspace")
            .tag("workspace")
            .child(&workspace_toolbar)
            .build();

        let add_narrow_rail_setters = |bp: &adw::Breakpoint| {
            bp.add_setter(&workspace_rail.root, "visible", Some(&false.to_value()));
            bp.add_setter(&workspace_about_slot, "visible", Some(&false.to_value()));
            bp.add_setter(&back, "visible", Some(&true.to_value()));
            bp.add_setter(&workspace_title, "visible", Some(&true.to_value()));
            bp.add_setter(&compact_bar, "visible", Some(&true.to_value()));
            bp.add_setter(&view_switcher_bar, "visible", Some(&true.to_value()));
            bp.add_setter(&view_switcher_bar, "reveal", Some(&true.to_value()));
            bp.add_setter(
                &settings.diag_stack_page,
                "title",
                Some(&"Diagnostics".to_value()),
            );
        };
        let narrow_tabs = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            760.0,
            adw::LengthUnit::Sp,
        ));
        add_narrow_rail_setters(&narrow_tabs);
        let compact = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            680.0,
            adw::LengthUnit::Sp,
        ));
        add_narrow_rail_setters(&compact);
        compact.add_setter(
            &attempt.actions,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        compact.add_setter(
            &library_attempt.actions,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        let narrow_header = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            560.0,
            adw::LengthUnit::Sp,
        ));
        add_narrow_rail_setters(&narrow_header);
        narrow_header.add_setter(&workspace_about_slot, "visible", Some(&false.to_value()));
        narrow_header.add_setter(
            &attempt.actions,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        narrow_header.add_setter(
            &library_attempt.actions,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        let wide_tweaks_bp = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MinWidth,
            1160.0,
            adw::LengthUnit::Sp,
        ));
        window.add_breakpoint(narrow_tabs);
        window.add_breakpoint(compact);
        window.add_breakpoint(narrow_header);
        window.add_breakpoint(wide_tweaks_bp.clone());
        {
            let wide_slot = controller_slot.clone();
            window.connect_current_breakpoint_notify(move |win| {
                let is_wide = win.current_breakpoint().as_ref() == Some(&wide_tweaks_bp);
                let slot = wide_slot.clone();
                glib::idle_add_local_once(move || {
                    if let Some(c) = slot.borrow().as_ref().and_then(std::rc::Weak::upgrade) {
                        c.settings.set_wide_tweaks(is_wide);
                    }
                });
            });
        }

        let nav = adw::NavigationView::new();
        nav.set_pop_on_escape(false);
        nav.add(&library_page);

        let gp_back_slot = controller_slot.clone();
        let gp_detail_slot = controller_slot.clone();
        let gp_saved_slot = controller_slot.clone();
        let gp_titles_slot = controller_slot.clone();
        let gp_assess_slot = controller_slot.clone();
        let global_profile = global_profile_view::GlobalProfilePage::new(
            move || {
                if let Some(c) = gp_back_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                {
                    c.request_pop_page();
                }
            },
            move |content| {
                if let Some(c) = gp_detail_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                {
                    c.show_detail(content);
                }
            },
            move |_| {
                if let Some(c) = gp_saved_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                {
                    c.refresh_global_profile_badge();
                    if !c.settings.has_unsaved_edits() {
                        c.rendered.borrow_mut().take();
                    }
                }
            },
            move || {
                gp_titles_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                    .map(|c| c.discovered_titles_map())
                    .unwrap_or_default()
            },
            move || {
                if let Some(c) = gp_assess_slot
                    .borrow()
                    .as_ref()
                    .and_then(std::rc::Weak::upgrade)
                {
                    c.request_pop_page_then(|ctrl| ctrl.start_batch());
                }
            },
        );
        nav.add(&global_profile.page);
        nav.add(&workspace_page);

        let toast_overlay = adw::ToastOverlay::new();
        toast_overlay.set_child(Some(&nav));
        window.set_content(Some(&toast_overlay));

        let controller = Rc::new(Self {
            window,
            nav,
            global_profile,
            workspace_page,
            workspace_rail,
            workspace_title,
            back: back.clone(),
            library,
            banners,
            banners_scroll,
            availability,
            outcome,
            settings,
            detail,
            history,
            assess,
            compact_assess,
            launch_game,
            open_folder,
            more_menu,
            more_popover,
            import_log,
            collection_details,
            refresh,
            attempt,
            library_attempt,
            rendered: RefCell::new(None),
            summary: RefCell::new(String::new()),
            selected_item: RefCell::new(None),
            service: RefCell::new(service),
            session: RefCell::new(WorkspaceSession::default()),
            batch: RefCell::new(None),
            theme,
            prefs: RefCell::new(initial_prefs),
            prefs_path,
            prefs_save_in_flight: Cell::new(false),
            prefs_save_dirty: Cell::new(false),
            prefs_save_seq: Cell::new(0),
            prefs_save_lock: std::sync::Arc::new(std::sync::Mutex::new(0)),
            ignored_rules: ignored_rules.clone(),
            ignored_rules_path,
            ignored_save_in_flight: Cell::new(false),
            ignored_save_dirty: Cell::new(false),
            ignored_save_seq: Cell::new(0),
            ignored_save_lock: std::sync::Arc::new(std::sync::Mutex::new(0)),
            prefs_dialog: RefCell::new(None),
            shortcuts_dialog: RefCell::new(None),
            source: RefCell::new(None),
            quit_dialog: RefCell::new(None),
            discard_dialog: RefCell::new(None),
            force_close: Cell::new(false),
            popping_workspace: Cell::new(false),
            pending_workspace_push: Cell::new(false),
            pending_after_restart: RefCell::new(None),
            service_generation: Cell::new(0),
            badge_refresh_seq: Cell::new(0),
            recs_refresh_seq: Cell::new(0),
        });
        controller_slot.replace(Some(Rc::downgrade(&controller)));
        {
            let weak_ignored = Rc::downgrade(&controller);
            controller
                .settings
                .set_ignored_rules(ignored_rules.clone(), move || {
                    if let Some(c) = weak_ignored.upgrade() {
                        c.on_ignored_rules_changed();
                    }
                });
            let weak_ignored_g = Rc::downgrade(&controller);
            controller
                .global_profile
                .set_ignored_rules(ignored_rules, move || {
                    if let Some(c) = weak_ignored_g.upgrade() {
                        c.on_ignored_rules_changed();
                    }
                });
        }
        controller.refresh_global_profile_badge();
        let weak = Rc::downgrade(&controller);
        library_prefs.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.show_preferences();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.library.connect_sort_changed(move |sort| {
            if let Some(c) = weak.upgrade() {
                c.prefs.borrow_mut().library_sort = sort.key().to_owned();
                c.save_preferences();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.library.connect_onboarding_dismissed(move || {
            if let Some(c) = weak.upgrade() {
                c.prefs.borrow_mut().onboarding_dismissed = true;
                c.save_preferences();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.library.global_profile.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.open_global_profile(global_profile_view::GlobalProfileTab::Tweaks);
            }
        });
        let weak = Rc::downgrade(&controller);
        controller
            .library
            .global_gamescope
            .connect_clicked(move |_| {
                if let Some(c) = weak.upgrade() {
                    c.open_global_profile(global_profile_view::GlobalProfileTab::Gamescope);
                }
            });
        let weak = Rc::downgrade(&controller);
        controller
            .library
            .steam_bulk_setup
            .connect_clicked(move |_| {
                if let Some(c) = weak.upgrade() {
                    let titles = c.discovered_titles_map();
                    let executor_for_load = c
                        .service
                        .borrow()
                        .as_ref()
                        .map(|svc| svc.steam_bulk_executor());
                    let executor_for_apply = executor_for_load.clone();
                    let owner = Rc::downgrade(&c);
                    launcher_actions::present_steam_bulk_dialog(
                        &c.window,
                        Some(c.library.root.upcast_ref()),
                        Some(c.library.steam_bulk_setup.upcast_ref()),
                        move || {
                            let candidates = executor_for_load
                                .as_ref()
                                .map(SteamBulkExecutor::candidates)
                                .unwrap_or_default();
                            launcher_actions::collect_steam_bulk_state(candidates, &titles)
                        },
                        move |keys| {
                            let executor = executor_for_apply
                                .as_ref()
                                .ok_or_else(|| "Workspace service is unavailable.".to_owned())?;
                            executor.enable_bulk(&keys)
                        },
                        move || {
                            if let Some(c) = owner.upgrade() {
                                c.refresh_global_profile_badge();
                            }
                        },
                    );
                }
            });
        let weak = Rc::downgrade(&controller);
        saved_overrides.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.more_popover.popdown();
                let current = c.session.borrow().selected().cloned();
                let titles = c.discovered_titles_map();
                let owner = Rc::downgrade(&c);
                apply_profile_dialog::present_manager_with_titles(
                    &c.window,
                    current.as_ref().map(|i| i.key.as_str()),
                    current.as_ref().map(|i| i.title.as_str()),
                    titles,
                    move || {
                        if let Some(c) = owner.upgrade() {
                            c.settings.reload_active_tweaks();
                            c.refresh_global_profile_badge();
                        }
                    },
                );
            }
        });
        let weak = Rc::downgrade(&controller);
        more_prefs_btn.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.more_popover.popdown();
                c.show_preferences();
            }
        });
        let weak = Rc::downgrade(&controller);
        more_shortcuts_btn.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.more_popover.popdown();
                c.show_shortcuts();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.library.assess_all.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.start_batch();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.library.assess_stop.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.stop_batch();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.library.history.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.history.open_all();
            }
        });
        let lib_app = library_appearance.downgrade();
        let lib_abt = library_about.downgrade();
        let ws_app = workspace_appearance.downgrade();
        let ws_abt = workspace_about.downgrade();
        let cmp_abt = compact_about.downgrade();
        controller.nav.connect_visible_page_notify(move |nav| {
            let tag = nav.visible_page().and_then(|page| page.tag());
            let on_library = tag.as_deref().is_none_or(|t| t == "library");
            let on_workspace = tag.as_deref() == Some("workspace");
            if let Some(w) = lib_app.upgrade() {
                w.set_visible(on_library);
            }
            if let Some(w) = lib_abt.upgrade() {
                w.set_visible(on_library);
            }
            if let Some(w) = ws_app.upgrade() {
                w.set_visible(on_workspace);
            }
            if let Some(w) = ws_abt.upgrade() {
                w.set_visible(on_workspace);
            }
            if let Some(w) = cmp_abt.upgrade() {
                w.set_visible(on_workspace);
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.history.connect_changed(move || {
            if let Some(c) = weak.upgrade() {
                c.sensitivity();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.history.connect_library(move |result| {
            if let Some(c) = weak.upgrade() {
                c.library.set_saved(result);
                c.render_library();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.library.connect_intent(move |intent| {
            if let Some(c) = weak.upgrade() {
                let activate = matches!(intent, SessionIntent::Activate(_));
                if activate {
                    c.remember_reading();
                }
                c.session.borrow_mut().intent(intent);
                if activate {
                    let installation = c.session.borrow().selected().cloned();
                    if let Some(installation) = installation {
                        c.prepare(installation);
                    }
                }
            }
        });
        for view in [&controller.attempt, &controller.library_attempt] {
            let weak = Rc::downgrade(&controller);
            view.connect_intent(move |intent| {
                if let Some(c) = weak.upgrade() {
                    c.remember_reading();
                    c.session.borrow_mut().intent(intent);
                    c.render_workspace();
                    c.render_attempts();
                    c.sensitivity();
                    c.push_workspace();
                }
            });
        }
        let weak = Rc::downgrade(&controller);
        controller
            .library
            .global_recs_review
            .connect_clicked(move |_| {
                if let Some(c) = weak.upgrade() {
                    c.open_global_profile(global_profile_view::GlobalProfileTab::Tweaks);
                }
            });
        let weak = Rc::downgrade(&controller);
        controller.launch_game.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.more_popover.popdown();
                c.launch_selected_game();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.open_folder.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.more_popover.popdown();
                c.open_selected_game_folder();
            }
        });
        controller.window.connect_default_width_notify({
            let weak = Rc::downgrade(&controller);
            move |w| {
                if let Some(c) = weak.upgrade() {
                    c.settings.set_wide_tweaks(w.width() >= 1160);
                }
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.import_log.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.more_popover.popdown();
                c.choose_log();
            }
        });
        let weak_popover = controller.more_popover.downgrade();
        controller.history.open.connect_clicked(move |_| {
            if let Some(popover) = weak_popover.upgrade() {
                popover.popdown();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.collection_details.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.more_popover.popdown();
                c.show_collection_details();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.refresh.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.submit(true);
            }
        });
        let weak = Rc::downgrade(&controller);
        back.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.request_pop_page();
            }
        });
        let escape_ctrl = gtk::EventControllerKey::new();
        escape_ctrl.set_propagation_phase(gtk::PropagationPhase::Bubble);
        let weak = Rc::downgrade(&controller);
        escape_ctrl.connect_key_pressed(move |_, key, _, state| {
            let no_mods = !state.intersects(
                gtk::gdk::ModifierType::CONTROL_MASK
                    | gtk::gdk::ModifierType::ALT_MASK
                    | gtk::gdk::ModifierType::SUPER_MASK,
            );
            if key == gtk::gdk::Key::Escape
                && no_mods
                && let Some(c) = weak.upgrade()
                && c.nav.navigation_stack().n_items() > 1
            {
                c.request_pop_page();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        controller.nav.add_controller(escape_ctrl);
        // Prevent double-clicking on an AdwDialog's dimmed backdrop (which libadwaita
        // wraps in a GtkWindowHandle with CSS name `dimming`) from maximizing the main window,
        // and allow single-clicking outside read-only informational dialogs to dismiss them.
        // Because modal AdwDialogs hold a GTK grab, capture controllers must be attached to
        // the AdwDialog itself rather than the ancestor ApplicationWindow.
        const BACKDROP_GUARD_NAME: &str = "gsa-backdrop-dblclick-guard";
        controller.window.connect_visible_dialog_notify(|win| {
            let Some(dlg) = win.visible_dialog() else {
                return;
            };
            let controllers = dlg.observe_controllers();
            let already_guarded = (0..controllers.n_items()).any(|i| {
                controllers
                    .item(i)
                    .and_then(|o| o.downcast::<gtk::EventController>().ok())
                    .is_some_and(|c| c.name().as_deref() == Some(BACKDROP_GUARD_NAME))
            });
            if already_guarded {
                return;
            }
            let informational = matches!(
                dlg.widget_name().as_str(),
                "detail-view-dialog"
                    | "library-coverage-dialog"
                    | "collection-details-dialog"
                    | "keyboard-shortcuts-dialog"
            ) || dlg.is::<adw::AboutDialog>();
            let guard = gtk::GestureClick::new();
            guard.set_name(Some(BACKDROP_GUARD_NAME));
            guard.set_button(gtk::gdk::BUTTON_PRIMARY);
            guard.set_propagation_phase(gtk::PropagationPhase::Capture);
            let press_pos: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
            let is_dimming = |d: &adw::Dialog, x: f64, y: f64| {
                d.pick(x, y, gtk::PickFlags::DEFAULT).is_some_and(|picked| {
                    picked.is::<gtk::WindowHandle>() && picked.css_name() == "dimming"
                })
            };
            {
                let dlg_w = dlg.downgrade();
                let press_pos = press_pos.clone();
                guard.connect_pressed(move |gesture, n_press, x, y| {
                    let Some(d) = dlg_w.upgrade() else {
                        press_pos.set(None);
                        return;
                    };
                    if is_dimming(&d, x, y) {
                        if n_press >= 2 {
                            press_pos.set(None);
                            gesture.set_state(gtk::EventSequenceState::Claimed);
                        } else if informational && n_press == 1 {
                            press_pos.set(Some((x, y)));
                        } else {
                            press_pos.set(None);
                        }
                    } else {
                        press_pos.set(None);
                    }
                });
            }
            if informational {
                let dlg_w = dlg.downgrade();
                guard.connect_released(move |gesture, n_press, x, y| {
                    let Some((px, py)) = press_pos.take() else {
                        return;
                    };
                    if n_press == 1
                        && (x - px).hypot(y - py) <= 6.0
                        && let Some(d) = dlg_w.upgrade()
                        && d.can_close()
                        && is_dimming(&d, x, y)
                    {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        d.close();
                    }
                });
            }
            dlg.add_controller(guard);
        });
        let weak = Rc::downgrade(&controller);
        controller.workspace_page.connect_hiding(move |_| {
            if let Some(c) = weak.upgrade() {
                c.popping_workspace.set(true);
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.workspace_page.connect_showing(move |_| {
            if let Some(c) = weak.upgrade() {
                c.popping_workspace.set(false);
                c.pending_workspace_push.set(false);
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.workspace_page.connect_shown(move |_| {
            if let Some(c) = weak.upgrade() {
                c.focus_workspace();
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.nav.connect_popped(move |_, popped| {
            if popped.tag().as_deref() == Some("workspace")
                && let Some(c) = weak.upgrade()
            {
                c.popping_workspace.set(false);
                if c.pending_workspace_push.take() {
                    c.push_workspace();
                    c.focus_workspace();
                    return;
                }
                c.remember_reading();
                c.settings.clear_online_active();
                c.session.borrow_mut().intent(SessionIntent::Library);
                c.render_attempts();
                let anchor = c.session.borrow().library_anchor();
                c.library.restore(&anchor);
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.window.connect_close_request(move |_| {
            weak.upgrade()
                .map_or(glib::Propagation::Proceed, |c| c.request_close())
        });
        let quit = gtk::gio::SimpleAction::new("quit", None);
        let weak = Rc::downgrade(&controller);
        quit.connect_activate(move |_, _| {
            if let Some(c) = weak.upgrade() {
                c.window.close();
            }
        });
        app.add_action(&quit);
        app.set_accels_for_action("app.quit", &["<Control>q"]);

        let focus_search = gtk::gio::SimpleAction::new("focus-search", None);
        let weak = Rc::downgrade(&controller);
        focus_search.connect_activate(move |_, _| {
            if let Some(c) = weak.upgrade() {
                c.shortcut_focus_search();
            }
        });
        app.add_action(&focus_search);
        app.set_accels_for_action("app.focus-search", &["<Control>f"]);

        let refresh_or_assess = gtk::gio::SimpleAction::new("refresh-or-assess", None);
        let weak = Rc::downgrade(&controller);
        refresh_or_assess.connect_activate(move |_, _| {
            if let Some(c) = weak.upgrade() {
                c.shortcut_refresh_or_assess();
            }
        });
        app.add_action(&refresh_or_assess);
        app.set_accels_for_action("app.refresh-or-assess", &["<Control>r", "F5"]);

        let nav_back = gtk::gio::SimpleAction::new("nav-back", None);
        let weak = Rc::downgrade(&controller);
        nav_back.connect_activate(move |_, _| {
            if let Some(c) = weak.upgrade()
                && !c.has_modal_dialog()
                && c.nav.navigation_stack().n_items() > 1
            {
                c.request_pop_page();
            }
        });
        app.add_action(&nav_back);
        app.set_accels_for_action("app.nav-back", &["<Alt>Left"]);

        let save_or_apply = gtk::gio::SimpleAction::new("save-or-apply", None);
        let weak = Rc::downgrade(&controller);
        save_or_apply.connect_activate(move |_, _| {
            if let Some(c) = weak.upgrade() {
                c.shortcut_save_or_apply();
            }
        });
        app.add_action(&save_or_apply);
        app.set_accels_for_action("app.save-or-apply", &["<Control>s"]);

        let open_prefs = gtk::gio::SimpleAction::new("preferences", None);
        let weak = Rc::downgrade(&controller);
        open_prefs.connect_activate(move |_, _| {
            if let Some(c) = weak.upgrade() {
                c.show_preferences();
            }
        });
        app.add_action(&open_prefs);
        app.set_accels_for_action("app.preferences", &["<Control>comma"]);

        let open_shortcuts = gtk::gio::SimpleAction::new("shortcuts", None);
        let weak = Rc::downgrade(&controller);
        open_shortcuts.connect_activate(move |_, _| {
            if let Some(c) = weak.upgrade() {
                c.show_shortcuts();
            }
        });
        app.add_action(&open_shortcuts);
        app.set_accels_for_action(
            "app.shortcuts",
            &["<Control>question", "<Control><Shift>slash"],
        );

        for (idx, accel) in [
            (1u8, "<Control>1"),
            (2u8, "<Control>2"),
            (3u8, "<Control>3"),
            (4u8, "<Control>4"),
        ] {
            let act_name = format!("tab-{idx}");
            let tab_action = gtk::gio::SimpleAction::new(&act_name, None);
            let weak = Rc::downgrade(&controller);
            tab_action.connect_activate(move |_, _| {
                if let Some(c) = weak.upgrade() {
                    c.shortcut_switch_tab(idx);
                }
            });
            app.add_action(&tab_action);
            let detailed = format!("app.{act_name}");
            app.set_accels_for_action(&detailed, &[accel]);
        }

        controller.attach_service_streams();
        controller.window.present();
        controller.submit(true);
        controller
    }
    fn remove_source(&self) {
        if let Some(source) = self.source.take() {
            source.remove();
        }
    }
    fn has_any_unsaved_edits(&self) -> bool {
        self.settings.has_unsaved_edits() || self.global_profile.tweaks.pending_bar.get_visible()
    }
    fn discard_all_unsaved_edits(&self) {
        self.settings.discard_unsaved_edits();
        settings_view::discard_pending_bar(&self.global_profile.tweaks.pending_bar);
    }
    fn request_pop_page(self: &Rc<Self>) {
        self.request_pop_page_then(|_| {});
    }
    fn request_pop_page_then(self: &Rc<Self>, after_pop: impl Fn(&Rc<Self>) + 'static) {
        let tag = self
            .nav
            .visible_page()
            .and_then(|page| page.tag())
            .map(|t| t.to_string());
        let has_unsaved = match tag.as_deref() {
            Some("workspace") => self.settings.has_unsaved_edits(),
            Some("global-profile") => self.global_profile.tweaks.pending_bar.get_visible(),
            _ => false,
        };
        if !has_unsaved {
            if self.nav.navigation_stack().n_items() > 1 {
                self.nav.pop();
            }
            after_pop(self);
            return;
        }
        if self.discard_dialog.borrow().is_some() || self.quit_dialog.borrow().is_some() {
            return;
        }
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window).map(|w| w.downgrade());
        let dialog = adw::AlertDialog::builder()
            .heading("Discard unsaved changes?")
            .body(
                "You have unsaved staged Tweaks or Gamescope edits. Going back will discard them.",
            )
            .build();
        dialog.add_responses(&[("keep", "Keep editing"), ("discard", "Discard & Leave")]);
        dialog.set_default_response(Some("keep"));
        dialog.set_close_response("keep");
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        let weak = Rc::downgrade(self);
        let tag_for_discard = tag;
        dialog.connect_response(Some("discard"), move |_, _| {
            if let Some(c) = weak.upgrade() {
                match tag_for_discard.as_deref() {
                    Some("workspace") => c.settings.discard_unsaved_edits(),
                    Some("global-profile") => {
                        settings_view::discard_pending_bar(&c.global_profile.tweaks.pending_bar);
                    }
                    _ => {}
                }
                if c.nav.navigation_stack().n_items() > 1 {
                    c.nav.pop();
                }
                after_pop(&c);
            }
        });
        let weak = Rc::downgrade(self);
        dialog.connect_closed(move |_| {
            if let Some(c) = weak.upgrade() {
                c.discard_dialog.take();
                if let Some(focus) = focus.as_ref().and_then(glib::WeakRef::upgrade)
                    && focus.is_visible()
                    && focus.is_sensitive()
                    && focus.is_ancestor(&c.window)
                {
                    focus.grab_focus();
                }
            }
        });
        self.discard_dialog.replace(Some(dialog.clone()));
        dialog.present(Some(&self.window));
    }
    fn request_close(self: &Rc<Self>) -> glib::Propagation {
        if self.force_close.get() {
            self.remove_source();
            return glib::Propagation::Proceed;
        }
        if self.quit_dialog.borrow().is_some() || self.discard_dialog.borrow().is_some() {
            // Repeated close/Ctrl+Q cannot stack confirmations or bypass the first.
            return glib::Propagation::Stop;
        }
        let active = self.session.borrow().active().cloned();
        let has_unsaved = self.has_any_unsaved_edits();
        if active.is_none() && !has_unsaved {
            self.remove_source();
            return glib::Propagation::Proceed;
        }
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window).map(|w| w.downgrade());
        if let Some(active) = active {
            let dialog =
                attempt_view::quit_confirmation(matches!(active, JobRequest::Discover { .. }));
            let weak = Rc::downgrade(self);
            dialog.connect_response(None, move |_, response| {
                if response == "quit"
                    && let Some(c) = weak.upgrade()
                {
                    c.remove_source();
                    c.force_close.set(true);
                    if let Some(svc) = c.service.borrow().as_ref() {
                        svc.cancel_active();
                    }
                    let c_close = c.clone();
                    glib::idle_add_local_once(move || {
                        c_close.window.close();
                    });
                }
                // Safe dismissal deliberately leaves service, guard and receiver intact.
            });
            let weak = Rc::downgrade(self);
            dialog.connect_closed(move |_| {
                if let Some(c) = weak.upgrade() {
                    c.quit_dialog.take();
                    if let Some(focus) = focus.as_ref().and_then(glib::WeakRef::upgrade)
                        && focus.is_visible()
                        && focus.is_sensitive()
                        && focus.is_ancestor(&c.window)
                    {
                        focus.grab_focus();
                    }
                }
            });
            self.quit_dialog.replace(Some(dialog.clone()));
            dialog.present(Some(&self.window));
            return glib::Propagation::Stop;
        }
        let dialog = adw::AlertDialog::builder()
            .heading("Discard unsaved changes?")
            .body("You have unsaved staged Tweaks or Gamescope edits. Closing the window will discard them.")
            .build();
        dialog.add_responses(&[("keep", "Keep editing"), ("discard", "Discard & Quit")]);
        dialog.set_default_response(Some("keep"));
        dialog.set_close_response("keep");
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        let weak = Rc::downgrade(self);
        dialog.connect_response(Some("discard"), move |_, _| {
            if let Some(c) = weak.upgrade() {
                c.discard_all_unsaved_edits();
                c.force_close.set(true);
                c.remove_source();
                let c_close = c.clone();
                glib::idle_add_local_once(move || {
                    c_close.window.close();
                });
            }
        });
        let weak = Rc::downgrade(self);
        dialog.connect_closed(move |_| {
            if let Some(c) = weak.upgrade() {
                c.quit_dialog.take();
                if let Some(focus) = focus.as_ref().and_then(glib::WeakRef::upgrade)
                    && focus.is_visible()
                    && focus.is_sensitive()
                    && focus.is_ancestor(&c.window)
                {
                    focus.grab_focus();
                }
            }
        });
        self.quit_dialog.replace(Some(dialog.clone()));
        dialog.present(Some(&self.window));
        glib::Propagation::Stop
    }
    fn page_in_stack(&self, tag: &str) -> bool {
        let stack = self.nav.navigation_stack();
        (0..stack.n_items()).any(|idx| {
            stack
                .item(idx)
                .and_then(|obj| obj.downcast::<adw::NavigationPage>().ok())
                .is_some_and(|page| page.tag().as_deref() == Some(tag))
        })
    }
    fn push_workspace(&self) {
        let on_workspace = self
            .nav
            .visible_page()
            .and_then(|page| page.tag())
            .as_deref()
            == Some("workspace");
        if self.popping_workspace.get() || (!on_workspace && self.page_in_stack("workspace")) {
            self.pending_workspace_push.set(true);
            return;
        }
        self.pending_workspace_push.set(false);
        if !on_workspace {
            self.nav.push_by_tag("workspace");
        }
    }
    fn focus_workspace(&self) {
        if self.assess.is_sensitive()
            && self.assess.is_visible()
            && self.workspace_rail.root.is_visible()
        {
            self.assess.grab_focus();
        } else if self.compact_assess.is_sensitive() && self.compact_assess.is_mapped() {
            self.compact_assess.grab_focus();
        } else if !self.history.focus_open() {
            if self.workspace_rail.root.is_visible() {
                self.workspace_rail.back_btn.grab_focus();
            } else {
                self.back.grab_focus();
            }
        }
    }
    fn prepare(self: &Rc<Self>, installation: InstallationView) {
        self.workspace_title.set_title(&installation.title);
        self.workspace_title.set_subtitle(&installation.subtitle());
        self.workspace_page.set_title(&installation.title);
        self.render_workspace();
        self.render_attempts();
        self.sensitivity();
        let already_workspace = self
            .nav
            .visible_page()
            .and_then(|page| page.tag())
            .as_deref()
            == Some("workspace")
            && !self.popping_workspace.get();
        self.push_workspace();
        if already_workspace {
            self.focus_workspace();
        }
    }
    fn sync_banners(&self) {
        sync_banners_state(
            &self.banners_scroll,
            &self.banners,
            &self.availability,
            &self.attempt.root,
            &self.outcome,
        );
    }
    fn sensitivity(&self) {
        let (busy, can_assess, can_assess_any, retry, selected, unavailable) = {
            let session = self.session.borrow();
            let selected = session.selected().cloned();
            let unavailable = selected
                .as_ref()
                .is_some_and(|row| !session.available(&row.key));
            (
                session.busy(),
                session.can_assess(),
                session.can_assess_any(),
                session.retryable(),
                selected,
                unavailable,
            )
        };
        let batch_active = self.batch.borrow().is_some();
        self.history.set_collection_busy(busy || batch_active);
        let idle = !busy && !self.history.busy() && !batch_active;
        let is_steam = selected.as_ref().is_some_and(|s| s.launcher == "Steam");
        let steam_app_id = selected.as_ref().and_then(InstallationView::steam_app_id);
        let has_folder = selected.as_ref().is_some_and(|inst| {
            self.service
                .borrow()
                .as_ref()
                .and_then(|svc| svc.lookup_entry(&inst.key))
                .is_some_and(|entry| !entry.install_dir.trim().is_empty())
        });
        self.assess.set_sensitive(idle && can_assess);
        self.launch_game.set_visible(steam_app_id.is_some());
        self.launch_game.set_sensitive(steam_app_id.is_some());
        self.open_folder.set_sensitive(has_folder);
        self.import_log.set_visible(is_steam);
        self.import_log
            .set_sensitive(idle && can_assess && is_steam);
        self.more_menu.set_sensitive(selected.is_some());
        self.collection_details.set_sensitive(selected.is_some());
        self.assess
            .set_label(if retry { "Retry" } else { "Assess" });
        if let Some(installation) = selected.as_ref() {
            let description = if retry {
                installation.retry_description()
            } else {
                installation.assess_description()
            };
            self.assess
                .update_property(&[Property::Description(&description)]);
            self.compact_assess
                .update_property(&[Property::Description(&description)]);
        }
        self.refresh.set_sensitive(idle);
        self.library
            .assess_all
            .set_sensitive(idle && can_assess_any);
        self.library.history.set_sensitive(idle);
        self.availability.set_revealed(unavailable);
        self.sync_banners();
    }
    fn render_library(&self) {
        // GTK may synchronously emit focus signals while rows are reconciled.
        // Never hold the reducer's RefCell borrow across widget mutations.
        let snapshot = {
            let session = self.session.borrow();
            self.library.snapshot_from_session(&session)
        };
        self.library.render_snapshot(&snapshot);
    }
    fn submit(self: &Rc<Self>, discover: bool) {
        let retry = self.session.borrow().retryable();
        self.submit_intent(if discover {
            SessionIntent::Refresh
        } else if retry {
            SessionIntent::Retry
        } else {
            SessionIntent::Assess
        });
    }
    fn choose_log(self: &Rc<Self>) {
        let Some(selected) = self.session.borrow().selected().cloned() else {
            return;
        };
        let key = selected.key.clone();
        let app_id = session_log_dialog::steam_app_id_from_key(&key).map(str::to_owned);
        let weak = Rc::downgrade(self);
        session_log_dialog::present(
            &self.window,
            &selected.title,
            app_id.as_deref(),
            move |path| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                if c.session.borrow().busy()
                    || c.history.busy()
                    || c.batch.borrow().is_some()
                    || c.session.borrow().selected().is_none_or(|s| s.key != key)
                {
                    return;
                }
                c.submit_intent(SessionIntent::ImportLog(path));
            },
        );
    }
    fn show_collection_details(&self) {
        let details = self.attempt.collection_details(&self.session.borrow());
        let dialog = adw::Dialog::builder()
            .title("Collection details")
            .content_width(600)
            .content_height(620)
            .width_request(300)
            .height_request(360)
            .build();
        dialog.set_widget_name("collection-details-dialog");

        let header = adw::HeaderBar::new();
        header.set_show_end_title_buttons(false);
        header.set_show_start_title_buttons(false);
        let close = gtk::Button::with_label("Close");
        close.set_widget_name("close-collection-details");
        header.pack_end(&close);

        let body = column();
        let overview = gtk::Box::new(gtk::Orientation::Vertical, 6);
        overview.add_css_class("card");
        overview.add_css_class("gsa-overview");
        overview.append(&heading(&details.status, "title-4", 2));
        if let Some(inst) = &details.installation_label {
            overview.append(&label(inst, "metadata"));
        }
        if let Some(meta) = &details.attempt_metadata {
            overview.append(&label(meta, "metadata"));
        }
        if let Some(guard) = &details.guard {
            overview.append(&label(guard, "metadata"));
        }
        body.append(&overview);

        if details.consistent == Some(false) {
            let notice = gtk::Box::new(gtk::Orientation::Vertical, 4);
            notice.add_css_class("card");
            notice.add_css_class("gsa-notice-card");
            notice.append(&label(
                "The returned assessment and guard statuses are inconsistent. This attempt is not a finalized result.",
                "body",
            ));
            body.append(&notice);
        }

        let text_card = gtk::Box::new(gtk::Orientation::Vertical, 8);
        text_card.add_css_class("card");
        text_card.add_css_class("gsa-overview");
        detail_view::append_text(&text_card, &details.formatted_text(), "assessment");
        body.append(&text_card);

        let weak_dialog = dialog.downgrade();
        close.connect_clicked(move |_| {
            if let Some(d) = weak_dialog.upgrade() {
                d.close();
            }
        });

        let shell = adw::ToolbarView::new();
        shell.add_top_bar(&header);
        shell.set_content(Some(&scroll(&body)));

        let toast_overlay = adw::ToastOverlay::new();
        toast_overlay.set_child(Some(&shell));
        dialog.set_child(Some(&toast_overlay));
        dialog.present(Some(&self.window));
    }
    fn submit_intent(self: &Rc<Self>, mut intent: SessionIntent) {
        if self.history.busy() || self.batch.borrow().is_some() {
            return;
        }
        self.remember_reading();
        // Spawn/disconnection recovery is explicit, never an automatic retry.
        // If a disconnected service is being respawned on a user-initiated Assess/Recheck,
        // first run a discovery on the fresh worker so its `available` and `lookup_slot`
        // tables are populated, then automatically follow up with the requested intent.
        if self.service.borrow().is_none() {
            self.service.replace(WorkspaceService::spawn().ok());
            self.attach_service_streams();
            if self.service.borrow().is_some() && !matches!(intent, SessionIntent::Refresh) {
                self.pending_after_restart
                    .replace(Some(PendingAfterRestart::Intent(intent)));
                intent = SessionIntent::Refresh;
            }
        }
        let Some(request) = self.session.borrow_mut().intent(intent) else {
            self.pending_after_restart.take();
            return;
        };
        let result = self
            .service
            .borrow_mut()
            .as_mut()
            .ok_or(ServiceError::Failed)
            .and_then(|s| s.try_submit(request.clone()));
        if let Err(error) = result {
            if matches!(error, ServiceError::Failed) {
                self.service.take();
            }
            self.pending_after_restart.take();
            self.session.borrow_mut().fail_active(error);
        } else {
            self.ensure_elapsed_timer();
        }
        self.render_attempts();
        self.render_workspace();
        self.sensitivity();
        self.render_library();
        self.announce_operation(Some(&request));
    }
    fn start_batch(self: &Rc<Self>) {
        if self.history.busy() || self.session.borrow().busy() || self.batch.borrow().is_some() {
            return;
        }
        if self.service.borrow().is_none() {
            self.pending_after_restart
                .replace(Some(PendingAfterRestart::Batch));
            self.submit_intent(SessionIntent::Refresh);
            return;
        }
        let targets = self.session.borrow().batch_targets();
        let Some((batch, first)) = BatchAssess::start(targets) else {
            return;
        };
        let total = batch.total();
        self.batch.replace(Some(batch));
        self.announce_message(&format!(
            "Starting assessment for {total} {}.",
            if total == 1 { "game" } else { "games" }
        ));
        self.dispatch_batch_target(first);
    }
    fn stop_batch(&self) {
        if let Some(batch) = self.batch.borrow_mut().as_mut() {
            batch.request_stop();
        }
        self.render_batch();
    }
    fn dispatch_batch_target(self: &Rc<Self>, target: BatchTarget) {
        let Some(request) = self
            .session
            .borrow_mut()
            .intent(SessionIntent::AssessKey(target.key))
        else {
            if let Some(mut batch) = self.batch.take() {
                let summary = batch.abort_on_service_error();
                self.render_workspace();
                self.render_library();
                self.finish_batch(summary);
            }
            return;
        };
        if self.service.borrow().is_none() {
            self.service.replace(WorkspaceService::spawn().ok());
            self.attach_service_streams();
        }
        let result = self
            .service
            .borrow_mut()
            .as_mut()
            .ok_or(ServiceError::Failed)
            .and_then(|s| s.try_submit(request));
        if let Err(error) = result {
            if matches!(error, ServiceError::Failed) {
                self.service.take();
            }
            self.session.borrow_mut().fail_active(error);
            if let Some(mut batch) = self.batch.take() {
                let summary = batch.abort_on_service_error();
                self.render_workspace();
                self.render_library();
                self.finish_batch(summary);
                return;
            }
        } else {
            self.ensure_elapsed_timer();
        }
        self.render_batch();
        self.render_attempts();
        self.render_workspace();
        self.sensitivity();
        self.render_library();
    }
    fn render_batch(&self) {
        let progress = self.batch.borrow().as_ref().map(BatchAssess::progress);
        let stage = self
            .session
            .borrow()
            .progress()
            .map(AttemptProgress::stage_label);
        self.library.render_batch(progress.as_ref(), stage);
    }
    fn finish_batch(self: &Rc<Self>, summary: BatchSummary) {
        self.batch.take();
        self.render_batch();
        self.render_attempts();
        self.sensitivity();
        self.refresh_global_recommendations_bar(None);
        let message = summary.message();
        show_toast_for(&self.library.root, &message, 4);
        self.announce_message(&message);
    }
    fn attach_service_streams(self: &Rc<Self>) {
        let Some((events_rx, progress_rx)) = self
            .service
            .borrow()
            .as_ref()
            .map(|svc| (svc.subscribe(), svc.subscribe_progress()))
        else {
            return;
        };
        let generation = self.service_generation.get().wrapping_add(1);
        self.service_generation.set(generation);
        let weak_ev = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            while let Ok(event) = events_rx.recv().await {
                let Some(c) = weak_ev.upgrade() else {
                    break;
                };
                if c.service_generation.get() != generation {
                    break;
                }
                if let Some(svc) = c.service.borrow_mut().as_mut() {
                    svc.acknowledge_event(&event);
                }
                c.handle_job_event(event);
            }
            if let Some(c) = weak_ev.upgrade()
                && c.service_generation.get() == generation
            {
                // Always clear the dead service even when idle so the next action respawns it.
                c.service.take();
                if c.session.borrow().busy() {
                    c.handle_service_error(ServiceError::Failed);
                }
            }
        });
        let weak_pr = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            while let Ok(progress) = progress_rx.recv().await {
                let Some(c) = weak_pr.upgrade() else {
                    break;
                };
                if c.service_generation.get() != generation {
                    break;
                }
                if c.session.borrow_mut().apply_progress(progress) {
                    c.render_attempts();
                    if c.batch.borrow().is_some() {
                        c.render_batch();
                    }
                }
            }
        });
    }
    fn ensure_elapsed_timer(self: &Rc<Self>) {
        if !self.session.borrow().busy() {
            self.remove_source();
            return;
        }
        if self.source.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local(Duration::from_secs(1), move || {
            let Some(c) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !c.session.borrow().busy() {
                c.source.take();
                return glib::ControlFlow::Break;
            }
            if c.session.borrow_mut().tick(Instant::now()).is_some() {
                c.render_attempts();
                if c.batch.borrow().is_some() {
                    c.render_batch();
                }
            }
            glib::ControlFlow::Continue
        });
        self.source.replace(Some(id));
    }
    fn handle_service_error(self: &Rc<Self>, error: ServiceError) {
        let active = self.session.borrow().active().cloned();
        self.pending_after_restart.take();
        self.remove_source();
        if self.session.borrow().busy() {
            self.session.borrow_mut().fail_active(error);
            self.render_library();
        }
        self.service.take();
        self.render_workspace();
        if let Some(mut batch) = self.batch.take() {
            let summary = batch.abort_on_service_error();
            self.finish_batch(summary);
            return;
        }
        self.render_attempts();
        self.sensitivity();
        self.announce_operation(active.as_ref());
    }
    fn handle_job_event(self: &Rc<Self>, event: JobEvent) {
        let active = self.session.borrow().active().cloned();
        let mut restart_followup: Option<PendingAfterRestart> = None;
        match event {
            JobEvent::Discovered { token, result } => {
                if self.session.borrow().active() != Some(&JobRequest::Discover { token }) {
                    return;
                }
                let discovered_ok = result.is_ok();
                let initial = self.session.borrow().discovery().is_none();
                let library_had_focus = gtk::prelude::GtkWindowExt::focus(&self.window)
                    .is_some_and(|focus| focus.is_ancestor(&self.library.root));
                self.session
                    .borrow_mut()
                    .apply(JobEvent::Discovered { token, result });
                self.remove_source();
                self.render_library();
                self.history.refresh_library();
                if self.session.borrow().library_visible() && (initial || library_had_focus) {
                    let anchor = self.session.borrow().library_anchor();
                    self.library.restore(&anchor);
                }
                let pending = self.pending_after_restart.take();
                if discovered_ok {
                    restart_followup = pending;
                }
            }
            JobEvent::Finished { token, key, result } => {
                if !matches!(self.session.borrow().active(), Some(JobRequest::Assess { token: active_token, key: active_key, .. }) if *active_token == token && active_key == &key)
                {
                    return;
                }
                self.session.borrow_mut().apply(JobEvent::Finished {
                    token,
                    key: key.clone(),
                    result,
                });
                self.remove_source();
                self.render_library();
                let batch_matches = self
                    .batch
                    .borrow()
                    .as_ref()
                    .is_some_and(|batch| batch.current().key == key);
                if batch_matches {
                    let (finalized, has_changes) = {
                        let session = self.session.borrow();
                        let report = session
                            .installation(&key)
                            .and_then(|s| s.latest_attempt.as_ref())
                            .and_then(AttemptRecord::report);
                        match report {
                            Some(report) if report.finalizable() => (
                                true,
                                self.ignored_rules.borrow().active_change_count(report) > 0,
                            ),
                            _ => (false, false),
                        }
                    };
                    let step = {
                        let session = self.session.borrow();
                        self.batch.borrow_mut().as_mut().map(|batch| {
                            batch.finish_current(finalized, has_changes, |k| session.available(k))
                        })
                    };
                    match step {
                        Some(BatchStep::Next(next)) => {
                            self.dispatch_batch_target(next);
                            return;
                        }
                        Some(BatchStep::Done(summary)) => {
                            self.render_workspace();
                            self.finish_batch(summary);
                            return;
                        }
                        None => {}
                    }
                }
            }
        }
        self.render_attempts();
        self.render_workspace();
        self.refresh_global_recommendations_bar(None);
        self.sensitivity();
        self.announce_operation(active.as_ref());
        if let Some(followup) = restart_followup {
            match followup {
                PendingAfterRestart::Intent(intent) => self.submit_intent(intent),
                PendingAfterRestart::Batch => self.start_batch(),
            }
        }
    }
    fn announce_message(&self, message: &str) {
        safe_announce(
            &self.window,
            message,
            gtk::AccessibleAnnouncementPriority::Medium,
        );
    }
    fn announce_operation(&self, request: Option<&JobRequest>) {
        let message = request.and_then(|request| {
            attempt_view::operation_announcement(&self.session.borrow(), request)
        });
        if let Some(message) = message {
            // One announcement per accepted start/completion, from the window.
            // Page changes, duplicate status views and elapsed ticks stay quiet.
            self.announce_message(&message);
        }
    }
    fn render_attempts(&self) {
        let batch_active = self.batch.borrow().is_some();
        let (ws_snap, lib_snap) = {
            let session = self.session.borrow();
            (
                attempt_view::AttemptRenderSnapshot::from_session(&session, false),
                (!batch_active)
                    .then(|| attempt_view::AttemptRenderSnapshot::from_session(&session, true)),
            )
        };
        self.attempt.render_snapshot(&ws_snap, false);
        self.sync_banners();
        if let Some(lib_snap) = lib_snap {
            self.library_attempt.render_snapshot(&lib_snap, true);
        } else {
            self.library_attempt.root.set_visible(false);
        }
    }
    fn remember_reading(&self) {
        if self.session.borrow().library_visible() {
            return;
        }
        let rendered = self.rendered.borrow().clone();
        if let Some((_, Some(token))) = rendered {
            let item = self
                .settings
                .selected_advice_item()
                .or_else(|| self.selected_item.borrow().clone());
            self.session
                .borrow_mut()
                .intent(SessionIntent::RememberResult {
                    token,
                    anchor: ResultAnchor {
                        item,
                        scroll_y: 0.0,
                    },
                });
        }
    }
    fn render_workspace(self: &Rc<Self>) {
        let (installation, viewed, view_anchor, summary) = {
            let session = self.session.borrow();
            let Some(installation) = session.selected().cloned() else {
                return;
            };
            let state = session.installation(&installation.key);
            let viewed = state.and_then(|state| state.viewed_result.clone());
            let view_anchor = state.and_then(|state| state.view_anchor.item.clone());
            let clean_finalized = viewed.as_ref().is_some_and(|view| {
                matches!(view, ViewedResult::Finalized(attempt)
                if state.is_some_and(|s| {
                    s.latest_attempt
                        .as_ref()
                        .is_none_or(|latest| latest.token == attempt.token)
                }) && attempt.report().is_some_and(|r| {
                    r.finalizable()
                        && r.analysis_status() == gsa_core::model::AnalysisStatus::Completed
                        && r.consistent()
                }))
            });
            let summary = if clean_finalized {
                String::new()
            } else {
                attempt_view::workspace_summary_text(state)
            };
            (installation, viewed, view_anchor, summary)
        };
        self.workspace_title.set_title(&installation.title);
        self.workspace_page.set_title(&installation.title);
        let subtitle = viewed
            .as_ref()
            .and_then(|view| view.attempt().report())
            .map_or_else(|| installation.subtitle(), |report| report.game_subtitle());
        self.workspace_title.set_subtitle(&subtitle);
        self.workspace_title
            .set_tooltip_text(Some(&installation.label()));
        if *self.summary.borrow() != summary {
            attempt_view::render_summary(&self.outcome, &summary);
            self.summary.replace(summary);
        }
        self.sync_banners();
        self.history.set_context(
            installation.clone(),
            viewed.as_ref().map(|view| view.attempt().clone()),
        );
        let next = Some((
            installation.key.clone(),
            viewed.as_ref().map(|view| view.attempt().token),
        ));
        if *self.rendered.borrow() == next {
            self.workspace_rail.refresh_profile_state(&installation.key);
            self.workspace_rail
                .refresh_gamescope_state(&installation.key);
            return;
        }
        let same_game = self
            .rendered
            .borrow()
            .as_ref()
            .is_some_and(|(k, _)| k == &installation.key);
        let saved_draft = same_game
            .then(|| self.settings.staged_draft_snapshot())
            .flatten();
        self.rendered.replace(next);
        self.selected_item.take();
        clear(&self.detail.root);
        if let Some(view) = viewed.as_ref() {
            let report = view.attempt().report().expect("viewed report");
            self.report(report);
            self.settings.root.set_widget_name(
                if matches!(view, ViewedResult::AttemptEvidence(_)) {
                    "attempt-evidence"
                } else {
                    "setup-groups"
                },
            );
            self.selected_item.replace(view_anchor.clone());
            if let Some(id) = view_anchor.as_deref() {
                self.settings.select_advice_item(id);
            }
        } else {
            let lookup = self
                .service
                .borrow()
                .as_ref()
                .and_then(|svc| svc.lookup_entry(&installation.key));
            let launcher_target = self
                .service
                .borrow()
                .as_ref()
                .and_then(|svc| svc.launcher_target(&installation.key));
            let assess_weak = Rc::downgrade(self);
            let detail_weak = Rc::downgrade(self);
            let saved_weak = Rc::downgrade(self);
            self.settings
                .clear_report_with_context(settings_view::UnassessedContext {
                    installation: installation.clone(),
                    lookup,
                    launcher_target,
                    on_assess: Some(Rc::new(move || {
                        if let Some(c) = assess_weak.upgrade() {
                            c.submit(false);
                        }
                    })),
                    on_detail: Some(Rc::new(move |content| {
                        if let Some(c) = detail_weak.upgrade() {
                            c.show_detail(content);
                        }
                    })),
                    on_saved: Some(Rc::new({
                        let saved_key = installation.key.clone();
                        move |outcome| {
                            if let Some(c) = saved_weak.upgrade() {
                                c.refresh_global_profile_badge();
                                if !c.session.borrow().library_visible()
                                    && c.visible_page_tag().as_deref() == Some("workspace")
                                    && c.session
                                        .borrow()
                                        .selected()
                                        .is_some_and(|s| s.key == saved_key)
                                {
                                    if outcome.launcher.is_some() {
                                        c.workspace_rail.set_wrapper_active(true);
                                    } else if outcome.launcher_reverted {
                                        c.workspace_rail.set_wrapper_active(false);
                                    }
                                }
                            }
                        }
                    })),
                });
            self.settings.root.set_widget_name("setup-groups");
        }
        // Keep the Left Navigation Rail synced with cover art, title, gsa-run status,
        // Advice badge count, and the always-live per-game Gamescope toggle.
        let rail_lookup = self
            .service
            .borrow()
            .as_ref()
            .and_then(|svc| svc.lookup_entry(&installation.key));
        let rail_target = self
            .service
            .borrow()
            .as_ref()
            .and_then(|svc| svc.launcher_target(&installation.key));
        self.workspace_rail.bind_game(
            &installation,
            &subtitle,
            self.settings.wrapper_active(),
            self.settings.actionable_count(),
            rail_lookup,
            rail_target,
        );
        if let Some(draft) = saved_draft {
            self.settings.restore_staged_draft(draft);
        }
    }
    fn launch_selected_game(&self) {
        let Some(app_id) = self
            .session
            .borrow()
            .selected()
            .and_then(InstallationView::steam_app_id)
        else {
            show_toast(
                &self.nav,
                "Direct game launch is only available for Steam games",
            );
            return;
        };
        let uri = format!("steam://rungameid/{app_id}");
        let launcher = gtk::UriLauncher::new(&uri);
        let nav_w = self.nav.downgrade();
        launcher.launch(
            Some(&self.window),
            gtk::gio::Cancellable::NONE,
            move |res| {
                if let Err(err) = res
                    && let Some(nav) = nav_w.upgrade()
                {
                    show_toast(&nav, &format!("Could not launch game: {err}"));
                }
            },
        );
    }
    fn open_selected_game_folder(&self) {
        let selected = self.session.borrow().selected().cloned();
        let Some(inst) = selected else {
            return;
        };
        let dir = self
            .service
            .borrow()
            .as_ref()
            .and_then(|svc| svc.lookup_entry(&inst.key))
            .map(|entry| PathBuf::from(entry.install_dir))
            .filter(|p| !p.as_os_str().is_empty());
        let Some(dir) = dir else {
            show_toast(&self.nav, "Game folder path is unavailable");
            return;
        };
        let file = gtk::gio::File::for_path(&dir);
        let launcher = gtk::FileLauncher::new(Some(&file));
        let nav_w = self.nav.downgrade();
        launcher.launch(
            Some(&self.window),
            gtk::gio::Cancellable::NONE,
            move |res| {
                if let Err(err) = res
                    && let Some(nav) = nav_w.upgrade()
                {
                    show_toast(&nav, &format!("Could not open game folder: {err}"));
                }
            },
        );
    }
    fn report(self: &Rc<Self>, view: &ReportView) {
        let weak = Rc::downgrade(self);
        let recheck = Rc::downgrade(self);
        let reassess = Rc::downgrade(self);
        let lookup = self
            .service
            .borrow()
            .as_ref()
            .and_then(|svc| svc.lookup_entry(&view.installation.key));
        let launcher_target = self
            .service
            .borrow()
            .as_ref()
            .and_then(|svc| svc.launcher_target(&view.installation.key));
        // Remediation inventory (quarantine manifest + disabled file walk) is loaded
        // asynchronously inside workspace_view::build via gio::spawn_blocking so opening
        // a game or toggling an ignored rule never blocks the GTK main thread.
        let remediation_inventory = None;
        let remediate_ctrl = Rc::downgrade(self);
        let remediate_key = view.installation.key.clone();
        let remediate_lookup = lookup.clone();
        let on_remediate: Option<settings_view::RemediateAction> = Some(Rc::new(
            move |action, files, on_done: settings_view::RemediateCallback| {
                let Some(c) = remediate_ctrl.upgrade() else {
                    on_done(Err("Window closed.".to_owned()));
                    return;
                };
                let files_opt = (!files.is_empty()).then_some(files);
                let entry_opt = remediate_lookup.clone().or_else(|| {
                    c.service
                        .borrow()
                        .as_ref()
                        .and_then(|svc| svc.lookup_entry(&remediate_key))
                });
                if let Some(entry) = entry_opt {
                    let has_service_entry = c
                        .service
                        .borrow()
                        .as_ref()
                        .map(|svc| svc.lookup_entry(&remediate_key).is_some());
                    match has_service_entry {
                        None => {
                            on_done(Err("Workspace service unavailable.".to_owned()));
                            return;
                        }
                        Some(false) => {
                            on_done(Err(
                                "Installation unavailable. Refresh the library and try again."
                                    .to_owned(),
                            ));
                            return;
                        }
                        Some(true) => {}
                    }
                    glib::MainContext::default().spawn_local(async move {
                        let res = gtk::gio::spawn_blocking(move || {
                            let install_root = PathBuf::from(&entry.install_dir);
                            let executable = entry.executable.as_deref().map(PathBuf::from);
                            gsa_collect::remediation::remediate(
                                &install_root,
                                executable.as_deref(),
                                action,
                                files_opt.as_deref(),
                                false,
                            )
                            .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|_| {
                            Err("Remediation failed in background task.".to_owned())
                        });
                        on_done(res);
                    });
                    return;
                }
                let err = if c.service.borrow().is_some() {
                    "Installation unavailable. Refresh the library and try again.".to_owned()
                } else {
                    "Workspace service unavailable.".to_owned()
                };
                on_done(Err(err));
            },
        ));
        let reassess_key = view.installation.key.clone();
        self.settings.render_with_full_context(
            view,
            move |evidence| {
                if let Some(controller) = weak.upgrade() {
                    controller.show_detail(evidence);
                }
            },
            Some((
                Rc::new(move |token, card| {
                    if let Some(c) = recheck.upgrade() {
                        c.submit_intent(SessionIntent::Recheck { token, card });
                    }
                }),
                &self.assess,
            )),
            Some(Rc::new(move || {
                if let Some(c) = reassess.upgrade() {
                    c.refresh_global_profile_badge();
                    let same_game = !c.session.borrow().library_visible()
                        && c.visible_page_tag().as_deref() == Some("workspace")
                        && c.session
                            .borrow()
                            .selected()
                            .is_some_and(|s| s.key == reassess_key);
                    // Respect WorkspaceService single-slot busy gate before auto-reassessing
                    if same_game
                        && !c.session.borrow().busy()
                        && !c.history.busy()
                        && c.batch.borrow().is_none()
                    {
                        c.submit_intent(SessionIntent::Assess);
                    }
                }
            })),
            lookup,
            launcher_target,
            on_remediate,
            remediation_inventory,
            self.discovered_titles_map(),
        );
    }
    fn discovered_titles_map(&self) -> std::collections::BTreeMap<String, String> {
        self.session
            .borrow()
            .installations()
            .iter()
            .map(|inst| (inst.key.clone(), inst.title.clone()))
            .collect()
    }
    fn flush_pending_saves(&self) {
        if (self.prefs_save_dirty.replace(false) || self.prefs_save_in_flight.get())
            && let Some(path) = self.prefs_path.as_ref()
        {
            let seq = self.prefs_save_seq.get().wrapping_add(1);
            self.prefs_save_seq.set(seq);
            let mut last = self
                .prefs_save_lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if seq > *last {
                *last = seq;
                if let Err(err) = self.prefs.borrow().save_to(path) {
                    tracing::warn!(%err, "failed to flush desktop preferences on quit");
                }
            }
        }
        if (self.ignored_save_dirty.replace(false) || self.ignored_save_in_flight.get())
            && let Some(path) = self.ignored_rules_path.as_ref()
        {
            let seq = self.ignored_save_seq.get().wrapping_add(1);
            self.ignored_save_seq.set(seq);
            let mut last = self
                .ignored_save_lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if seq > *last {
                *last = seq;
                if let Err(err) = self.ignored_rules.borrow().save_to(path) {
                    tracing::warn!(%err, "failed to flush ignored rules on quit");
                }
            }
        }
    }
    fn save_preferences(self: &Rc<Self>) {
        let Some(path) = self.prefs_path.clone() else {
            return;
        };
        if self.prefs_save_in_flight.get() {
            self.prefs_save_dirty.set(true);
            return;
        }
        self.prefs_save_in_flight.set(true);
        self.prefs_save_dirty.set(false);
        let seq = self.prefs_save_seq.get().wrapping_add(1);
        self.prefs_save_seq.set(seq);
        let lock = self.prefs_save_lock.clone();
        let prefs = self.prefs.borrow().clone();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let save_res = gtk::gio::spawn_blocking(move || {
                let mut last = lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if seq <= *last {
                    return Ok(());
                }
                *last = seq;
                prefs.save_to(&path)
            })
            .await;
            if let Some(c) = weak.upgrade() {
                c.prefs_save_in_flight.set(false);
                let failed = match save_res {
                    Ok(Ok(())) => false,
                    Ok(Err(_)) | Err(_) => true,
                };
                if failed {
                    show_toast(&c.window, "Could not save preferences.");
                }
                if c.prefs_save_dirty.replace(false) {
                    c.save_preferences();
                }
            }
        });
    }
    fn save_ignored_rules(self: &Rc<Self>) {
        let Some(path) = self.ignored_rules_path.clone() else {
            return;
        };
        if self.ignored_save_in_flight.get() {
            self.ignored_save_dirty.set(true);
            return;
        }
        self.ignored_save_in_flight.set(true);
        self.ignored_save_dirty.set(false);
        let seq = self.ignored_save_seq.get().wrapping_add(1);
        self.ignored_save_seq.set(seq);
        let lock = self.ignored_save_lock.clone();
        let rules = self.ignored_rules.borrow().clone();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let save_res = gtk::gio::spawn_blocking(move || {
                let mut last = lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if seq <= *last {
                    return Ok(());
                }
                *last = seq;
                rules.save_to(&path)
            })
            .await;
            if let Some(c) = weak.upgrade() {
                c.ignored_save_in_flight.set(false);
                let failed = match save_res {
                    Ok(Ok(())) => false,
                    Ok(Err(_)) | Err(_) => true,
                };
                if failed {
                    show_toast(&c.window, "Could not save ignored rules.");
                }
                if c.ignored_save_dirty.replace(false) {
                    c.save_ignored_rules();
                }
            }
        });
    }
    fn on_ignored_rules_changed(self: &Rc<Self>) {
        self.save_ignored_rules();
        match self.visible_page_tag().as_deref() {
            Some("workspace") => {
                let prev_tab = self.settings.visible_tab();
                let saved_draft = self.settings.staged_draft_snapshot();
                self.rendered.take();
                self.render_workspace();
                if let Some(draft) = saved_draft {
                    self.settings.restore_staged_draft(draft);
                }
                if let Some(tab) = prev_tab {
                    self.settings.switch_tab(&tab);
                }
            }
            Some("global-profile") => {
                if !self.settings.has_unsaved_edits() {
                    self.rendered.take();
                }
                let gp_draft = self.global_profile.tweaks.draft_snapshot();
                self.refresh_global_profile_page();
                self.global_profile.tweaks.restore_draft(gp_draft);
            }
            _ => {
                if !self.settings.has_unsaved_edits() {
                    self.rendered.take();
                }
            }
        }
        self.render_library();
        self.refresh_global_recommendations_bar(None);
    }
    fn has_modal_dialog(&self) -> bool {
        self.window.visible_dialog().is_some()
    }
    fn visible_page_tag(&self) -> Option<String> {
        self.nav
            .visible_page()
            .and_then(|page| page.tag())
            .map(|t| t.to_string())
    }
    fn shortcut_focus_search(&self) {
        if self.has_modal_dialog() {
            return;
        }
        match self.visible_page_tag().as_deref() {
            Some("global-profile") => {
                self.global_profile.tweaks.focus_search();
            }
            Some("workspace") => {
                if !self.settings.focus_active_search()
                    && let Some(entry) = find_widget_by_name(&self.settings.root, "settings-search")
                        .filter(|w| w.is_visible() && w.is_sensitive())
                {
                    entry.grab_focus();
                }
            }
            _ => {
                self.library.focus_search();
            }
        }
    }
    fn shortcut_refresh_or_assess(self: &Rc<Self>) {
        if self.has_modal_dialog() {
            return;
        }
        match self.visible_page_tag().as_deref() {
            Some("workspace") => {
                if self.assess.is_sensitive() {
                    self.assess.emit_clicked();
                }
            }
            Some("global-profile") => {
                let gp_draft = self.global_profile.tweaks.draft_snapshot();
                self.refresh_global_profile_page();
                self.global_profile.tweaks.restore_draft(gp_draft);
                self.refresh_global_profile_badge();
            }
            _ => {
                if self.refresh.is_sensitive() {
                    self.submit(true);
                }
            }
        }
    }
    fn shortcut_save_or_apply(&self) {
        if self.has_modal_dialog() {
            return;
        }
        match self.visible_page_tag().as_deref() {
            Some("global-profile") => {
                if let Some(btn) = find_widget_by_name(
                    &self.global_profile.tweaks.pending_bar,
                    "gsa-pending-review-apply",
                )
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .filter(|b| b.is_visible() && b.is_sensitive())
                {
                    btn.emit_clicked();
                }
            }
            Some("workspace") => {
                if let Some(btn) =
                    find_widget_by_name(&self.settings.root, "gsa-pending-review-apply")
                        .and_then(|w| w.downcast::<gtk::Button>().ok())
                        .filter(|b| b.is_visible() && b.is_sensitive())
                {
                    btn.emit_clicked();
                } else if self.history.save.is_sensitive() {
                    self.history.save.emit_clicked();
                }
            }
            _ => {}
        }
    }
    fn shortcut_switch_tab(&self, idx: u8) {
        if self.has_modal_dialog() {
            return;
        }
        match self.visible_page_tag().as_deref() {
            Some("global-profile") => match idx {
                1 => self
                    .global_profile
                    .select_tab(global_profile_view::GlobalProfileTab::Tweaks),
                2 => self
                    .global_profile
                    .select_tab(global_profile_view::GlobalProfileTab::Gamescope),
                _ => {}
            },
            Some("workspace") => match idx {
                1 => self.settings.switch_tab("advice"),
                2 => self.settings.switch_tab("tweaks"),
                3 => self.settings.switch_tab("gamescope"),
                4 => self.settings.switch_tab("diagnostics"),
                _ => {}
            },
            _ => {}
        }
    }
    fn show_preferences(self: &Rc<Self>) {
        if self.prefs_dialog.borrow().is_some() || self.has_modal_dialog() {
            return;
        }
        let dialog = adw::PreferencesDialog::builder()
            .title("Preferences")
            .build();
        dialog.set_widget_name("desktop-preferences-dialog");

        let page = adw::PreferencesPage::builder()
            .title("General")
            .icon_name("preferences-system-symbolic")
            .build();

        // Appearance & Theme
        let appearance_group = adw::PreferencesGroup::builder()
            .title("Appearance")
            .description("Theme and color preferences saved to desktop.json.")
            .build();

        let scheme_model = gtk::StringList::new(&["System", "Light", "Dark"]);
        let scheme_row = adw::ComboRow::builder()
            .title("Color scheme")
            .model(&scheme_model)
            .build();
        let cur_scheme = match self.prefs.borrow().color_scheme.as_str() {
            "light" => 1u32,
            "dark" => 2u32,
            _ => 0u32,
        };
        scheme_row.set_selected(cur_scheme);
        {
            let weak = Rc::downgrade(self);
            scheme_row.connect_selected_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let scheme = match row.selected() {
                    1 => adw::ColorScheme::ForceLight,
                    2 => adw::ColorScheme::ForceDark,
                    _ => adw::ColorScheme::Default,
                };
                c.theme.set_color_scheme(scheme);
                c.prefs.borrow_mut().set_color_scheme(scheme);
                c.save_preferences();
            });
        }
        appearance_group.add(&scheme_row);

        let palette_labels: Vec<&str> = ThemePalette::ALL.iter().map(|p| p.label()).collect();
        let palette_model = gtk::StringList::new(&palette_labels);
        let palette_row = adw::ComboRow::builder()
            .title("Color palette")
            .model(&palette_model)
            .build();
        let cur_palette = self.prefs.borrow().resolved_palette();
        let pal_idx = ThemePalette::ALL
            .iter()
            .position(|p| *p == cur_palette)
            .unwrap_or(0) as u32;
        palette_row.set_selected(pal_idx);
        {
            let weak = Rc::downgrade(self);
            palette_row.connect_selected_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let palette = ThemePalette::ALL
                    .get(row.selected() as usize)
                    .copied()
                    .unwrap_or_default();
                c.theme.set_palette(palette);
                c.prefs.borrow_mut().palette = palette_key(palette).to_owned();
                c.save_preferences();
            });
        }
        appearance_group.add(&palette_row);
        page.add(&appearance_group);

        // Library & Tweaks defaults
        let defaults_group = preferences_group("Library & Defaults", None);

        let sort_labels: Vec<&str> = library_view::LibrarySort::ALL
            .iter()
            .map(|s| s.label())
            .collect();
        let sort_model = gtk::StringList::new(&sort_labels);
        let sort_row = adw::ComboRow::builder()
            .title("Library sort order")
            .model(&sort_model)
            .build();
        let cur_sort = self.prefs.borrow().resolved_sort();
        let sort_idx = library_view::LibrarySort::ALL
            .iter()
            .position(|s| *s == cur_sort)
            .unwrap_or(0) as u32;
        sort_row.set_selected(sort_idx);
        {
            let weak = Rc::downgrade(self);
            sort_row.connect_selected_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let sort = library_view::LibrarySort::ALL
                    .get(row.selected() as usize)
                    .copied()
                    .unwrap_or_default();
                c.library.set_sort(sort);
                c.prefs.borrow_mut().library_sort = sort.key().to_owned();
                c.save_preferences();
            });
        }
        defaults_group.add(&sort_row);

        let tweaks_filter_model = gtk::StringList::new(&["Active", "Compatible", "All"]);
        let tweaks_filter_row = adw::ComboRow::builder()
            .title("Default Tweaks filter")
            .model(&tweaks_filter_model)
            .build();
        let cur_tf = match self.prefs.borrow().default_tweaks_filter.as_str() {
            "compatible" => 1u32,
            "all" => 2u32,
            _ => 0u32,
        };
        tweaks_filter_row.set_selected(cur_tf);
        {
            let weak = Rc::downgrade(self);
            tweaks_filter_row.connect_selected_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let (key, filter) = match row.selected() {
                    1 => ("compatible", tweaks_view::CatalogFilter::Compatible),
                    2 => ("all", tweaks_view::CatalogFilter::All),
                    _ => (
                        "recommended_active",
                        tweaks_view::CatalogFilter::RecommendedAndActive,
                    ),
                };
                c.prefs.borrow_mut().default_tweaks_filter = key.to_owned();
                c.settings.set_default_tweaks_filter(filter);
                c.save_preferences();
            });
        }
        defaults_group.add(&tweaks_filter_row);

        let guide_row = adw::SwitchRow::builder()
            .title("Show getting-started guide")
            .subtitle("Displays the gsa-run onboarding banner in the Library until dismissed.")
            .use_markup(false)
            .active(!self.prefs.borrow().onboarding_dismissed)
            .build();
        {
            let weak = Rc::downgrade(self);
            guide_row.connect_active_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let dismissed = !row.is_active();
                c.prefs.borrow_mut().onboarding_dismissed = dismissed;
                c.library.set_onboarding_dismissed(dismissed);
                c.save_preferences();
            });
        }
        defaults_group.add(&guide_row);
        page.add(&defaults_group);

        // Online lookups (synced with NetworkPreferences via OnlineController)
        let network_group = preferences_group("Online Lookups", None);
        let online_row = adw::SwitchRow::builder()
            .title("Allow ProtonDB / Protonfixes checks")
            .subtitle("Only contacted when you click Check Online Sources inside a game.")
            .use_markup(false)
            .active(self.settings.online_opted_in())
            .build();
        {
            let weak = Rc::downgrade(self);
            online_row.connect_active_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let enabled = row.is_active();
                c.settings
                    .set_online_opted_in(enabled, Some(c.window.upcast_ref()));
            });
        }
        network_group.add(&online_row);
        page.add(&network_group);

        // Launch Wrapper (gsa-run) — Launch summary popup + Preview
        let launch_group = preferences_group("Launch Wrapper (gsa-run)", None);
        let splash_row = action_row(
            "Launch summary popup",
            Some(
                "Briefly show active gsa-run variables and wrappers as a game starts (~3s, auto-closes).",
            ),
        );
        splash_row.set_widget_name("global-splash-card");

        let preview_btn = gtk::Button::with_label("Preview");
        preview_btn.add_css_class("flat");
        preview_btn.set_valign(gtk::Align::Center);
        preview_btn.set_widget_name("global-splash-preview");
        preview_btn.update_property(&[Property::Description("Preview launch summary popup")]);
        preview_btn.set_tooltip_text(Some(
            "Preview the launch summary popup with your current Global Launch Profile",
        ));
        preview_btn.connect_clicked(move |btn| {
            let btn_w = btn.downgrade();
            btn.set_sensitive(false);
            glib::MainContext::default().spawn_local(async move {
                let eff = gtk::gio::spawn_blocking(|| {
                    gsa_launch::launch_profile::GsaProfileStore::from_environment()
                        .and_then(|s| s.load_effective(None))
                        .unwrap_or_default()
                })
                .await
                .unwrap_or_default();
                let Some(btn) = btn_w.upgrade() else {
                    return;
                };
                btn.set_sensitive(true);
                let preview_receipt = gsa_launch::launch_profile::GsaLaunchReceipt {
                    schema_version: gsa_launch::launch_profile::RECEIPT_SCHEMA_VERSION,
                    timestamp_ms: 0,
                    mode: "preview".into(),
                    profile_id: None,
                    env: eff.env,
                    custom_env: eff.custom_env,
                    unset: eff.unset,
                    wrappers: eff.wrappers,
                    skipped_wrappers: Vec::new(),
                    gamescope_args: eff
                        .gamescope
                        .as_ref()
                        .map(|g| g.to_argv())
                        .unwrap_or_default(),
                    gamescope_scope: eff.gamescope.as_ref().map(|g| g.scope),
                };
                launch_splash::present_preview(
                    &btn,
                    "Preview · Global Launch Profile",
                    &preview_receipt,
                );
            });
        });

        let splash_switch = gtk::Switch::new();
        splash_switch.set_valign(gtk::Align::Center);
        splash_switch.set_sensitive(false);
        splash_switch.set_widget_name("global-splash-switch");
        splash_switch.update_property(&[Property::Label("Launch summary popup")]);
        let suppress_splash = Rc::new(Cell::new(false));
        {
            let sw_w = splash_switch.downgrade();
            let sup_w = suppress_splash.clone();
            glib::MainContext::default().spawn_local(async move {
                let splash_initial = gtk::gio::spawn_blocking(|| {
                    gsa_launch::launch_profile::GsaProfileStore::from_environment()
                        .and_then(|s| s.load_global())
                        .ok()
                        .flatten()
                        .is_some_and(|g| g.show_launch_splash)
                })
                .await
                .unwrap_or(false);
                if let Some(sw) = sw_w.upgrade() {
                    sup_w.set(true);
                    sw.set_active(splash_initial);
                    sw.set_state(splash_initial);
                    sup_w.set(false);
                    sw.set_sensitive(true);
                }
            });
        }
        {
            let suppress_c = suppress_splash.clone();
            let weak_dlg = dialog.downgrade();
            let weak_ctrl = Rc::downgrade(self);
            splash_switch.connect_state_set(move |sw, active| {
                if suppress_c.get() {
                    return glib::Propagation::Proceed;
                }
                let sw_w = sw.downgrade();
                let suppress_done = suppress_c.clone();
                let dlg_done = weak_dlg.clone();
                let ctrl_done = weak_ctrl.clone();
                sw.set_sensitive(false);
                glib::MainContext::default().spawn_local(async move {
                    let res = gtk::gio::spawn_blocking(move || {
                        gsa_launch::launch_profile::GsaProfileStore::from_environment().and_then(
                            |store| {
                                let mut profile = store.load_global()?.unwrap_or_else(
                                    gsa_launch::launch_profile::GsaLaunchProfile::new_empty,
                                );
                                profile.show_launch_splash = active;
                                store.save_global(&profile)?;
                                Ok(())
                            },
                        )
                    })
                    .await
                    .unwrap_or_else(|_| Err("Background save failed.".to_owned()));
                    let Some(sw) = sw_w.upgrade() else {
                        return;
                    };
                    sw.set_sensitive(true);
                    match res {
                        Ok(()) => {
                            suppress_done.set(true);
                            sw.set_state(active);
                            suppress_done.set(false);
                            if let Some(c) = ctrl_done.upgrade() {
                                c.global_profile.tweaks.reload_from_store();
                                c.refresh_global_profile_badge();
                            }
                            if let Some(d) = dlg_done.upgrade() {
                                let toast = adw::Toast::builder()
                                    .title(if active {
                                        "Enabled gsa-run launch summary popup"
                                    } else {
                                        "Disabled gsa-run launch summary popup"
                                    })
                                    .timeout(2)
                                    .use_markup(false)
                                    .build();
                                d.add_toast(toast);
                            }
                        }
                        Err(err) => {
                            suppress_done.set(true);
                            sw.set_active(!active);
                            sw.set_state(!active);
                            suppress_done.set(false);
                            if let Some(d) = dlg_done.upgrade() {
                                let toast = adw::Toast::builder()
                                    .title(format!("Could not update setting: {err}"))
                                    .timeout(3)
                                    .use_markup(false)
                                    .build();
                                d.add_toast(toast);
                            }
                        }
                    }
                });
                glib::Propagation::Stop
            });
        }
        splash_row.add_suffix(&preview_btn);
        splash_row.add_suffix(&splash_switch);
        launch_group.add(&splash_row);
        page.add(&launch_group);

        dialog.add(&page);
        let weak = Rc::downgrade(self);
        dialog.connect_closed(move |_| {
            if let Some(c) = weak.upgrade() {
                c.prefs_dialog.take();
            }
        });
        self.prefs_dialog.replace(Some(dialog.clone()));
        dialog.present(Some(&self.window));
    }
    fn show_shortcuts(self: &Rc<Self>) {
        if self.shortcuts_dialog.borrow().is_some() || self.has_modal_dialog() {
            return;
        }
        let dialog = adw::Dialog::builder()
            .title("Keyboard Shortcuts")
            .content_width(520)
            .content_height(520)
            .build();
        dialog.set_widget_name("keyboard-shortcuts-dialog");

        let header = adw::HeaderBar::new();
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);

        let nav_group = preferences_group("Navigation & Search", None);
        for (title, accel) in [
            ("Focus search", "<Control>f"),
            ("Refresh library or assess game", "<Control>r"),
            ("Back to previous page", "<Alt>Left"),
            ("Switch workspace tabs 1–4", "<Control>1"),
            ("Preferences", "<Control>comma"),
            ("Keyboard shortcuts", "<Control>question"),
            ("Quit", "<Control>q"),
        ] {
            let row = action_row(title, None);
            let lbl = gtk::ShortcutLabel::new(accel);
            lbl.set_valign(gtk::Align::Center);
            row.add_suffix(&lbl);
            nav_group.add(&row);
        }

        let edit_group = preferences_group("Profiles & Assessments", None);
        for (title, accel) in [
            ("Apply staged tweaks or save assessment", "<Control>s"),
            ("Close page / cancel", "Escape"),
        ] {
            let row = action_row(title, None);
            let lbl = gtk::ShortcutLabel::new(accel);
            lbl.set_valign(gtk::Align::Center);
            row.add_suffix(&lbl);
            edit_group.add(&row);
        }

        let body = column();
        body.append(&nav_group);
        body.append(&edit_group);
        toolbar.set_content(Some(&scroll(&clamp(&body))));
        dialog.set_child(Some(&toolbar));

        let weak = Rc::downgrade(self);
        dialog.connect_closed(move |_| {
            if let Some(c) = weak.upgrade() {
                c.shortcuts_dialog.take();
            }
        });
        self.shortcuts_dialog.replace(Some(dialog.clone()));
        dialog.present(Some(&self.window));
    }
    fn refresh_global_profile_badge(self: &Rc<Self>) {
        let seq = self.badge_refresh_seq.get().wrapping_add(1);
        self.badge_refresh_seq.set(seq);
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let snapshot = gtk::gio::spawn_blocking(|| {
                let store = gsa_launch::launch_profile::GsaProfileStore::from_environment().ok();
                let global = store.as_ref().and_then(|s| s.load_global().ok().flatten());
                let game_ids = store
                    .as_ref()
                    .and_then(|s| s.list_games().ok())
                    .unwrap_or_default();
                let has_any_game_profile = !game_ids.is_empty();
                let mut badges = std::collections::BTreeMap::new();
                if let Some(store) = &store {
                    for id in game_ids {
                        if let Ok(Some(profile)) = store.load_game(&id) {
                            let has_profile = profile.enabled && !profile.is_empty();
                            let has_gamescope = profile.enabled
                                && profile
                                    .gamescope
                                    .as_ref()
                                    .is_some_and(|g| g.enabled == Some(true));
                            if has_profile || has_gamescope {
                                badges.insert(
                                    id,
                                    library_view::GameProfileBadges {
                                        has_profile,
                                        has_gamescope,
                                    },
                                );
                            }
                        }
                    }
                }
                (global, has_any_game_profile, badges)
            })
            .await
            .unwrap_or_default();

            let Some(c) = weak.upgrade() else {
                return;
            };
            if c.badge_refresh_seq.get() != seq {
                return;
            }
            let (global, has_any_game_profile, badges) = snapshot;
            let global_active = global.as_ref().is_some_and(|p| p.enabled);
            let count = if global_active {
                global
                    .as_ref()
                    .map_or(0, |p| p.env.len() + p.custom_env.len() + p.wrappers.len())
            } else {
                0
            };
            let gs_enabled = global_active
                && global
                    .as_ref()
                    .and_then(|p| p.gamescope.as_ref())
                    .is_some_and(|g| g.enabled == Some(true));
            let gs_defaults = global_active
                && global
                    .as_ref()
                    .and_then(|p| p.gamescope.as_ref())
                    .is_some_and(|g| !g.is_empty());
            c.library.set_global_profile_count(count);
            c.library
                .set_global_gamescope_status(gs_enabled, gs_defaults);
            c.library
                .set_onboarding_available(global.is_none() && !has_any_game_profile);
            c.library.set_profile_badges(badges);
            c.refresh_global_recommendations_bar(global.as_ref());
            if let Some(inst) = c.session.borrow().selected() {
                c.workspace_rail.refresh_profile_state(&inst.key);
                c.workspace_rail.refresh_gamescope_state(&inst.key);
            }
        });
    }
    fn collect_global_advice(
        &self,
    ) -> (
        gsa_launch::tweak_catalog::RelevanceContext,
        Option<String>,
        Vec<tweaks_view::DiscoveredGpuOption>,
        Option<HostWrappersDiagnostic>,
        tweaks_view::GlobalAdviceSummary,
    ) {
        let session = self.session.borrow();
        let total_games = session.installations().len();
        let reports: Vec<&ReportView> = session
            .installations()
            .iter()
            .filter_map(|inst| session.installation(&inst.key))
            .filter_map(|s| {
                s.viewed_result
                    .as_ref()
                    .and_then(|v| v.attempt().report())
                    .or_else(|| s.latest_attempt.as_ref().and_then(AttemptRecord::report))
            })
            .map(std::sync::Arc::as_ref)
            .collect();
        let rel = tweaks_view::aggregate_host_relevance(reports.iter().copied());
        let gpus = tweaks_view::aggregate_host_gpus(reports.iter().copied());
        let host_wrappers = reports
            .iter()
            .find_map(|r| r.diagnostics.system.wrappers.clone());
        let advice = tweaks_view::aggregate_global_recommendations(
            reports.iter().copied(),
            total_games,
            &self.ignored_rules.borrow(),
        );
        let summary = if rel.known_gpus {
            let mut vendors = Vec::new();
            if rel.has_nvidia {
                vendors.push("NVIDIA");
            }
            if rel.has_amd {
                vendors.push("AMD");
            }
            if rel.has_intel {
                vendors.push("Intel");
            }
            Some(format!(
                "Host GPU hints from assessed games: {}",
                vendors.join(" + ")
            ))
        } else {
            None
        };
        (rel, summary, gpus, host_wrappers, advice)
    }
    fn refresh_global_recommendations_bar(
        self: &Rc<Self>,
        saved_global: Option<&gsa_launch::launch_profile::GsaLaunchProfile>,
    ) {
        let seq = self.recs_refresh_seq.get().wrapping_add(1);
        self.recs_refresh_seq.set(seq);
        let (_, _, _, _, advice) = self.collect_global_advice();
        if let Some(g) = saved_global {
            let unapplied = advice.unapplied_items(Some(g));
            let names: Vec<String> = unapplied.iter().map(|a| a.item.name.clone()).collect();
            self.library
                .set_global_recommendations(unapplied.len(), advice.assessed_games, &names);
            return;
        }
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let loaded = gtk::gio::spawn_blocking(|| {
                gsa_launch::launch_profile::GsaProfileStore::from_environment()
                    .ok()
                    .and_then(|s| s.load_global().ok().flatten())
            })
            .await
            .ok()
            .flatten();
            let Some(c) = weak.upgrade() else {
                return;
            };
            if c.recs_refresh_seq.get() != seq {
                return;
            }
            let (_, _, _, _, fresh_advice) = c.collect_global_advice();
            let unapplied = fresh_advice.unapplied_items(loaded.as_ref());
            let names: Vec<String> = unapplied.iter().map(|a| a.item.name.clone()).collect();
            c.library.set_global_recommendations(
                unapplied.len(),
                fresh_advice.assessed_games,
                &names,
            );
        });
    }
    fn refresh_global_profile_page(&self) {
        let (host_rel, host_summary, host_gpus, host_wrappers, global_advice) =
            self.collect_global_advice();
        let initial_filter = match self.prefs.borrow().resolved_tweaks_filter() {
            tweaks_view::CatalogFilter::RecommendedAndActive => {
                tweaks_view::CatalogFilter::Compatible
            }
            other => other,
        };
        self.global_profile.refresh(
            host_rel,
            host_summary,
            host_gpus,
            host_wrappers,
            global_advice,
            initial_filter,
        );
    }
    fn open_global_profile(self: &Rc<Self>, tab: global_profile_view::GlobalProfileTab) {
        self.library.dismiss_narrow_sidebar();
        self.refresh_global_profile_page();
        self.global_profile.select_tab(tab);
        if self.visible_page_tag().as_deref() != Some("global-profile")
            && !self.page_in_stack("global-profile")
        {
            self.nav.push_by_tag("global-profile");
        }
    }
    fn show_detail(self: &Rc<Self>, content: detail_view::DetailContent) {
        let evidence_id = content.evidence_opt().map(|e| e.id.clone());
        if let Some(id) = &evidence_id {
            self.selected_item.replace(Some(id.clone()));
        }
        self.detail.show(&content, &self.window);
        if let Some(id) = evidence_id
            && let Some((key, Some(token))) = self.rendered.borrow().as_ref()
            && self
                .session
                .borrow()
                .installation(key)
                .and_then(|s| s.viewed_result.as_ref())
                .and_then(|v| v.attempt().report())
                .is_some_and(|r| r.can_recheck(&id))
        {
            let (weak, token, card) = (Rc::downgrade(self), *token, id);
            self.detail.offer_recheck(&self.assess, move || {
                if let Some(c) = weak.upgrade() {
                    c.submit_intent(SessionIntent::Recheck {
                        token,
                        card: card.clone(),
                    });
                }
            });
        }
    }
}
