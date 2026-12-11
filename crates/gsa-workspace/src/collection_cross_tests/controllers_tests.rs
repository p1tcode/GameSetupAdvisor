use super::*;
use controllers::{Controller, RuleScheduler};
use gsa_collect::collection::test_fixtures::*;
use gsa_collect::guard::GuardState;

const ROOT: &str = "/fixture/etc/ananicy.d";
const PRIVATE_NAME: &str = "PRIVATE_SYNTHETIC_game.exe";

fn fixture() -> (Memory, Game) {
    let mut host = Memory::default();
    steam(&mut host);
    let mut game = selected(&host, "steam-native");
    game.executable = Some(game.installation.join("bin").join(PRIVATE_NAME));
    host.put(
        game.installation.join("bin").join(PRIVATE_NAME),
        b"not executed",
    );
    host.put(
        format!("{ROOT}/ananicy.conf"),
        "apply_nice=true\nrule_load=true\ntype_load=true\n",
    );
    host.put(
        format!("{ROOT}/00-types.types"),
        r#"{"type":"PrivateFixtureType","nice":-7,"sched":"normal"}"#,
    );
    host.put(
        format!("{ROOT}/sub/game.rules"),
        format!(
            "# private comment\n{{\"name\":\"{PRIVATE_NAME}\",\"type\":\"PrivateFixtureType\"}}\n"
        ),
    );
    host.put("/fixture/config/gamemode.ini", "[general]\nrenice=12\n");
    host.put("/fixture/proc/123/comm", "ananicy-cpp\n");
    host.aliases.insert(
        "/fixture/proc/123/exe".into(),
        "/fixture/bin/ananicy-cpp".into(),
    );
    (host, game)
}

fn report(host: &impl Host, game: &Game) -> AutomaticReport {
    let mut r = gsa_advice::test_fixtures::advice_report_fixture(900_000_001, false);
    r.game.key = crate::tests::capture().game.key;
    r.launch.chain.status = ChainStatus::Supported;
    r.launch.chain.wrappers = vec![Wrapper::Gamemode];
    r.inspection.controllers = Some(controllers::collect_game(
        &mut Collector::new(host),
        &paths(),
        game,
    ));
    r.assessment.advice = Some(gsa_advice::advice::assess(&r, false).unwrap());
    r
}

fn action(r: &AutomaticReport) -> Option<&gsa_advice::advice::Finding> {
    r.assessment
        .advice
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .find(|f| f.rule_id == "cpu.gamemode_ananicy_priority")
}

#[test]
fn per_game_rules_resolve_inheritance_and_only_publish_conditional_manual_guidance() {
    let (host, game) = fixture();
    let r = report(&host, &game);
    let rules = r
        .inspection
        .controllers
        .as_ref()
        .unwrap()
        .game_rules
        .as_ref()
        .unwrap();
    assert_eq!(rules.matches.len(), 1);
    let rule = &rules.matches[0];
    assert_eq!(rule.nice, Some(-7));
    assert_eq!(rule.scheduler, Some(RuleScheduler::Normal));
    assert!(rule.inherited_nice && rule.type_rule.is_some());
    assert!(rule.issue.is_none() && rules.rules_issue.is_none() && rules.game_scan_issue.is_none());
    assert_eq!(controllers::priority_comparison(&r), Some((12, vec![-7])));
    let finding = action(&r).unwrap();
    assert_eq!(finding.status, gsa_advice::advice::Status::Conditional);
    assert!(finding.review.is_some());
    let change = finding.action.as_ref().unwrap();
    assert_eq!(change.target, "gamemoderun");
    assert!(change.instruction.contains("%command%"));
    assert!(
        change
            .conditions
            .iter()
            .any(|s| s.contains("GAMEMODERUNEXEC"))
    );
    assert!(
        change
            .rollback
            .as_ref()
            .unwrap()
            .contains("original position")
    );
    let text = presentation::text(&r);
    assert!(text.contains("nice=-7") && text.contains("renice=12"));
    let serialized = serde_json::to_string(&r).unwrap();
    for private in [
        PRIVATE_NAME,
        "PrivateFixtureType",
        "/fixture/",
        "private comment",
    ] {
        assert!(!serialized.contains(private));
        assert!(!text.contains(private));
    }
    let view = crate::ReportView::project(r, crate::AttemptToken(105)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "GameMode · Priority overlap")
        .unwrap();
    assert_eq!(row.priority, crate::FindingPriority::Medium);
    assert_eq!(row.state, crate::FindingState::Conditional);
    assert!(row.current.contains("nice=-12") && row.current.contains("nice=-7"));
    let card = row.card_summary(false);
    assert!(card.description.contains("If ananicy"));
    assert!(card.action.unwrap().contains("gamemoderun"));
    assert!(
        row.details(false)
            .facts
            .iter()
            .any(|s| s.contains("%command%"))
    );
    let rule = view
        .settings
        .iter()
        .find(|s| s.control.as_ref().is_some_and(|c| c.name == "nice"))
        .unwrap();
    assert_eq!(rule.card_summary(false).title, "nice=-7");
    assert_eq!(rule.card_summary(false).status, "Saved configuration");
}

