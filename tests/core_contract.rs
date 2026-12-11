use gamesetupadvisor::{launch, model::*, versions::VersionLabel};
use std::cmp::Ordering;

#[test]
fn parser_handles_quoting_layers_and_duplicates_without_execution() {
    let parsed = launch::parse(
        "PROTON_USE_WINED3D='1' PROTON_USE_WINED3D=\"0\" %command%",
        &["PROTON_USE_WINED3D=1".into()],
    );
    assert!(parsed.diagnostics.is_empty());
    let fact = &parsed.environment[&EnvironmentKey::UseWined3d];
    assert_eq!(fact.value, Some(SettingValue::Boolean(false)));
    assert_eq!(fact.origin, Origin::LaunchOptions);
    for syntax in [
        "PROTON_USE_WINED3D=$VALUE %command%",
        "$(touch sentinel) %command%",
        "source file; %command%",
        "gamemoderun %command%",
        "env PROTON_USE_WINED3D=1 %command%",
        "PROTON_USE_WINED3D=1",
        "%command% %command%",
        "'%command%' -novid",
        "PROTON_USE_WINED3D='1 %command%",
        "%command%\necho x",
    ] {
        let parsed = launch::parse(syntax, &[]);
        assert!(
            parsed
                .diagnostics
                .contains(&Diagnostic::UnsupportedLaunchSyntax),
            "{syntax}"
        );
    }
    let with_game_args = launch::parse("PROTON_USE_WINED3D=1 %command% --token secret", &[]);
    assert!(with_game_args.diagnostics.is_empty());
    assert_eq!(
        with_game_args.environment[&EnvironmentKey::UseWined3d].value,
        Some(SettingValue::Boolean(true))
    );
    assert!(
        !serde_json::to_string(&with_game_args)
            .unwrap()
            .contains("secret")
    );
}

#[test]
fn unknown_values_and_secrets_are_omitted_without_guessing_disabled() {
    let parsed = launch::parse(
        "API_TOKEN=invented-secret PROTON_USE_WINED3D=maybe %command%",
        &[],
    );
    let serialized = serde_json::to_string(&parsed).unwrap();
    assert!(!serialized.contains("invented-secret"));
    assert!(!serialized.contains("API_TOKEN"));
    assert!(!serialized.contains("maybe"));
    assert_eq!(
        parsed.environment[&EnvironmentKey::UseWined3d].value,
        Some(SettingValue::Unknown)
    );
    let large = launch::parse(&"x".repeat(launch::MAX_INPUT + 1), &[]);
    assert_eq!(
        large.diagnostics.into_iter().collect::<Vec<_>>(),
        [Diagnostic::InputTooLarge]
    );
}

#[test]
fn quoting_an_assignment_name_does_not_turn_a_command_into_an_environment_override() {
    for text in [
        "'PROTON_USE_WINED3D=1' %command%",
        "PROTON_USE_WINED3D\\=1 %command%",
        "PROTON_'USE_WINED3D'=1 %command%",
    ] {
        let profile = launch::parse(text, &[]);
        assert!(
            profile
                .diagnostics
                .contains(&Diagnostic::UnsupportedLaunchSyntax)
        );
        assert!(profile.environment.is_empty());
    }
}

#[test]
fn version_ordering_never_crosses_families_channels_or_unknown_formats() {
    let v = |s| VersionLabel::new(s).unwrap();
    let valve = ComponentFamily::ValveProton;
    let cachyos = ComponentFamily::CachyosProton;
    assert_eq!(
        v("10.0-4").compare(valve, &v("10.0-5"), valve),
        Some(Ordering::Less)
    );
    assert_eq!(
        v("11.0.20261015-slr").compare(cachyos, &v("11.0.20261016-slr"), cachyos),
        Some(Ordering::Less)
    );
    assert_eq!(
        v("11.0.20261015-slr").compare(cachyos, &v("11.0.20261015-sarek"), cachyos),
        None
    );
    assert_eq!(v("10.0-4").compare(valve, &v("10.0-4"), cachyos), None);
    for label in [
        "latest",
        "experimental",
        "GE-Proton10-1",
        "11.0.20260230-slr",
        "11.0.20261301-slr",
        "10.0-4-custom",
    ] {
        assert_eq!(v(label).compare(cachyos, &v(label), cachyos), None);
    }
    assert_eq!(
        serde_json::to_string(&v("/home/private-user/secret")).unwrap(),
        "\"unknown\""
    );
    assert!(!format!("{:?}", v("private-token")).contains("private-token"));
}

#[test]
fn path_ids_and_revisions_cannot_smuggle_paths_into_reports() {
    for id in [
        "../outside",
        "UPPER",
        "with space",
        "",
        "_start",
        "/absolute",
    ] {
        assert!(GameId::try_from(id.to_owned()).is_err());
    }
    assert!(gamesetupadvisor::versions::Revision::try_from("token".to_owned()).is_err());
    let path =
        gamesetupadvisor::privacy::PrivatePath::new("/home/private-user/game".into()).unwrap();
    assert_eq!(serde_json::to_string(&path).unwrap(), "\"$GAME\"");
    assert_eq!(format!("{path:?}"), "$GAME");
}
