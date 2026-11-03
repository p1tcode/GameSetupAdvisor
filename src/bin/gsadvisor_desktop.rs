//! Native entry. The self-reexecuted inspector must never initialize a display.
fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments
        .first()
        .is_some_and(|arg| arg == gamesetupadvisor::inspection::worker::WORKER_FLAG)
    {
        let Some(arguments) = arguments[1..]
            .iter()
            .map(|arg| arg.to_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
        else {
            std::process::exit(1);
        };
        std::process::exit(gamesetupadvisor::inspection::worker::entry(&arguments));
    }
    std::panic::set_hook(Box::new(|_| eprintln!("Desktop operation failed.")));
    if !arguments.is_empty() {
        eprintln!("Invalid desktop arguments.");
        std::process::exit(2);
    }
    std::process::exit(desktop::run().into());
}

// The tracer proves these real seams before they move to the library workspace.
mod workspace {
    use gamesetupadvisor::{
        collection::{
            self, AutomaticReport, CollectionIssue, Game, GameSummary, InstallationKind, Instance,
            Launcher,
        },
        guard::{GuardReason, GuardState},
        inspection::PeFormat,
        model::AnalysisStatus,
    };
    use std::{panic::AssertUnwindSafe, sync::mpsc, thread};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct AttemptToken(pub u64);

    pub enum JobRequest {
        Discover { token: AttemptToken },
        Assess { token: AttemptToken, key: String },
    }
    pub enum JobEvent {
        Discovered {
            token: AttemptToken,
            result: Result<DiscoveryView, ServiceError>,
        },
        Finished {
            token: AttemptToken,
            key: String,
            result: Result<ReportView, ServiceError>,
        },
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ServiceError {
        Busy,
        Unavailable,
        Failed,
    }
    impl ServiceError {
        pub fn message(self) -> &'static str {
            match self {
                Self::Busy => "Wait for this operation to finish before starting another.",
                Self::Unavailable => {
                    "Installation unavailable. Choose Refresh library and select the installation again."
                }
                Self::Failed => {
                    "The assessment could not finish. Try again. If it fails again, restart the application."
                }
            }
        }
    }

