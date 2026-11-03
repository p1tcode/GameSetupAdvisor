use gamesetupadvisor::{
    collection::*,
    model::{SchemaVersion, Tool},
    workspace::*,
};

const A: &str = "steam-native-900000001-0123456789ab";
const B: &str = "steam-native-900000001-0123456789ac";

fn discovery(keys: &[&str]) -> DiscoveryReport {
    DiscoveryReport {
        schema_version: SchemaVersion::V1,
        envelope: DiscoveryEnvelope::Discovery,
        tool: Tool::Gamesetupadvisor,
        tool_version: "synthetic".into(),
        instances: vec![Instance {
            id: "steam-native".into(),
            launcher: Launcher::Steam,
            installation: InstallationKind::Native,
            policy: IntegrationPolicy::Auto,
            detected: true,
            format: "steam-keyvalues1-subset".into(),
        }],
        games: keys
            .iter()
            .map(|key| GameSummary {
                key: (*key).into(),
                title: "Synthetic Observatory Ω".into(),
                instance: "steam-native".into(),
                build: None,
            })
            .collect(),
        support_tools: Vec::new(),
        coverage: Vec::new(),
    }
}
fn loaded(keys: &[&str]) -> WorkspaceSession {
    let mut session = WorkspaceSession::default();
    let request = session.intent(SessionIntent::Refresh);
    assert_eq!(
        request,
        Some(JobRequest::Discover {
            token: AttemptToken(1)
        }),
        "startup must request discovery only"
    );
    assert!(session.apply(JobEvent::Discovered {
        token: AttemptToken(1),
        result: Ok(DiscoveryView::project(&discovery(keys)))
    }));
    session
}

#[test]
fn library_navigation_is_full_key_and_explicit() {
    for keys in [vec![], vec![A], vec![B, A]] {
        let mut session = loaded(&keys);
        assert_eq!(session.installations().len(), keys.len());
        assert!(
            session.selected().is_none(),
            "even one row must not activate"
        );
        assert!(session.library_visible());
        assert!(session.intent(SessionIntent::Assess).is_none());
        assert!(!session.can_assess());
        for key in &keys {
            assert!(
                session
                    .intent(SessionIntent::Focus((*key).into()))
                    .is_none()
            );
            assert!(session.selected().is_none());
        }
        for key in &keys {
            assert!(
                session
                    .intent(SessionIntent::Activate((*key).into()))
                    .is_none()
            );
            assert_eq!(session.selected().unwrap().key, *key);
            assert!(!session.library_visible());
            assert!(!session.busy(), "activation cannot collect");
            assert!(session.can_assess());
            let anchor = ViewAnchor {
                focused_key: Some((*key).into()),
                scroll_y: 216.5,
            };
            assert!(
                session
                    .intent(SessionIntent::RememberLibrary(anchor.clone()))
                    .is_none()
            );
            assert!(session.intent(SessionIntent::Library).is_none());
            assert!(session.library_visible());
            assert_eq!(session.library_anchor(), anchor);
        }
        if let Some(key) = keys.last() {
            let request = session.intent(SessionIntent::Assess);
            assert_eq!(
                request,
                Some(JobRequest::Assess {
                    token: AttemptToken(2),
                    key: (*key).into()
                })
            );
            assert!(session.busy());
            assert!(session.intent(SessionIntent::Assess).is_none());
            assert!(session.intent(SessionIntent::Refresh).is_none());
        }
    }
}

#[test]
fn library_projection_joins_instances_sorts_and_keeps_complete_safe_identity() {
    let mut report = discovery(&[B, A]);
    report.instances.push(Instance {
        id: "heroic-flatpak".into(),
        launcher: Launcher::Heroic,
        installation: InstallationKind::Flatpak,
        policy: IntegrationPolicy::Enabled,
        detected: true,
        format: "/PRIVATE/format".into(),
    });
    report.games.push(GameSummary {
        key: "heroic-flatpak-ffffffffffff".into(),
        title: "Synthetic Observatory Ω".into(),
        instance: "heroic-flatpak".into(),
        build: None,
    });
    let projected = DiscoveryView::project(&report);
    assert_eq!(
        projected
            .installations
            .iter()
            .map(|i| i.key.as_str())
            .collect::<Vec<_>>(),
        ["heroic-flatpak-ffffffffffff", A, B]
    );
    for row in &projected.installations {
        assert!(row.label().ends_with(&row.key));
        assert!(row.assess_description().ends_with(&row.key));
    }
    assert_eq!(projected.installations[0].launcher, "Heroic");
    assert_eq!(projected.installations[0].kind, "Flatpak");
    let long = "Observatory Ω ".repeat(10);
    report.games[0].title = long.clone();
    report.games[1].title = "/PRIVATE/account@example.invalid".into();
    let projected = DiscoveryView::project(&report);
    assert_eq!(
        projected
            .installations
            .iter()
            .find(|i| i.key == B)
            .unwrap()
            .title,
        long
    );
    assert_eq!(
        projected
            .installations
            .iter()
            .find(|i| i.key == A)
            .unwrap()
            .title,
        "Unnamed game"
    );
    for invalid in [
        "/PRIVATE/key",
        "steam-native-900000001-0123456789aΩ",
        "steam-native-900000001-0123456789ab-extra",
    ] {
        report.games[0].key = invalid.into();
        assert!(
            !DiscoveryView::project(&report)
                .installations
                .iter()
                .any(|i| i.key == invalid)
        );
    }
    report.games[0].key = B.into();
    report.games[0].instance = "heroic-flatpak".into();
    assert!(
        !DiscoveryView::project(&report)
            .installations
            .iter()
            .any(|i| i.key == B)
    );
}

#[test]
fn library_pending_empty_failure_and_invalid_selection_are_not_success() {
    let mut initial = WorkspaceSession::default();
    assert_eq!(initial.discovery_state(), DiscoveryState::Pending);
    assert_eq!(initial.heading(), "Discovering games…");
    assert!(initial.discovery().is_none());
    initial.intent(SessionIntent::Refresh);
    assert!(initial.apply(JobEvent::Discovered {
        token: AttemptToken(1),
        result: Err(ServiceError::Failed)
    }));
    assert_eq!(initial.discovery_state(), DiscoveryState::Failed);
    assert_eq!(initial.heading(), "Could not load the game library");
    assert!(initial.explanation().contains("Choose Refresh library"));
    for (keys, heading) in [
        (vec![], "No games discovered"),
        (vec![A], "1 installation"),
        (vec![B, A], "2 installations"),
    ] {
        let mut session = loaded(&keys);
        assert_eq!(session.heading(), heading);
        assert!(
            session
                .intent(SessionIntent::Activate("wrong-key".into()))
                .is_none()
        );
        assert!(session.selected().is_none());
        assert!(!session.can_assess());
    }
}