#[test]
fn explicit_rule_values_override_types_but_disabled_or_missing_gates_do_not_guess_defaults() {
    let (mut host, game) = fixture();
    host.put(
        format!("{ROOT}/sub/game.rules"),
        format!(
            r#"{{"name":"{PRIVATE_NAME}","type":"PrivateFixtureType","nice":-3,"sched":"batch"}}"#
        ),
    );
    let r = report(&host, &game);
    assert_eq!(controllers::priority_comparison(&r), Some((12, vec![-3])));
    let m = &r
        .inspection
        .controllers
        .as_ref()
        .unwrap()
        .game_rules
        .as_ref()
        .unwrap()
        .matches[0];
    assert!(!m.inherited_nice);
    assert_eq!(m.scheduler, Some(RuleScheduler::Batch));
    for gates in [
        "apply_nice=false\nrule_load=true\ntype_load=true\n",
        "apply_nice=true\nrule_load=false\ntype_load=true\n",
        "rule_load=true\ntype_load=true\n",
        "apply_nice=true\ntype_load=true\n",
    ] {
        host.put(format!("{ROOT}/ananicy.conf"), gates);
        let r = report(&host, &game);
        assert!(controllers::priority_comparison(&r).is_none());
        assert!(action(&r).is_none());
    }
    // Explicit fields need no inherited type; disabling types preserves them.
    host.put(
        format!("{ROOT}/ananicy.conf"),
        "apply_nice=true\nrule_load=true\ntype_load=false\n",
    );
    assert_eq!(
        controllers::priority_comparison(&report(&host, &game)),
        Some((12, vec![-3]))
    );
    host.put(
        format!("{ROOT}/sub/game.rules"),
        format!(r#"{{"name":"{PRIVATE_NAME}","type":"PrivateFixtureType"}}"#),
    );
    assert!(action(&report(&host, &game)).is_none());
    host.put(
        format!("{ROOT}/ananicy.conf"),
        "apply_nice=true\nrule_load=true\n",
    );
    assert!(action(&report(&host, &game)).is_none());
}

#[test]
fn duplicate_names_types_unsupported_values_and_realtime_schedulers_withhold_actions() {
    for (file, value) in [
        (
            "duplicate.rules",
            format!(r#"{{"name":"{PRIVATE_NAME}","nice":-9,"sched":"normal"}}"#),
        ),
        (
            "duplicate.types",
            r#"{"type":"PrivateFixtureType","nice":-8,"sched":"normal"}"#.into(),
        ),
        (
            "sub/game.rules",
            format!(r#"{{"name":"{PRIVATE_NAME}","nice":99,"sched":"normal"}}"#),
        ),
        (
            "sub/game.rules",
            format!(r#"{{"name":"{PRIVATE_NAME}","nice":-5,"nice":-8,"sched":"normal"}}"#),
        ),
        (
            "sub/game.rules",
            format!(r#"{{"name":"{PRIVATE_NAME}","type":"PrivateFixtureType","nice":null}}"#),
        ),
        (
            "sub/game.rules",
            format!(r#"{{"name":"{PRIVATE_NAME}","type":"MissingType"}}"#),
        ),
        (
            "sub/game.rules",
            format!(r#"{{"name":"{PRIVATE_NAME}","nice":-8,"sched":"fifo"}}"#),
        ),
        (
            "sub/game.rules",
            format!(r#"{{"name":"{PRIVATE_NAME}","nice":-8,"sched":"rr"}}"#),
        ),
        (
            "sub/game.rules",
            format!(r#"{{"name":"{PRIVATE_NAME}","nice":-8,"sched":"idle"}}"#),
        ),
        (
            "sub/game.rules",
            format!(r#"{{"name":"{PRIVATE_NAME}","nice":-8}}"#),
        ),
        (
            "cross-kind.types",
            format!(r#"{{"name":"{PRIVATE_NAME}","nice":-8}}"#),
        ),
        ("corrupt.rules", "{broken PRIVATE_SYNTHETIC_TOKEN}".into()),
    ] {
        let (mut host, game) = fixture();
        host.put(format!("{ROOT}/{file}"), value);
        assert!(action(&report(&host, &game)).is_none(), "{file}");
    }
}

#[test]
fn unrelated_files_regex_candidates_and_case_mismatches_do_not_select_a_game_rule() {
    for rule in [
        r#"{"name":"another-game.exe","type":"PrivateFixtureType"}"#.to_string(),
        format!(
            r#"{{"name":"{}","type":"PrivateFixtureType"}}"#,
            PRIVATE_NAME.to_ascii_uppercase()
        ),
        format!(
            r#"{{"name":"regex-label","name_regex":"{PRIVATE_NAME}","type":"PrivateFixtureType"}}"#
        ),
    ] {
        let (mut host, game) = fixture();
        host.put(format!("{ROOT}/sub/game.rules"), rule);
        let r = report(&host, &game);
        assert!(
            r.inspection
                .controllers
                .as_ref()
                .unwrap()
                .game_rules
                .as_ref()
                .unwrap()
                .matches
                .is_empty()
        );
        assert!(action(&r).is_none());
    }
    let (mut host, game) = fixture();
    // Exact-name match still works in a rule which also supplies a regex.
    host.put(format!("{ROOT}/sub/game.rules"), format!("{{\"name\":\"{PRIVATE_NAME}\",\"name_regex\":\".*\",\"type\":\"PrivateFixtureType\"}} # comment\r\n"));
    assert!(action(&report(&host, &game)).is_some());
    // Upstream discards suffix text after the final object brace, including a
    // stray '+' seen in community rules. It is neither retained nor executed.
    host.put(
        format!("{ROOT}/sub/game.rules"),
        format!(r#"{{"name":"{PRIVATE_NAME}","type":"PrivateFixtureType"}}+ PRIVATE_SUFFIX"#),
    );
    let r = report(&host, &game);
    assert!(action(&r).is_some());
    assert!(
        !serde_json::to_string(&r)
            .unwrap()
            .contains("PRIVATE_SUFFIX")
    );
}

#[test]
fn steam_annotations_corroborate_game_matches_without_promoting_bundled_installers() {
    let (mut host, mut game) = fixture();
    game.executable = None;
    let rule = format!(r#"{{"name":"{PRIVATE_NAME}","type":"PrivateFixtureType"}}"#);
    let annotated =
        format!("# Invented game https://store.steampowered.com/app/900000001/Fixture/\n{rule}\n");
    host.put(format!("{ROOT}/sub/game.rules"), &annotated);
    let r = report(&host, &game);
    assert!(action(&r).is_some());
    assert_eq!(controllers::rule_settings(&r).len(), 1);
    assert_eq!(
        r.inspection
            .controllers
            .as_ref()
            .unwrap()
            .game_rules
            .as_ref()
            .unwrap()
            .matches[0]
            .steam_app_id,
        Some(900_000_001)
    );
    for text in [
        rule.clone(),
        annotated.replace("900000001/", "900000002/"),
        annotated.replace("steampowered.com/", "steampowered.com.invalid/"),
        annotated.replace("\n", "\n\n"),
        format!(
            "# https://store.steampowered.com/app/900000001/X/ https://store.steampowered.com/app/900000002/Y/\n{rule}"
        ),
        annotated.replace(&rule, &format!("# unrelated installer\n{rule}")),
    ] {
        host.put(format!("{ROOT}/sub/game.rules"), text);
        let r = report(&host, &game);
        assert!(action(&r).is_none());
        assert!(controllers::rule_settings(&r).is_empty());
        assert_eq!(
            r.inspection
                .controllers
                .as_ref()
                .unwrap()
                .game_rules
                .as_ref()
                .unwrap()
                .matches
                .len(),
            1
        );
    }
    // A contiguous block can describe several game processes, as community rules do.
    host.put(game.installation.join("other.exe"), b"not executed");
    host.put(
        format!("{ROOT}/sub/game.rules"),
        format!("{annotated}{{\"name\":\"other.exe\",\"type\":\"PrivateFixtureType\"}}\n"),
    );
    assert_eq!(controllers::rule_settings(&report(&host, &game)).len(), 2);
}

#[test]
fn incomplete_inventories_and_symlinks_cannot_authorize_priority_changes() {
    let (mut host, game) = fixture();
    host.aliases.insert(
        format!("{ROOT}/outside.rules").into(),
        "/outside/private.rules".into(),
    );
    assert!(action(&report(&host, &game)).is_none());
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.starts_with("/outside"))
    );
    let (mut host, game) = fixture();
    host.put(
        format!("{ROOT}/oversized.rules"),
        vec![b' '; 512 * 1024 + 1],
    );
    assert!(action(&report(&host, &game)).is_none());
    let (mut host, game) = fixture();
    for index in 0..513 {
        host.put(format!("{ROOT}/many/{index}.rules"), b"# empty");
    }
    let r = report(&host, &game);
    assert!(action(&r).is_none());
    assert!(
        r.inspection
            .controllers
            .as_ref()
            .unwrap()
            .game_rules
            .as_ref()
            .unwrap()
            .files_read
            <= 512
    );
}

#[test]
fn the_rule_line_budget_is_bounded() {
    let (mut host, game) = fixture();
    host.put(format!("{ROOT}/many-lines.rules"), "\n".repeat(65_537));
    assert!(action(&report(&host, &game)).is_none());
}

#[test]
fn requests_disabled_policies_same_targets_and_collection_interruptions_never_become_conflicts() {
    let (host, game) = fixture();
    let original = report(&host, &game);
    for case in 0..9 {
        let mut r = original.clone();
        let c = r.inspection.controllers.as_mut().unwrap();
        match case {
            0 => r.launch.chain.wrappers.clear(),
            1 => c.observed.clear(),
            2 => c.gamemode_configs[0].renice = Some(0),
            3 => c.gamemode_configs[0].renice = None,
            4 => c.gamemode_configs[0].renice = Some(7),
            5 => r.launch.chain.status = ChainStatus::Unsupported,
            6 => c.game_rules.as_mut().unwrap().game_scan_issue = Some(CollectionIssue::Unreadable),
            7 => c.game_rules.as_mut().unwrap().rules_issue = Some(CollectionIssue::Changed),
            _ => {
                c.observed = vec![Controller::GameMode];
                c.name_only.clear();
            }
        }
        r.assessment.advice = Some(gsa_advice::advice::assess(&r, false).unwrap());
        assert!(action(&r).is_none(), "case {case}");
    }
    let mut r = original;
    r.guard.state = GuardState::Aborted;
    r.status = AnalysisStatus::Aborted;
    r.assessment.advice = Some(gsa_advice::advice::assess(&r, false).unwrap());
    let finding = action(&r).unwrap();
    assert_eq!(
        finding.status,
        gsa_advice::advice::Status::CollectionIncomplete
    );
    assert!(finding.action.is_none());
    let view = crate::ReportView::project(r, crate::AttemptToken(106)).unwrap();
    assert!(
        view.settings
            .iter()
            .filter(|s| s.title.contains("Priority overlap")
                || s.detail.id.contains("controller-setting"))
            .all(|s| s.state == crate::FindingState::Withheld && s.change.is_none())
    );
}
