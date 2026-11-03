//! Native presentation. Only owned workspace projections cross into widget properties.
use crate::workspace::*;
use adw::prelude::*;
use gtk::{
    accessible::{Property, State},
    glib,
};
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
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        DesktopController::new(app, label, fallback);
    });
    app.run_with_args::<&str>(&[])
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

pub struct DesktopController {
    window: adw::ApplicationWindow,
    pages: gtk::Stack,
    library: gtk::ListView,
    library_model: gtk::gio::ListStore,
    library_status: gtk::Label,
    library_limits: gtk::Box,
    identity: gtk::Label,
    outcome: gtk::Box,
    groups: gtk::Box,
    detail: gtk::Box,
    assess: gtk::Button,
    refresh: gtk::Button,
    attempt_panel: gtk::Box,
    attempt_owner: gtk::Label,
    stage: gtk::Label,
    elapsed: gtk::Label,
    spinner: gtk::Spinner,
    progress: RefCell<Option<AttemptProgress>>,
    service: RefCell<Option<WorkspaceService>>,
    selected: RefCell<Option<InstallationView>>,
    active: RefCell<Option<(AttemptToken, Option<String>)>>,
    report_view: RefCell<Option<ReportView>>,
    next: RefCell<u64>,
    source: RefCell<Option<glib::SourceId>>,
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
        header.pack_end(&assess);
        header.pack_end(&refresh);
        shell.append(&header);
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
        // One shared attempt surface stays attributable even on the library page.
        let attempt_panel = gtk::Box::new(gtk::Orientation::Vertical, 4);
        attempt_panel.set_widget_name("attempt-status");
        attempt_panel.set_margin_start(24);
        attempt_panel.set_margin_end(24);
        let attempt_owner = label("", "metadata");
        attempt_panel.append(&attempt_owner);
        let stage_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let spinner = gtk::Spinner::new();
        stage_row.append(&spinner);
        let stage = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .accessible_role(gtk::AccessibleRole::Status)
            .build();
        stage.add_css_class("metadata");
        stage_row.append(&stage);
        attempt_panel.append(&stage_row);
        // A separate ordinary label, outside the status node: ticks are not announcements.
        let elapsed = label("Elapsed 00:00", "metadata");
        attempt_panel.append(&elapsed);
        attempt_panel.set_visible(false);
        shell.append(&attempt_panel);
        let pages = gtk::Stack::new();
        pages.set_vexpand(true);
        let library_page = column();
        library_page.append(&label("Game library", "display"));
        let library_status = label("Starting discovery…", "heading");
        library_page.append(&library_status);
        let library_model = gtk::gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::builder()
            .model(&library_model)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            // Native Space/Enter and AT-SPI click, with arrow traversal owned by ListView.
            item.set_focusable(false);
            let button = gtk::Button::new();
            button.set_has_frame(false);
            button.set_child(Some(&label("", "body")));
            button.set_action_name(Some("list.activate-item"));
            item.set_child(Some(&button));
        });
        factory.connect_bind(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            let object = item
                .item()
                .and_downcast::<glib::BoxedAnyObject>()
                .expect("installation");
            let installation = object.borrow::<InstallationView>();
            let button = item
                .child()
                .and_downcast::<gtk::Button>()
                .expect("row button");
            let text = installation.label();
            button
                .child()
                .and_downcast::<gtk::Label>()
                .expect("row label")
                .set_label(&text);
            button.update_property(&[Property::Label(&text)]);
            button.set_action_target_value(Some(&item.position().to_variant()));
        });
        let library = gtk::ListView::new(Some(selection), Some(factory));
        library.set_single_click_activate(true);
        library.set_show_separators(true);
        library.add_css_class("installations");
        library_page.append(&library);
        let library_limits = gtk::Box::new(gtk::Orientation::Vertical, 8);
        library_page.append(&library_limits);
        pages.add_named(&scroll(&library_page), Some("library"));
        let workspace = column();
        let identity = label("", "display");
        workspace.append(&identity);
        let outcome = gtk::Box::new(gtk::Orientation::Vertical, 8);
        workspace.append(&outcome);
        let groups = gtk::Box::new(gtk::Orientation::Vertical, 24);
        workspace.append(&groups);
        let detail = gtk::Box::new(gtk::Orientation::Vertical, 8);
        workspace.append(&detail);
        pages.add_named(&scroll(&workspace), Some("workspace"));
        pages.set_visible_child_name("library");
        shell.append(&pages);
        window.set_content(Some(&shell));
        let controller = Rc::new(Self {
            window,
            pages,
            library,
            library_model,
            library_status,
            library_limits,
            identity,
            outcome,
            groups,
            detail,
            assess,
            refresh,
            attempt_panel,
            attempt_owner,
            stage,
            elapsed,
            spinner,
            progress: RefCell::new(None),
            service: RefCell::new(WorkspaceService::spawn().ok()),
            selected: RefCell::new(None),
            active: RefCell::new(None),
            report_view: RefCell::new(None),
            next: RefCell::new(0),
            source: RefCell::new(None),
        });
        let weak = Rc::downgrade(&controller);
        controller.library.connect_activate(move |_, position| {
            if let Some(c) = weak.upgrade()
                && let Some(object) = c
                    .library_model
                    .item(position)
                    .and_downcast::<glib::BoxedAnyObject>()
            {
                // Position is only a lookup; selection and job ownership use the full key.
                let installation = object.borrow::<InstallationView>().clone();
                c.prepare(installation);
            }
        });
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
                c.pages.set_visible_child_name("library");
            }
        });
        let weak = Rc::downgrade(&controller);
        controller.window.connect_close_request(move |window| {
            let Some(c) = weak.upgrade() else { return glib::Propagation::Proceed; };
            if c.active.borrow().is_some() {
                let dialog = adw::AlertDialog::builder().heading("Quit during assessment?")
                    .body("Quitting discards the active attempt and clears results kept only in this session. Game and launcher settings are not changed.")
                    .default_response("keep").close_response("keep").build();
                dialog.add_responses(&[("keep", "Keep assessing"), ("quit", "Quit application")]);
                dialog.set_response_appearance("quit", adw::ResponseAppearance::Destructive);
                let app = window.application();
                dialog.connect_response(None, move |_, response| { if response == "quit" && let Some(app) = &app { app.quit(); } });
                dialog.present(Some(window));
                glib::Propagation::Stop
            } else {
                if let Some(source) = c.source.borrow_mut().take() { source.remove(); }
                glib::Propagation::Proceed
            }
        });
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
    fn prepare(&self, installation: InstallationView) {
        self.identity.set_label(&installation.label());
        self.assess
            .update_property(&[Property::Description(&installation.assess_description())]);
        self.selected.replace(Some(installation));
        self.report_view.take();
        clear(&self.outcome);
        clear(&self.detail);
        clear(&self.groups);
        self.outcome.append(&label("Ready to assess", "heading"));
        self.outcome.append(&label("Read the available setup evidence without changing game, launcher or system settings. Choose Assess to begin.", "body"));
        self.pages.set_visible_child_name("workspace");
        self.identity.set_focusable(true);
        self.identity.grab_focus();
        self.sensitivity();
    }
    fn sensitivity(&self) {
        let idle = self.active.borrow().is_none() && self.service.borrow().is_some();
        self.assess
            .set_sensitive(idle && self.selected.borrow().is_some());
        self.refresh.set_sensitive(idle);
    }
    fn submit(&self, discover: bool) {
        if self.active.borrow().is_some() {
            return;
        }
        let Some(next) = self.next.borrow().checked_add(1) else {
            return;
        };
        self.next.replace(next);
        let token = AttemptToken(next);
        let key = if discover {
            None
        } else {
            self.selected.borrow().as_ref().map(|i| i.key.clone())
        };
        let request = if discover {
            JobRequest::Discover { token }
        } else if let Some(key) = &key {
            JobRequest::Assess {
                token,
                key: key.clone(),
            }
        } else {
            return;
        };
        let started = Instant::now();
        let result = self
            .service
            .borrow_mut()
            .as_mut()
            .ok_or(ServiceError::Failed)
            .and_then(|s| s.try_submit(request));
        if let Err(error) = result {
            self.library_status.set_label(error.message());
            return;
        }
        self.progress
            .replace(Some(AttemptProgress::new(token, key.clone(), started)));
        self.attempt_owner.set_label(&if discover {
            "Library discovery".into()
        } else {
            self.selected
                .borrow()
                .as_ref()
                .expect("submitted installation")
                .label()
        });
        self.stage_label(if discover {
            "Starting discovery…"
        } else {
            "Starting assessment…"
        });
        self.elapsed.set_label("Elapsed 00:00");
        self.spinner.set_visible(true);
        self.spinner.start();
        self.spinner.update_state(&[State::Busy(true)]);
        self.attempt_panel.set_visible(true);
        self.active.replace(Some((token, key)));
        self.sensitivity();
        if discover {
            self.library_status.set_label("Starting discovery…");
        } else {
            clear(&self.outcome);
        }
    }
    fn stage_label(&self, text: &str) {
        self.stage.set_label(text);
        self.stage.update_property(&[Property::Label(text)]);
    }
    fn drain_progress(&self) {
        let event = self
            .service
            .borrow()
            .as_ref()
            .and_then(WorkspaceService::take_progress);
        let mut progress = self.progress.borrow_mut();
        if let Some(progress) = progress.as_mut() {
            if let Some(event) = event
                && progress.apply(event)
            {
                self.stage_label(progress.stage_label());
                if self
                    .active
                    .borrow()
                    .as_ref()
                    .is_some_and(|(_, key)| key.is_none())
                {
                    self.library_status.set_label(progress.stage_label());
                }
            }
            if let Some(elapsed) = progress.tick(Instant::now()) {
                self.elapsed.set_label(&elapsed);
            }
        }
    }
    fn finish_progress(&self, outcome: &str) {
        if let Some(progress) = self.progress.borrow_mut().as_mut() {
            self.elapsed.set_label(&progress.finish(Instant::now()));
        }
        self.spinner.stop();
        self.spinner.update_state(&[State::Busy(false)]);
        self.spinner.set_visible(false);
        self.stage_label(outcome);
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
                self.finish_progress("Assessment failed");
                self.active.take();
                self.service.take();
                clear(&self.outcome);
                self.outcome.append(&label("Assessment failed", "heading"));
                self.outcome.append(&label(error.message(), "body"));
                self.sensitivity();
                return;
            }
        };
        match event {
            JobEvent::Discovered { token, result } => {
                if self.active.borrow().as_ref() != Some(&(token, None)) {
                    return;
                }
                self.finish_progress(if result.is_ok() {
                    "Library discovery finished"
                } else {
                    "Could not load the game library"
                });
                self.active.take();
                match result {
                    Ok(view) => {
                        self.library_model.remove_all();
                        for installation in &view.installations {
                            self.library_model
                                .append(&glib::BoxedAnyObject::new(installation.clone()));
                        }
                        self.library_status
                            .set_label(&match view.installations.len() {
                                0 => "No games discovered".into(),
                                1 => "1 installation".into(),
                                n => format!("{n} installations"),
                            });
                        clear(&self.library_limits);
                        for limit in view.limits {
                            self.library_limits.append(&label(&limit, "metadata"));
                        }
                    }
                    Err(_) => self.library_status.set_label(
                        "Could not load the game library. Choose Refresh library to try again.",
                    ),
                }
            }
            JobEvent::Finished { token, key, result } => {
                if self.active.borrow().as_ref() != Some(&(token, Some(key.clone()))) {
                    return;
                }
                self.finish_progress(
                    result
                        .as_ref()
                        .map_or("Assessment failed", |view| view.status),
                );
                self.active.take();
                if self
                    .selected
                    .borrow()
                    .as_ref()
                    .is_some_and(|i| i.key == key)
                {
                    clear(&self.outcome);
                    match result {
                        Ok(view) => self.report(*view),
                        Err(error) => {
                            self.outcome.append(&label("Assessment failed", "heading"));
                            self.outcome.append(&label(error.message(), "body"));
                        }
                    }
                }
            }
        }
        self.sensitivity();
    }
    fn report(self: &Rc<Self>, view: ReportView) {
        self.identity.set_label(&view.installation.label());
        self.outcome.append(&label(view.status, "heading"));
        self.outcome.append(&label(view.explanation, "body"));
        self.outcome.append(&label(view.guard, "metadata"));
        self.outcome.append(&label(
            "Monitoring completion does not establish complete assessment coverage.",
            "metadata",
        ));
        self.outcome.append(&label("This view shows existing assessment data only. Whole-setup assessment is not yet available.", "body"));
        if let Some(recovery) = view.recovery {
            self.outcome.append(&label(recovery, "body"));
        }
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
        self.report_view.replace(Some(view));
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
        clear(&self.detail);
        self.detail.append(&label(&evidence.title, "heading"));
        for fact in &evidence.facts {
            let text = label(fact, "metadata");
            text.set_selectable(true);
            self.detail.append(&text);
        }
    }
}
