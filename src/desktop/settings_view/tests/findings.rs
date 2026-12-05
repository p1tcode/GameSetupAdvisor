use super::*;

pub(super) fn structured_details_keep_conditions_and_draft_boundaries() {
    use crate::desktop::detail_view::{self, DetailContent, DetailView};
    let view =
        ReportView::project(crate::workspace::priority_examples(), AttemptToken(10)).unwrap();
    let cleanup = view
        .settings
        .iter()
        .find(|s| s.priority == FindingPriority::Low)
        .unwrap();
    let draft = view.settings.iter().find(|s| s.preview.is_some()).unwrap();
    let settings = SettingsView::new();
    let page = crate::desktop::column();
    page.append(&label("Synthetic recommendation details", "display"));
    page.append(&settings.root);
    let window = adw::Window::builder()
        .title("GameSetupAdvisor")
        .default_width(1000)
        .default_height(1000)
        .content(&crate::desktop::scroll(&page))
        .build();
    window.add_css_class("gsa-workspace");
    let detail = Rc::new(DetailView::new());
    let received = detail.clone();
    let parent = window.downgrade();
    settings.render_inventory(&view, move |content| {
        if let Some(window) = parent.upgrade() {
            received.show(&content, &window);
        }
    });
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == cleanup.detail.id)
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    settle();
    assert!(
        detail.root.is_mapped(),
        "the real card opens the detail dialog"
    );
    let mut sections = vec![];
    let mut child = detail.root.first_child();
    while let Some(widget) = child {
        sections.push(widget.widget_name().to_string());
        child = widget.next_sibling();
    }
    let position = |name: &str| sections.iter().position(|s| s == name).unwrap();
    assert!(position("change-conditions") < position("change-instruction"));
    assert!(position("change-instruction") < position("change-undo"));
    assert!(position("change-undo") < position("supporting-evidence"));
    let evidence = descendants(&detail.root)
        .into_iter()
        .find(|w| w.widget_name() == "supporting-evidence")
        .unwrap()
        .downcast::<gtk::Expander>()
        .unwrap();
    assert!(!evidence.is_expanded());
    screenshot(&window, "change-details-light.png");
    let scroll = detail
        .root
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    scroll.vadjustment().set_value(scroll.vadjustment().upper());
    settle();
    let undo = descendants(&detail.root)
        .into_iter()
        .find(|w| w.widget_name() == "change-undo")
        .unwrap();
    let bounds = undo.compute_bounds(&scroll).unwrap();
    assert!(
        bounds.y() >= 0.0 && bounds.y() + bounds.height() <= scroll.height() as f32,
        "undo instructions must be reachable in the scrolled dialog"
    );
    screenshot(&window, "change-details-undo.png");
    evidence.set_expanded(true);
    settle();
    let evidence_text = descendants(&detail.root)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    assert!(!evidence_text.is_editable() && !evidence_text.accepts_tab());
    let expected = cleanup.detail.facts.join("\n\n");
    assert!(expected.contains("github.com/CachyOS"));
    evidence_text.emit_select_all(true);
    let buffer = evidence_text.buffer();
    let (start, end) = buffer.selection_bounds().unwrap();
    assert_eq!(buffer.text(&start, &end, true), expected);
    evidence_text.emit_copy_clipboard();
    let clipboard = evidence_text.clipboard();
    let copied = glib::MainContext::default()
        .block_on(clipboard.read_text_future())
        .unwrap()
        .unwrap();
    assert_eq!(copied, expected);
    // Copy all must ignore the current partial selection and replace prior contents.
    buffer.select_range(&buffer.start_iter(), &buffer.iter_at_offset(6));
    clipboard.set_text("Synthetic previous clipboard");
    descendants(&detail.root)
        .into_iter()
        .find(|w| w.widget_name() == "copy-evidence")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    let copied = glib::MainContext::default()
        .block_on(clipboard.read_text_future())
        .unwrap()
        .unwrap();
    assert_eq!(copied, expected);
    assert_eq!(
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), true),
        expected
    );
    scroll.vadjustment().set_value(scroll.vadjustment().upper());
    settle();
    screenshot(&window, "evidence-selection-copy-light.png");
    let texts = |root: &gtk::Box| {
        descendants(root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .map(|l| l.text().to_string())
            .collect::<Vec<_>>()
    };
    let close = descendants(&window)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().is_some_and(|s| s == "Close details"))
        .unwrap();
    close.emit_clicked();
    settle();
    assert!(!detail.root.is_mapped());

    let draft_content = |preview| DetailContent::Setting {
        setting: Box::new(draft.clone()),
        preview,
    };
    detail_view::render(&detail.root, &draft_content(false));
    assert!(
        !descendants(&detail.root)
            .iter()
            .any(|w| w.widget_name() == "change-instruction")
    );
    window.set_default_size(620, 900);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    detail.show(&draft_content(true), &window);
    settle();
    assert!(
        !descendants(&detail.root)
            .iter()
            .any(|w| w.has_css_class("gsa-recommended"))
    );
    assert_eq!(
        scroll.vadjustment().value(),
        0.0,
        "a different finding opens at the top"
    );
    let labels = texts(&detail.root);
    assert!(labels.iter().any(|s| s == "Proposed manual change"));
    assert!(
        labels
            .iter()
            .any(|s| s.contains("This change has not been approved"))
    );
    assert!(
        !labels
            .iter()
            .any(|s| s == "Low priority" || s == "Medium priority" || s == "High priority")
    );
    for child in descendants(&detail.root) {
        assert!(
            child.width() <= window.width(),
            "detail content must fit a narrow window"
        );
    }
    screenshot(&window, "change-details-narrow-draft.png");
    close.emit_clicked();
    settle();
    let mut interrupted = crate::workspace::priority_examples();
    interrupted.status = model::AnalysisStatus::Aborted;
    interrupted.guard.state = crate::guard::GuardState::Aborted;
    let interrupted = ReportView::project(interrupted, AttemptToken(11)).unwrap();
    let row = interrupted
        .settings
        .iter()
        .find(|s| s.state == FindingState::Withheld)
        .unwrap();
    detail_view::render(
        &detail.root,
        &DetailContent::Setting {
            setting: Box::new(row.clone()),
            preview: true,
        },
    );
    assert!(
        !descendants(&detail.root)
            .iter()
            .any(|w| w.widget_name() == "change-instruction" || w.widget_name() == "change-undo")
    );
    window.close();
    settle();
}