    #[derive(Clone, Debug)]
    pub struct InstallationView {
        pub key: String,
        pub title: String,
        pub launcher: &'static str,
        pub kind: &'static str,
    }
    impl InstallationView {
        pub fn from_summary(game: &GameSummary, instance: &Instance) -> Option<Self> {
            // Only the collector's full opaque key grammar may enter a native property.
            let prefix = if instance.launcher == Launcher::Manual {
                "manual"
            } else {
                collection::INSTANCE_IDS
                    .iter()
                    .copied()
                    .find(|id| *id == instance.id)?
            };
            let tail = game.key.strip_prefix(&format!("{prefix}-"))?;
            let hash = if instance.launcher == Launcher::Steam {
                let (id, hash) = tail.split_once('-')?;
                if id.is_empty() || id.len() > 12 || !id.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                hash
            } else {
                tail
            };
            if hash.len() != 12
                || !hash
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return None;
            }
            let title = if game.title.is_empty()
                || game.title.len() > 160
                || game
                    .title
                    .chars()
                    .any(|c| c.is_control() || "/\\@$=".contains(c))
            {
                "Unnamed game".into()
            } else {
                game.title.clone()
            };
            Some(Self {
                key: game.key.clone(),
                title,
                launcher: match instance.launcher {
                    Launcher::Steam => "Steam",
                    Launcher::Faugus => "Faugus",
                    Launcher::Lutris => "Lutris",
                    Launcher::Heroic => "Heroic",
                    Launcher::Manual => "Manual",
                },
                kind: match instance.installation {
                    InstallationKind::Native => "Native",
                    InstallationKind::Flatpak => "Flatpak",
                    InstallationKind::Manual => "Manual",
                },
            })
        }
        pub fn label(&self) -> String {
            format!(
                "{} · {} · {} · {}",
                self.title, self.launcher, self.kind, self.key
            )
        }
        pub fn assess_description(&self) -> String {
            format!(
                "Assess {}, {}, installation {}",
                self.title, self.launcher, self.key
            )
        }
    }
    pub struct DiscoveryView {
        pub installations: Vec<InstallationView>,
        pub limits: Vec<String>,
    }
    #[derive(Clone, Debug)]
    pub struct EvidenceRow {
        pub id: String,
        pub title: String,
        pub facts: Vec<String>,
    }
    #[derive(Debug)]
    pub struct GroupView {
        pub title: &'static str,
        pub findings: Vec<EvidenceRow>,
        pub evidence: Vec<EvidenceRow>,
        pub gaps: Vec<GapView>,
    }
    #[derive(Debug)]
    pub struct GapView {
        pub index: usize,
        pub area: collection::Area,
        pub source: String,
        pub issue: CollectionIssue,
    }
    pub struct ReportView {
        pub installation: InstallationView,
        pub status: &'static str,
        pub explanation: &'static str,
        pub guard: &'static str,
        pub recovery: Option<&'static str>,
        pub limits: Vec<String>,
        pub binaries: Vec<EvidenceRow>,
        pub groups: Vec<GroupView>,
        pub report_wide: Vec<GapView>,
        // Captured typed result stays private to workspace, never widget input.
        _captured: Box<AutomaticReport>,
    }
    impl ReportView {
        pub fn project(report: AutomaticReport, token: AttemptToken) -> Result<Self, ServiceError> {
            let installation = InstallationView::from_summary(&report.game, &report.integration)
                .ok_or(ServiceError::Unavailable)?;
            let (status, explanation) = match report.status {
                AnalysisStatus::Partial => (
                    "Partial result",
                    "Some evidence or assessment coverage is unavailable. Review the gaps in each setup area.",
                ),
                AnalysisStatus::Completed => (
                    "Assessment finished",
                    "This result contains the assessment returned for this installation. Review its evidence and limits.",
                ),
                AnalysisStatus::Blocked => {
                    ("Assessment blocked", "Collection could not start safely.")
                }
                AnalysisStatus::Aborted => (
                    "Assessment aborted",
                    "Collection stopped before it could finish safely. Advice from this attempt is withheld.",
                ),
                AnalysisStatus::Failed => (
                    "Assessment failed",
                    "The assessment could not finish. Try again. If it fails again, restart the application.",
                ),
            };
            let guard = match report.guard.state {
                GuardState::Ready => "Guard: Ready",
                GuardState::Preflight => "Guard: Preflight",
                GuardState::Monitoring => "Guard: Monitoring",
                GuardState::Inspecting => "Guard: Inspecting",
                GuardState::Completed => "Guard: Monitoring completed",
                GuardState::Blocked => "Guard: Blocked",
                GuardState::Aborted => "Guard: Aborted",
                GuardState::Failed => "Guard: Failed",
            };
            let recovery = report.guard.reason.map(|reason| match reason {
                GuardReason::TargetRunning => "The selected game is running. Close the game, then try again.",
                GuardReason::MissingInsight => "Process visibility is incomplete, so collection cannot safely continue. Check that the application can inspect processes for your user, then try again.",
                GuardReason::HostVisibility => "Collection is unavailable in this launch environment. Open the installed application directly as your normal user, outside a container, then try again.",
                GuardReason::MonitorStale => "Game monitoring stopped updating, so collection stopped. Start a new guarded attempt. Advice from this attempt is withheld.",
                GuardReason::InvalidTarget => "The selected installation could not be validated. Choose Refresh library and select it again.",
            });
            let binaries = report
                .binaries
                .iter()
                .map(|binary| {
                    let result = &binary.result;
                    let mut facts = Vec::new();
                    if result.issue.is_none()
                        && let (Some(evidence), Some(digest)) = (&result.evidence, &result.sha256)
                    {
                        facts.push(format!(
                            "Format: {}",
                            match evidence.format {
                                PeFormat::Pe32 => "PE32",
                                PeFormat::Pe32Plus => "PE32+",
                            }
                        ));
                        // Digest's serde contract is a validated, fixed-length public scalar.
                        if let Ok(serde_json::Value::String(hash)) = serde_json::to_value(digest) {
                            facts.push(format!("SHA-256: {hash}"));
                        }
                        facts.push("Evidence: Included · Origin: Binary inspection".into());
                        facts.push("Actual runtime use: Unknown".into());
                        facts.push(
                            "Configured use: Unknown · Exact component identity: Unknown".into(),
                        );
                    } else {
                        facts.push("Static evidence unavailable for this file.".into());
                    }
                    EvidenceRow {
                        id: format!("{}:{}:binary:{}", installation.key, token.0, result.slot),
                        title: format!("Static binary · file {}", result.slot),
                        facts,
                    }
                })
                .collect();
            Ok(Self {
                installation,
                status,
                explanation,
                guard,
                recovery,
                limits: report
                    .coverage
                    .iter()
                    .map(|gap| format!("{:?}: {}", gap.area, issue_text(gap.issue)))
                    .collect(),
                binaries,
                groups: Vec::new(),
                report_wide: Vec::new(),
                _captured: Box::new(report),
            })
        }
    }
    pub fn issue_text(issue: CollectionIssue) -> &'static str {
        match issue {
            CollectionIssue::Missing => "Source not present",
            CollectionIssue::Unreadable => "Source could not be read",
            CollectionIssue::UnsafePath => "Source did not meet read-only boundary requirements",
            CollectionIssue::Changed => "Source changed during collection",
            CollectionIssue::TooLarge => "Source exceeds the size limit",
            CollectionIssue::Limit => "Collection limit reached",
            CollectionIssue::SelectionLimit => "File-selection limit reached",
            CollectionIssue::UnsupportedFormat => "Format is outside the supported parser subset",
            CollectionIssue::Cancelled => "Collection stopped by the process guard",
            CollectionIssue::Ambiguous => "Sources are conflicting or ambiguous",
            CollectionIssue::UnknownVersion => "Version could not be established",
            CollectionIssue::UnsupportedChain => "Launch chain could not be fully interpreted",
            CollectionIssue::NotCollected => "Not collected in the current scope",
            CollectionIssue::RuntimeUnknown => "Actual runtime use is unknown",
            CollectionIssue::ComponentIdentityUnknown => {
                "Exact component family or revision is unknown"
            }
            CollectionIssue::LauncherChainsUnverified => {
                "Real launcher startup detection still needs validation"
            }
        }
    }

    /// Admission remains occupied until the one terminal event is consumed.
    /// A size-one queue alone would allow a second request while the first runs.
    pub struct WorkspaceService {
        requests: mpsc::SyncSender<JobRequest>,
        events: mpsc::Receiver<JobEvent>,
        busy: bool,
    }
    impl WorkspaceService {
        pub fn spawn() -> Result<Self, ServiceError> {
            let (requests, receiver) = mpsc::sync_channel(1);
            let (sender, events) = mpsc::sync_channel(1);
            thread::Builder::new()
                .name("workspace".into())
                .spawn(move || {
                    let mut games: Vec<Game> = Vec::new();
                    while let Ok(request) = receiver.recv() {
                        let event = match request {
                            JobRequest::Discover { token } => {
                                let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                                    let (found, report) =
                                        collection::discover().map_err(|_| ServiceError::Failed)?;
                                    let mut installations: Vec<_> = report
                                        .games
                                        .iter()
                                        .filter_map(|game| {
                                            report
                                                .instances
                                                .iter()
                                                .find(|instance| instance.id == game.instance)
                                                .and_then(|instance| {
                                                    InstallationView::from_summary(game, instance)
                                                })
                                        })
                                        .collect();
                                    installations.sort_by_key(|i| {
                                        (i.title.clone(), i.launcher, i.kind, i.key.clone())
                                    });
                                    let limits = report
                                        .coverage
                                        .iter()
                                        .map(|gap| {
                                            format!("{:?}: {}", gap.area, issue_text(gap.issue))
                                        })
                                        .collect();
                                    games = found;
                                    Ok(DiscoveryView {
                                        installations,
                                        limits,
                                    })
                                }))
                                .unwrap_or(Err(ServiceError::Failed));
                                JobEvent::Discovered { token, result }
                            }
                            JobRequest::Assess { token, key } => {
                                let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                                    let game = games
                                        .iter()
                                        .find(|game| game.key == key)
                                        .ok_or(ServiceError::Unavailable)?;
                                    let report =
                                        collection::analyze(game).map_err(|error| match error {
                                            "selected installation is unavailable"
                                            | "invalid installation root" => {
                                                ServiceError::Unavailable
                                            }
                                            _ => ServiceError::Failed,
                                        })?;
                                    if report.game.key != key {
                                        return Err(ServiceError::Failed);
                                    }
                                    ReportView::project(report, token)
                                }))
                                .unwrap_or(Err(ServiceError::Failed));
                                JobEvent::Finished { token, key, result }
                            }
                        };
                        if sender.try_send(event).is_err() {
                            break;
                        }
                    }
                })
                .map_err(|_| ServiceError::Failed)?;
            Ok(Self {
                requests,
                events,
                busy: false,
            })
        }
        pub fn try_submit(&mut self, request: JobRequest) -> Result<(), ServiceError> {
            if self.busy {
                return Err(ServiceError::Busy);
            }
            self.requests
                .try_send(request)
                .map_err(|_| ServiceError::Failed)?;
            self.busy = true;
            Ok(())
        }
        pub fn try_recv(&mut self) -> Result<Option<JobEvent>, ServiceError> {
            match self.events.try_recv() {
                Ok(event) => {
                    self.busy = false;
                    Ok(Some(event))
                }
                Err(mpsc::TryRecvError::Empty) => Ok(None),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.busy = false;
                    Err(ServiceError::Failed)
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use gamesetupadvisor::{collection::*, guard::GuardSummary, model::*};

        fn capture() -> AutomaticReport {
            AutomaticReport {
                schema_version: AutomaticSchemaVersion::V2,
                envelope: AutomaticEnvelope::AutomaticAssessment,
                tool: Tool::Gamesetupadvisor,
                tool_version: gamesetupadvisor::VERSION.into(),
                status: AnalysisStatus::Partial,
                game: GameSummary { key: "steam-native-900000001-0123456789ab".into(), title: "Synthetic Observatory Ω".into(), instance: "steam-native".into(), build: None },
                integration: Instance { id: "steam-native".into(), launcher: Launcher::Steam, installation: InstallationKind::Native, policy: IntegrationPolicy::Auto, detected: true, format: "keyvalues".into() },
                level1_while_running: RunningPolicy::Block,
                guard: GuardSummary { state: GuardState::Completed, reason: None, transitions: Vec::new(), partial_insight_processes: 0, poll_ms: 100, stale_ms: 250, maximum_scan_ms: 1 },
                facts: LaunchProfile::default(),
                launch_chain: LaunchChain::default(),
                runner_selection: None,
                execution: None,
                setting_sources: Default::default(),
                system: System::default(),
                configured_tools: Default::default(),
                game_declarations: Default::default(),
                observations: Vec::new(),
                binaries: Vec::new(),
                nvapi: serde_json::from_value(serde_json::json!({
                    "catalog_version":"synthetic", "catalog_sha256":"0".repeat(64),
                    "reference_release":"0.9.3", "copies":[], "declarations":{}, "features":[],
                    "effective_copy":"unknown", "runtime_use":"unknown", "recommendation":"insufficient_basis"
                })).unwrap(),
                coverage: Vec::new(), settings: Vec::new(), sources: Vec::new(),
                knowledge_version: "synthetic".into(), knowledge_sha256: "0".repeat(64),
                advice_context: None, advice: None,
            }
        }

        #[test]
        fn five_groups_remain_ordered_without_findings() {
            let view = ReportView::project(capture(), AttemptToken(7)).unwrap();
            assert_eq!(
                view.groups.iter().map(|g| g.title).collect::<Vec<_>>(),
                [
                    "Game settings",
                    "Launcher",
                    "Runner / compatibility",
                    "Graphics components",
                    "System / display"
                ],
                "five setup areas must exist even with zero findings"
            );
            assert!(view.groups.iter().all(|g| g.findings.is_empty()));
            assert_eq!(view.status, "Partial result");
            assert_eq!(view.guard, "Guard: Monitoring completed");
        }

        #[test]
        fn every_gap_has_exactly_one_visible_owner() {
            let mut report = capture();
            let sources = [
                (Area::Game, "game_settings"),
                (Area::Launcher, "real_launch_chains"),
                (Area::Runner, "runner.version"),
                (Area::Prefix, "prefix"),
                (Area::Game, "binary_search"),
                (Area::System, "runtime_display"),
                (Area::Tools, "dxvk"),
                (Area::Discovery, "manual.registry"),
                (Area::Game, "unmapped.future.source"),
            ];
            report.coverage = sources
                .iter()
                .map(|(area, source)| Gap {
                    area: *area,
                    source: (*source).into(),
                    issue: CollectionIssue::NotCollected,
                })
                .collect();
            let view = ReportView::project(report, AttemptToken(7)).unwrap();
            let gaps: Vec<_> = view
                .groups
                .iter()
                .flat_map(|g| &g.gaps)
                .chain(&view.report_wide)
                .collect();
            assert_eq!(
                gaps.len(),
                sources.len(),
                "every original gap must be visible exactly once"
            );
            for (index, (area, _)) in sources.iter().enumerate() {
                let matches: Vec<_> = gaps.iter().filter(|g| g.index == index).collect();
                assert_eq!(matches.len(), 1);
                assert_eq!(matches[0].area, *area);
                assert_eq!(matches[0].issue, CollectionIssue::NotCollected);
                assert!(!matches[0].source.is_empty());
            }
            assert!(
                view.report_wide
                    .iter()
                    .any(|g| g.index == 8 && g.source.contains("Unmapped source"))
            );
            assert!(
                view.groups
                    .iter()
                    .find(|g| g.title == "Graphics components")
                    .unwrap()
                    .gaps
                    .iter()
                    .any(|g| g.index == 4)
            );
        }

        #[test]
        fn display_omits_private_labels_and_projection_preserves_capture() {
            let secret = "/PRIVATE-INSTALL/SYNTHETIC_SECRET_DO_NOT_EXPORT";
            let mut report = capture();
            report.game.title = secret.into();
            report.integration.format = secret.into();
            report.coverage.push(Gap {
                area: Area::Game,
                source: secret.into(),
                issue: CollectionIssue::Unreadable,
            });
            report.facts.runner.version =
                gamesetupadvisor::versions::VersionLabel::new(secret).unwrap();
            report
                .configured_tools
                .insert(secret.into(), SettingValue::Boolean(true));
            report.system.session = Some(secret.into());
            let before = serde_json::to_vec(&report).unwrap();
            let view = ReportView::project(report, AttemptToken(8)).unwrap();
            assert_eq!(serde_json::to_vec(&view._captured).unwrap(), before);
            assert_eq!(view.installation.title, "Unnamed game");
            let visible = format!(
                "{:?}{:?}{:?}{:?}",
                view.installation, view.groups, view.report_wide, view.binaries
            );
            assert!(!visible.contains("PRIVATE-INSTALL") && !visible.contains("SYNTHETIC_SECRET"));
            assert_eq!(
                view.report_wide.len(),
                1,
                "unknown private source must remain a visible safe diagnostic"
            );
        }
    }
}

