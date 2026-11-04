//! Native presentation. Only owned workspace projections cross into widget properties.
mod attempt_view;
mod library_view;
use crate::workspace::*;
use adw::prelude::*;
use attempt_view::AttemptView;
use gtk::{accessible::Property, glib};
pub use library_view::LibraryView;
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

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
    let app = adw::Application::builder()
        .application_id("io.github.p1tcode.GameSetupAdvisor")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    // Retain the idle service until after the main loop, where joining is safe.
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
        controller.remove_source();
        if let Some(service) = controller.service.take() {
            // External application shutdown must not leave active collection detached.
            if let Err(_active_service) = service.finish_idle() {
                std::process::exit(i32::from(result));
            }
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
fn column() -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 16);
    box_.set_margin_top(24);
    box_.set_margin_bottom(24);
    box_.set_margin_start(24);
    box_.set_margin_end(24);
    box_
}
fn clear(box_: &gtk::Box) {
    while let Some(child) = box_.first_child() {
        box_.remove(&child);
    }
}
fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .hexpand(true)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build()
}

fn appearance() -> gtk::MenuButton {
    let menu = gtk::MenuButton::builder().label("Appearance").build();
    let popover = gtk::Popover::new();
    let content = column();
    content.append(&label(
        "Appearance changes apply to this session only.",
        "metadata",
    ));
    let manager = adw::StyleManager::default();
    manager.set_color_scheme(adw::ColorScheme::Default);
    let system = gtk::CheckButton::with_label("System");
    system.set_active(true);
    let light = gtk::CheckButton::with_label("Light");
    let dark = gtk::CheckButton::with_label("Dark");
    light.set_group(Some(&system));
    dark.set_group(Some(&system));
    for (choice, scheme) in [
        (&system, adw::ColorScheme::Default),
        (&light, adw::ColorScheme::ForceLight),
        (&dark, adw::ColorScheme::ForceDark),
    ] {
        content.append(choice);
        let manager = manager.clone();
        choice.connect_toggled(move |choice| {
            if choice.is_active() {
                manager.set_color_scheme(scheme);
            }
        });
    }
    let fallback = label(
        "System preference unavailable\nSystem is using the light fallback. Choose Light or Dark to override it.",
        "body",
    );
    fallback.set_visible(!manager.system_supports_color_schemes());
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
    popover.set_child(Some(&content));
    menu.set_popover(Some(&popover));
    menu
}