pub(super) fn priorities_are_visible() {
    let report =
        ReportView::project(crate::workspace::priority_examples(), AttemptToken(9)).unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    let page = crate::desktop::column();
    page.append(&label("Recommendation priorities", "display"));
    page.append(&label(
        "Synthetic examples · Colors indicate review order",
        "metadata",
    ));
    page.append(&settings.root);
    let window = adw::Window::builder()
        .title("GameSetupAdvisor")
        .default_width(1100)
        .default_height(1050)
        .content(&crate::desktop::scroll(&page))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    let cards = visible_cards(&settings.root);
    for (card, (tone, caption)) in cards.iter().zip([
        ("gsa-medium", "Check before changing"),
        ("gsa-low", "Check before changing"),
        ("gsa-good", "Matches recommendation"),
        ("gsa-neutral", "Advice is inconclusive"),
    ]) {
        assert!(card.has_css_class(tone));
        assert!(
            descendants(card).iter().any(|w| w
                .clone()
                .downcast::<gtk::Label>()
                .is_ok_and(|l| l.text() == caption)),
            "color must have a text equivalent: {caption}"
        );
    }
    assert!(
        cards.iter().skip(4).all(|c| c.has_css_class("gsa-neutral")),
        "drafts and unassessed values stay neutral"
    );
    assert!(descendants(&cards[1]).iter().any(|w| {
        w.clone()
            .downcast::<gtk::Label>()
            .is_ok_and(|l| l.text().contains("PROTON_ENABLE_WAYLAND"))
    }));
    assert_eq!(
        priority_count(&settings.root, "gsa-neutral"),
        cards.len().to_string()
    );
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    assert!(priority_filter(&settings.root, "gsa-high").has_css_class("gsa-empty"));
    for tone in ["gsa-medium", "gsa-low"] {
        assert_eq!(priority_count(&settings.root, tone), "1");
        assert!(!priority_filter(&settings.root, tone).has_css_class("gsa-empty"));
    }
    screenshot(&window, "priorities-light.png");
    priority_filter(&settings.root, "gsa-high").emit_clicked();
    let high = visible_cards(&settings.root);
    assert!(
        high.is_empty(),
        "conflicting advice is not an established setup problem"
    );
    assert_eq!(
        priority_count(&settings.root, "gsa-low"),
        "1",
        "other priority counts stay available"
    );
    settings.render_inventory(&report, |_| {});
    assert!(priority_filter(&settings.root, "gsa-high").is_active());
    assert_eq!(
        visible_cards(&settings.root).len(),
        0,
        "priority survives same-result navigation"
    );
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    priority_filter(&settings.root, "gsa-neutral").emit_clicked();
    settle();
    screenshot(&window, "priorities-dark.png");
    priority_filter(&settings.root, "gsa-low").emit_clicked();
    priority_filter(&settings.root, "gsa-low").emit_clicked();
    assert!(priority_filter(&settings.root, "gsa-low").is_active());
    let low = visible_cards(&settings.root);
    assert_eq!(
        low.len(),
        1,
        "Keep is green but is not a low-priority change"
    );
    assert_eq!(low[0].widget_name(), report.settings[1].detail.id);
    window.set_default_size(620, 900);
    settle();
    for card in visible_cards(&settings.root) {
        assert!(
            card.width() <= window.width(),
            "priority cards fit a narrow window"
        );
        for child in descendants(&card) {
            assert!(
                child.width() <= card.width(),
                "card content must wrap within the card"
            );
        }
    }
    for button in descendants(&settings.root)
        .into_iter()
        .filter(|w| w.has_css_class("gsa-priority-filter"))
    {
        for child in descendants(&button) {
            assert!(
                child.width() <= button.width(),
                "priority controls fit narrow windows"
            );
        }
    }
    screenshot(&window, "priorities-narrow.png");
    dropdown(&settings.root, "category-filter").set_selected(report.settings[0].area as u32 + 1);
    assert!(
        visible_cards(&settings.root).is_empty(),
        "priority intersects category"
    );
    assert_eq!(priority_count(&settings.root, "gsa-low"), "0");
    assert!(priority_filter(&settings.root, "gsa-low").has_css_class("gsa-empty"));
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    dropdown(&settings.root, "category-filter").set_selected(0);
    dropdown(&settings.root, "status-filter").set_selected(2);
    let preview = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "draft-preview")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    preview.set_active(true);
    assert!(visible_cards(&settings.root).is_empty());
    for tone in ["gsa-high", "gsa-medium", "gsa-low"] {
        assert_eq!(
            priority_count(&settings.root, tone),
            "0",
            "draft preview never ranks proposals"
        );
    }
    assert!(
        descendants(&settings.root)
            .into_iter()
            .any(|w| w.widget_name() == "settings-no-matches" && w.is_visible())
    );
    let reset = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "reset-filters")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    reset.emit_clicked();
    assert!(priority_filter(&settings.root, "gsa-neutral").is_active());
    assert_eq!(dropdown(&settings.root, "status-filter").selected(), 0);
    assert_eq!(dropdown(&settings.root, "category-filter").selected(), 0);
    assert_eq!(visible_cards(&settings.root).len(), cards.len());
    assert!(
        preview.is_active(),
        "resetting filters keeps the explicit preview choice"
    );
    assert!(!reset.is_sensitive());
    priority_filter(&settings.root, "gsa-medium").emit_clicked();
    let next =
        ReportView::project(crate::workspace::priority_examples(), AttemptToken(10)).unwrap();
    settings.render_inventory(&next, |_| {});
    assert!(priority_filter(&settings.root, "gsa-neutral").is_active());
    assert_eq!(
        visible_cards(&settings.root).len(),
        cards.len(),
        "a fresh result starts with all findings"
    );
    settings.render_inventory(&report, |_| {});
    assert!(
        priority_filter(&settings.root, "gsa-medium").is_active(),
        "another result does not overwrite the earlier priority choice"
    );
    window.close();
    settle();
}