mod desktop {
    use super::workspace::*;
    use adw::prelude::*;
    use gtk::{accessible::Property, glib};
    use std::{cell::RefCell, rc::Rc, time::Duration};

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
        for set in [
            gtk::prelude::WidgetExt::set_margin_top,
            gtk::prelude::WidgetExt::set_margin_bottom,
            gtk::prelude::WidgetExt::set_margin_start,
            gtk::prelude::WidgetExt::set_margin_end,
        ] {
            set(&box_, 24);
        }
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
        evidence: gtk::ListBox,
        detail: gtk::Box,
        assess: gtk::Button,
        refresh: gtk::Button,
        service: RefCell<Option<WorkspaceService>>,
        selected: RefCell<Option<InstallationView>>,
        active: RefCell<Option<(AttemptToken, Option<String>)>>,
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
            let pages = gtk::Stack::new();
            pages.set_vexpand(true);
            let library_page = column();
            library_page.append(&label("Game library", "display"));
            let library_status = label("Discovering games…", "heading");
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
                // The visible button supplies native Space/Enter and AT-SPI click.
                // Arrow traversal stays in ListView, with focus on the row's child.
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
            let evidence = gtk::ListBox::new();
            workspace.append(&evidence);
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
                evidence,
                detail,
                assess,
                refresh,
                service: RefCell::new(WorkspaceService::spawn().ok()),
                selected: RefCell::new(None),
                active: RefCell::new(None),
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
                    // Position is only a model lookup. Jobs retain the full opaque key.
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
            clear(&self.outcome);
            clear(&self.detail);
            while let Some(child) = self.evidence.first_child() {
                self.evidence.remove(&child);
            }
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
            self.active.replace(Some((token, key)));
            self.sensitivity();
            if discover {
                self.library_status.set_label("Discovering games…");
            } else {
                clear(&self.outcome);
                self.outcome
                    .append(&label("Starting assessment…", "heading"));
            }
        }
        fn drain(self: &Rc<Self>) {
            let result = self
                .service
                .borrow_mut()
                .as_mut()
                .map(WorkspaceService::try_recv);
            let event = match result {
                Some(Ok(Some(event))) => event,
                Some(Ok(None)) | None => return,
                Some(Err(error)) => {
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
                    self.active.take();
                    // Never relabel an old attempt with mutable current selection.
                    if self
                        .selected
                        .borrow()
                        .as_ref()
                        .is_some_and(|i| i.key == key)
                    {
                        clear(&self.outcome);
                        match result {
                            Ok(view) => self.report(view),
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
            while let Some(child) = self.evidence.first_child() {
                self.evidence.remove(&child);
            }
            clear(&self.detail);
            for evidence in view.binaries {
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
                self.evidence.append(&row);
            }
            self.outcome.append(&label("Recorded limits", "heading"));
            for limit in view.limits {
                self.outcome.append(&label(&limit, "metadata"));
            }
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
}