pub struct DesktopController {
    window: adw::ApplicationWindow,
    pages: gtk::Stack,
    library: LibraryView,
    identity: gtk::Label,
    availability: gtk::Label,
    outcome: gtk::Box,
    groups: gtk::Box,
    detail: gtk::Box,
    assess: gtk::Button,
    refresh: gtk::Button,
    attempt: AttemptView,
    library_attempt: AttemptView,
    workspace_scroll: gtk::ScrolledWindow,
    rendered: RefCell<Option<(String, AttemptToken)>>,
    summary: RefCell<String>,
    selected_item: RefCell<Option<String>>,
    service: RefCell<Option<WorkspaceService>>,
    session: RefCell<WorkspaceSession>,
    source: RefCell<Option<glib::SourceId>>,
    quit_dialog: RefCell<Option<adw::AlertDialog>>,
}
impl DesktopController {
    pub fn new(app: &adw::Application, backend: &str, fallback: bool) -> Rc<Self> {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(".gsa-workspace { font-size: 12pt; font-weight: 400; } .gsa-workspace label { line-height: 1.5; } .gsa-workspace .display { font-size: 21pt; font-weight: 600; line-height: 1.2; } .gsa-workspace .heading { font-size: 15pt; font-weight: 600; line-height: 1.2; } .gsa-workspace .metadata { font-size: 10.5pt; } .gsa-workspace button { min-height: 44px; min-width: 44px; } .gsa-workspace row { min-height: 64px; padding: 8px 16px; } .gsa-workspace .installations row { min-height: 72px; }");
        gtk::style_context_add_provider_for_display(
            &gtk::gdk::Display::default().expect("initialized display"),
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("GameSetupAdvisor")
            .default_width(1200)
            .default_height(800)
            .build();
        window.add_css_class("gsa-workspace");
        let shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let header = adw::HeaderBar::new();
        let back = gtk::Button::with_label("Library");
        let refresh = gtk::Button::with_label("Refresh library");
        let assess = gtk::Button::with_label("Assess");
        assess.add_css_class("suggested-action");
        assess.set_sensitive(false);
        header.pack_start(&back);
        header.pack_end(&appearance());
        shell.append(&header);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_margin_start(16);
        actions.set_margin_end(16);
        actions.append(&assess);
        actions.append(&refresh);
        shell.append(&actions);
        let backend_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        backend_box.set_margin_start(24);
        backend_box.set_margin_end(24);
        backend_box.append(&label(backend, "metadata"));
        if fallback {
            backend_box.append(&label(
                "Wayland could not be opened; using X11.",
                "metadata",
            ));
        }
        shell.append(&backend_box);
        let pages = gtk::Stack::new();
        pages.set_vexpand(true);
        let library = LibraryView::new();
        // Status is inside each reading scroller, never a tall pinned banner.
        let library_attempt = AttemptView::new();
        library.prepend_status(&library_attempt.root);
        pages.add_named(&library.root, Some("library"));
        let workspace = column();
        let identity = label("", "display");
        workspace.append(&identity);
        let availability = label("", "body");
        workspace.append(&availability);
        let attempt = AttemptView::new();
        workspace.append(&attempt.root);
        let outcome = gtk::Box::new(gtk::Orientation::Vertical, 8);
        outcome.set_widget_name("report-summary");
        workspace.append(&outcome);
        let groups = gtk::Box::new(gtk::Orientation::Vertical, 24);
        workspace.append(&groups);
        let detail = gtk::Box::new(gtk::Orientation::Vertical, 8);
        workspace.append(&detail);
        let workspace_scroll = scroll(&workspace);
        pages.add_named(&workspace_scroll, Some("workspace"));
        pages.set_visible_child_name("library");
        shell.append(&pages);
        window.set_content(Some(&shell));
        let controller = Rc::new(Self {
            window,
            pages,
            library,
            identity,
            availability,
            outcome,
            groups,
            detail,
            assess,
            refresh,
            attempt,
            library_attempt,
            workspace_scroll,
            rendered: RefCell::new(None),
            summary: RefCell::new(String::new()),
            selected_item: RefCell::new(None),
            service: RefCell::new(WorkspaceService::spawn().ok()),
            session: RefCell::new(WorkspaceSession::default()),
            source: RefCell::new(None),
            quit_dialog: RefCell::new(None),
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
                    c.pages.set_visible_child_name("workspace");
                }
            });
        }
        let weak = Rc::downgrade(&controller);
        controller.assess.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.submit(false);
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
                c.remember_reading();
                c.pages.set_visible_child_name("library");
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
        let c = controller.clone();
        controller.source.replace(Some(glib::timeout_add_local(
            Duration::from_millis(30),
            move || {
                c.drain();
                glib::ControlFlow::Continue
            },
        )));
        controller.window.present();
        controller.submit(true);
        controller
    }
    fn remove_source(&self) {
        if let Some(source) = self.source.take() {
            source.remove();
        }
    }
    fn request_close(self: &Rc<Self>) -> glib::Propagation {
        if self.quit_dialog.borrow().is_some() {
            // Repeated close/Ctrl+Q cannot stack confirmations or bypass the first.
            return glib::Propagation::Stop;
        }
        let active = self.session.borrow().active().cloned();
        let Some(active) = active else {
            self.remove_source();
            return glib::Propagation::Proceed;
        };
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window).map(|w| w.downgrade());
        let dialog = attempt_view::quit_confirmation(matches!(active, JobRequest::Discover { .. }));
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, response| {
            if response == "quit" {
                if let Some(c) = weak.upgrade() {
                    c.remove_source();
                }
                // End the PROCESS, not just GTK or a receiver. Rust Drop does not
                // run here. The existing child PDEATHSIG/parent-identity boundary
                // terminates inspection; the exiting parent does not reap it.
                std::process::exit(0);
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
        glib::Propagation::Stop
    }
    fn prepare(self: &Rc<Self>, installation: InstallationView) {
        self.identity.set_label(&installation.label());
        self.render_workspace();
        self.render_attempts();
        self.pages.set_visible_child_name("workspace");
        self.identity.set_focusable(true);
        self.identity.grab_focus();
        self.sensitivity();
    }
    fn sensitivity(&self) {
        let session = self.session.borrow().clone();
        let idle = !session.busy();
        self.assess.set_sensitive(idle && session.can_assess());
        let retry = session.retryable();
        self.assess
            .set_label(if retry { "Retry" } else { "Assess" });
        if let Some(installation) = session.selected() {
            self.assess
                .update_property(&[Property::Description(&if retry {
                    installation.retry_description()
                } else {
                    installation.assess_description()
                })]);
        }
        self.refresh.set_sensitive(!session.busy());
        let unavailable = session
            .selected()
            .is_some_and(|row| !session.available(&row.key));
        self.availability.set_visible(unavailable);
        self.availability.set_label(if unavailable { "Installation unavailable\nChoose Refresh library and select the installation again. Your earlier result, if shown, is unchanged." } else { "" });
    }
    fn render_library(&self) {
        // GTK may synchronously emit focus signals while rows are reconciled.
        // Never hold the reducer's RefCell borrow across widget mutations.
        let snapshot = self.session.borrow().clone();
        self.library.render(&snapshot);
    }
    fn submit(self: &Rc<Self>, discover: bool) {
        self.remember_reading();
        let retry = self.session.borrow().retryable();
        let Some(request) = self.session.borrow_mut().intent(if discover {
            SessionIntent::Refresh
        } else if retry {
            SessionIntent::Retry
        } else {
            SessionIntent::Assess
        }) else {
            return;
        };
        // Spawn/disconnection recovery is explicit, never an automatic retry.
        if self.service.borrow().is_none() {
            self.service.replace(WorkspaceService::spawn().ok());
        }
        let result = self
            .service
            .borrow_mut()
            .as_mut()
            .ok_or(ServiceError::Failed)
            .and_then(|s| s.try_submit(request));
        if let Err(error) = result {
            self.session.borrow_mut().fail_active(error);
            self.render_library();
        }
        self.render_attempts();
        self.render_workspace();
        self.sensitivity();
        if discover {
            self.render_library();
        }
    }
    fn drain_progress(&self) {
        let event = self
            .service
            .borrow()
            .as_ref()
            .and_then(WorkspaceService::take_progress);
        let changed = event.is_some_and(|event| self.session.borrow_mut().apply_progress(event));
        let ticked = self.session.borrow_mut().tick(Instant::now()).is_some();
        if changed || ticked {
            self.render_attempts();
        }
    }
    fn drain(self: &Rc<Self>) {
        // Terminal delivery is checked first, never queued behind stage/timer work.
        let result = self
            .service
            .borrow_mut()
            .as_mut()
            .map(WorkspaceService::try_recv);
        let event = match result {
            Some(Ok(Some(event))) => event,
            Some(Ok(None)) | None => {
                self.drain_progress();
                return;
            }
            Some(Err(error)) => {
                if self.session.borrow().busy() {
                    self.session.borrow_mut().fail_active(error);
                    self.render_library();
                }
                self.service.take();
                self.render_workspace();
                self.render_attempts();
                self.sensitivity();
                return;
            }
        };
        match event {
            JobEvent::Discovered { token, result } => {
                if self.session.borrow().active() != Some(&JobRequest::Discover { token }) {
                    return;
                }
                let initial = self.session.borrow().discovery().is_none();
                let library_had_focus = gtk::prelude::GtkWindowExt::focus(&self.window)
                    .is_some_and(|focus| focus.is_ancestor(&self.library.root));
                self.session
                    .borrow_mut()
                    .apply(JobEvent::Discovered { token, result });
                self.render_library();
                if self.session.borrow().library_visible() && (initial || library_had_focus) {
                    let anchor = self.session.borrow().library_anchor();
                    self.library.restore(&anchor);
                }
            }
            JobEvent::Finished { token, key, result } => {
                if self.session.borrow().active()
                    != Some(&JobRequest::Assess {
                        token,
                        key: key.clone(),
                    })
                {
                    return;
                }
                self.session.borrow_mut().apply(JobEvent::Finished {
                    token,
                    key: key.clone(),
                    result,
                });
            }
        }
        self.render_workspace();
        self.render_attempts();
        self.sensitivity();
    }
    fn render_attempts(&self) {
        let session = self.session.borrow().clone();
        self.attempt.render(&session, false);
        self.library_attempt.render(&session, true);
    }
    fn remember_reading(&self) {
        if self.session.borrow().library_visible() {
            return;
        }
        let rendered = self.rendered.borrow().clone();
        if let Some((_, token)) = rendered {
            self.session
                .borrow_mut()
                .intent(SessionIntent::RememberResult {
                    token,
                    anchor: ResultAnchor {
                        item: self.selected_item.borrow().clone(),
                        scroll_y: self.workspace_scroll.vadjustment().value(),
                    },
                });
        }
    }
    fn render_workspace(self: &Rc<Self>) {
        let session = self.session.borrow().clone();
        let Some(installation) = session.selected() else {
            return;
        };
        self.identity.set_label(&installation.label());
        let state = session.installation(&installation.key);
        let summary = attempt_view::summary_text(state);
        if *self.summary.borrow() != summary {
            attempt_view::render_summary(&self.outcome, &summary);
            self.summary.replace(summary);
        }
        let viewed = state.and_then(|state| state.viewed_result.as_ref());
        let next = viewed.map(|view| (installation.key.clone(), view.attempt().token));
        if *self.rendered.borrow() == next {
            return;
        }
        self.rendered.replace(next);
        self.selected_item.take();
        clear(&self.groups);
        clear(&self.detail);
        if let Some(view) = viewed {
            let report = view.attempt().report().expect("viewed report");
            self.report(report);
            self.groups
                .set_widget_name(if matches!(view, ViewedResult::AttemptEvidence(_)) {
                    "attempt-evidence"
                } else {
                    "setup-groups"
                });
            if let Some(state) = state {
                if let Some(item) = &state.view_anchor.item {
                    for row in report
                        .groups
                        .iter()
                        .flat_map(|group| group.findings.iter().chain(&group.evidence))
                    {
                        if &row.id == item {
                            self.show_evidence(row);
                            break;
                        }
                    }
                    for gap in report
                        .groups
                        .iter()
                        .flat_map(|group| &group.gaps)
                        .chain(&report.report_wide)
                    {
                        let row = gap.row(&report.installation, report.token);
                        if &row.id == item {
                            self.show_evidence(&row);
                            break;
                        }
                    }
                }
                self.workspace_scroll
                    .vadjustment()
                    .set_value(state.view_anchor.scroll_y);
            }
        }
    }
    fn report(self: &Rc<Self>, view: &ReportView) {
        clear(&self.groups);
        clear(&self.detail);
        for group in &view.groups {
            let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
            section.set_widget_name(&format!("setup-{:?}", group.area));
            section.append(&label(group.title, "heading"));
            section.append(&label(
                &format!(
                    "{} findings · {} available evidence · {} recorded gaps",
                    group.findings.len(),
                    group.evidence.len(),
                    group.gaps.len()
                ),
                "metadata",
            ));
            if group.findings.is_empty() {
                section.append(&label(EMPTY_FINDINGS, "body"));
                section.append(&label(FINDING_LIMIT, "metadata"));
            }
            if group.evidence.is_empty() {
                section.append(&label(EMPTY_EVIDENCE, "body"));
                section.append(&label(EVIDENCE_LIMIT, "metadata"));
            }
            if group.gaps.is_empty() {
                section.append(&label(EMPTY_GAPS, "body"));
                section.append(&label(GAP_LIMIT, "metadata"));
            }
            let list = gtk::ListBox::new();
            for row in group.findings.iter().chain(&group.evidence) {
                self.append_row(&list, row.clone());
            }
            for gap in &group.gaps {
                self.append_row(&list, gap.row(&view.installation, view.token));
            }
            section.append(&list);
            self.groups.append(&section);
        }
        let limits = gtk::Box::new(gtk::Orientation::Vertical, 8);
        limits.append(&label("Report-wide limits", "heading"));
        if view.report_wide.is_empty() {
            limits.append(&label(EMPTY_GAPS, "body"));
        }
        limits.append(&label(GAP_LIMIT, "metadata"));
        let list = gtk::ListBox::new();
        for gap in &view.report_wide {
            self.append_row(&list, gap.row(&view.installation, view.token));
        }
        limits.append(&list);
        self.groups.append(&limits);
        self.detail
            .append(&label("Select a finding or gap", "heading"));
        self.detail.append(&label(
            "Open an item from the overview to read its explanation and available evidence.",
            "body",
        ));
    }
    fn append_row(self: &Rc<Self>, list: &gtk::ListBox, evidence: EvidenceRow) {
        let row = gtk::ListBoxRow::new();
        row.set_widget_name(&evidence.id);
        let button = gtk::Button::new();
        button.set_has_frame(false);
        button.set_child(Some(&label(&evidence.title, "body")));
        button.update_property(&[Property::Label(&evidence.title)]);
        row.set_child(Some(&button));
        row.update_property(&[Property::Label(&evidence.title)]);
        let weak = Rc::downgrade(self);
        let clicked_evidence = evidence.clone();
        button.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.show_evidence(&clicked_evidence);
            }
        });
        let weak = Rc::downgrade(self);
        row.connect_activate(move |_| {
            if let Some(c) = weak.upgrade() {
                c.show_evidence(&evidence);
            }
        });
        list.append(&row);
    }
    fn show_evidence(&self, evidence: &EvidenceRow) {
        self.selected_item.replace(Some(evidence.id.clone()));
        clear(&self.detail);
        self.detail.append(&label(&evidence.title, "heading"));
        for fact in &evidence.facts {
            let text = label(fact, "metadata");
            text.set_selectable(true);
            self.detail.append(&text);
        }
    }
}