pub(super) fn draft_preview_is_explicit() {
    let mut capture = crate::advice::tests::cs2();
    capture.game.key = "steam-native-730-0123456789ab".into();
    capture.game.title = "Counter-Strike 2".into();
    capture.configured_tools.insert(
        "goverlay.fgmod.export.PROTON_ENABLE_WAYLAND".into(),
        model::SettingValue::Integer(1),
    );
    capture.advice = Some(crate::advice::assess(&capture, false).unwrap());
    let view = ReportView::project(capture.clone(), AttemptToken(7)).unwrap();
    let settings = SettingsView::new();
    let selected = Rc::new(RefCell::new(Vec::new()));
    let received = selected.clone();
    settings.render_inventory(&view, move |detail| {
        received.replace(detail.evidence().facts.clone());
    });
    let toggle = |root: &gtk::Box| {
        descendants(root)
            .into_iter()
            .find(|w| w.widget_name() == "draft-preview")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    let preview = toggle(&settings.root);
    assert!(preview.is_visible() && !preview.is_active());
    let labels = |root: &gtk::Box| {
        descendants(root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .map(|l| l.text().to_string())
            .collect::<Vec<_>>()
    };
    assert!(
        !labels(&settings.root)
            .iter()
            .any(|s| s == "Unreviewed idea")
    );
    let cleanup = view
        .settings
        .iter()
        .find(|s| s.title == "Native game · Proton declarations")
        .unwrap();
    assert_eq!(cleanup.state, FindingState::Conditional);
    assert!(
        labels(&settings.root)
            .iter()
            .any(|s| s.starts_with("Remove unused Proton options"))
    );
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == cleanup.detail.id)
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert!(
        selected
            .borrow()
            .iter()
            .any(|s| s.starts_with("Manual change:"))
    );
    assert!(selected.borrow().iter().any(|s| s.starts_with("Undo:")));
    preview.set_active(true);
    assert!(
        labels(&settings.root)
            .iter()
            .any(|s| s == "Unreviewed idea")
    );
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "CS2 · Low latency")
        .unwrap();
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == row.detail.id)
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert!(
        selected
            .borrow()
            .iter()
            .any(|s| s.starts_with("Condition:"))
    );
    assert!(selected.borrow().iter().any(|s| s.starts_with("Undo:")));
    dropdown(&settings.root, "status-filter").set_selected(1);
    let approved = visible_cards(&settings.root);
    assert_eq!(
        approved.len(),
        1,
        "preview must not promote the latency draft into approved advice"
    );
    assert_eq!(approved[0].widget_name(), cleanup.detail.id);
    dropdown(&settings.root, "status-filter").set_selected(2);
    assert_eq!(visible_cards(&settings.root).len(), 1);
    dropdown(&settings.root, "status-filter").set_selected(0);
    settings.render_inventory(&view, |_| {});
    assert!(
        toggle(&settings.root).is_active(),
        "retain preview within the same result"
    );
    let page = crate::desktop::column();
    page.append(&label("Counter-Strike 2", "display"));
    page.append(&label(
        "Synthetic setup · Recommendation review",
        "metadata",
    ));
    page.append(&settings.root);
    let shell = adw::ToolbarView::new();
    shell.add_top_bar(&adw::HeaderBar::new());
    shell.set_content(Some(&crate::desktop::scroll(&page)));
    let window = adw::Window::builder()
        .title("GameSetupAdvisor")
        .default_width(980)
        .default_height(820)
        .content(&shell)
        .build();
    window.add_css_class("gsa-workspace");
    window.present();
    settle();
    screenshot(&window, "reviewed-cleanup.png");
    let fresh = ReportView::project(capture, AttemptToken(8)).unwrap();
    settings.render_inventory(&fresh, |_| {});
    assert!(
        !toggle(&settings.root).is_active(),
        "new results require an explicit preview choice"
    );
    window.close();
    settle();
}

#[test]
fn runner_summary_avoids_duplicate_unknown() {
    assert_eq!(
        overview::format_runner_summary("Unknown", "unknown"),
        "Unknown runner"
    );
    assert_eq!(
        overview::format_runner_summary("Proton", "unknown"),
        "Proton"
    );
    assert_eq!(
        overview::format_runner_summary("Proton", "10.0"),
        "Proton 10.0"
    );
}

#[test]
fn format_api_and_format_anticheat_expand_known_names() {
    assert_eq!(overview::format_api("Direct3D 12"), "Direct3D 12 (D3D12)");
    assert_eq!(overview::format_api("Direct3D 11"), "Direct3D 11 (D3D11)");
    assert_eq!(overview::format_api("Direct3D 10"), "Direct3D 10 (D3D10)");
    assert_eq!(overview::format_api("Direct3D 9"), "Direct3D 9 (D3D9)");
    assert_eq!(overview::format_api("Direct3D 8"), "Direct3D 8 (D3D8)");
    assert_eq!(overview::format_api("Vulkan"), "Vulkan");
    assert_eq!(overview::format_api("OpenGL"), "OpenGL");

    assert_eq!(
        overview::format_anticheat("Easy Anti-Cheat"),
        "Easy Anti-Cheat (EasyAntiCheat)"
    );
    assert_eq!(overview::format_anticheat("BattlEye"), "BattlEye");
}

#[test]
fn view_filters_match_area_state_search_and_preview() {
    let report =
        ReportView::project(crate::workspace::priority_examples(), AttemptToken(5)).unwrap();
    let actionable = report
        .settings
        .iter()
        .find(|s| s.state.actionable())
        .unwrap();
    let draft = report
        .settings
        .iter()
        .find(|s| s.state == FindingState::Draft)
        .unwrap();
    let conflict = report
        .settings
        .iter()
        .find(|s| s.state == FindingState::Conflict)
        .unwrap();

    // Area filter
    let runner_filter = ViewFilters {
        area: SetupArea::Runner as u32 + 1,
        ..Default::default()
    };
    assert!(
        report
            .settings
            .iter()
            .filter(|s| runner_filter.matches_context(s))
            .all(|s| s.area == SetupArea::Runner)
    );

    // State filter: 1 = actionable, 2 = Draft, 3 = attention/conflict, 4 = Observed/Historical
    let state_1 = ViewFilters {
        state: 1,
        ..Default::default()
    };
    assert!(state_1.matches_context(actionable));
    assert!(!state_1.matches_context(draft));
    assert!(!state_1.matches_context(conflict));

    let state_2 = ViewFilters {
        state: 2,
        ..Default::default()
    };
    assert!(state_2.matches_context(draft));
    assert!(!state_2.matches_context(actionable));

    let state_3 = ViewFilters {
        state: 3,
        ..Default::default()
    };
    assert!(state_3.matches_context(conflict));
    assert!(!state_3.matches_context(actionable));

    // Preview search flag
    let mut preview_draft = draft.clone();
    preview_draft.preview = Some(DraftPreview {
        detail: draft.detail.clone(),
        suggested: "1".into(),
        change: SuggestedChange {
            set_value: Some("1".into()),
            headline: "UniqueDraftHeadline".into(),
            reason: "DraftReason".into(),
            targets: vec![],
            steps: None,
        },
    });
    let search_preview = ViewFilters {
        preview: false,
        query: "UniqueDraftHeadline".into(),
        ..Default::default()
    };
    assert!(!search_preview.matches_context(&preview_draft));
    let search_preview_on = ViewFilters {
        preview: true,
        query: "UniqueDraftHeadline".into(),
        ..Default::default()
    };
    assert!(search_preview_on.matches_context(&preview_draft));
}
