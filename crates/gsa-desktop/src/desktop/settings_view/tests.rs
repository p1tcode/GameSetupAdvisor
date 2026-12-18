use super::*;
use crate::{
    collection,
    desktop::tests::{
        all_labels, button_by_label, descendants, on_gtk_thread, read_clipboard_text, screenshot,
        settle,
    },
    model,
    workspace::tests::capture,
};
use gtk::glib;
use std::time::{Duration, Instant};

mod evidence_sources;
mod findings;
mod fps_and_pacing;
mod goverlay_guides;
mod launch_cards;
mod layout_and_focus;
mod manual_profiles;
mod runner_and_wrappers;
use evidence_sources::{
    component_session_labels_are_visible, graphics_configuration_is_searchable_and_reviewable,
    overlapping_sources_are_visible, session_log_evidence_is_visually_separate,
    unresolved_launch_syntax_stays_neutral_and_separate_from_drafts,
};
use findings::{
    draft_preview_is_explicit, priorities_are_visible,
    structured_details_keep_conditions_and_draft_boundaries,
};
use fps_and_pacing::{
    fps_overview_is_paused_and_optional_context_remains_accessible, gamescope_limits_are_readable,
    low_latency_setup_proof_is_visible_and_neutral,
    pacing_cleanup_button_previews_and_applies_via_async_channel, pacing_sources_are_readable,
};
use goverlay_guides::selected_goverlay_profile_and_unset_values_are_visible;
use launch_cards::non_steam_launch_card_and_polish_checks;
use layout_and_focus::{
    about_dialog_is_readable_and_dismissible, collapsed_expanders_traverse_focus_without_criticals,
};
use manual_profiles::{
    decisions_and_profile_management, library_separates_manual_profiles,
    reviewed_defaults_and_edits,
};
use runner_and_wrappers::{
    controller_policy_guidance_is_clear_and_copyable, gamemode_switch_mismatches_are_neutral,
    launcher_configuration_shows_selected_sources_and_checkbox_values,
    proton_switch_literals_and_aliases_stay_neutral, steam_wrapper_corrections_open_from_advice,
    vkd3d_options_keep_distinct_meanings,
    wrapper_host_checks_remain_neutral_and_distinguish_candidates,
};

fn result_stack(settings: &SettingsView) -> adw::ViewStack {
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "workspace-tabs")
        .unwrap()
        .downcast()
        .unwrap()
}

impl SettingsView {
    fn render_inventory(&self, report: &ReportView, open: impl Fn(DetailContent) + 'static) {
        self.render(report, open);
        assert_eq!(self.visible_tab().as_deref(), Some("advice"));
        self.switch_tab("diagnostics");
    }
}

fn dropdown(root: &gtk::Box, name: &str) -> gtk::DropDown {
    descendants(root)
        .into_iter()
        .find(|w| w.widget_name() == name)
        .unwrap()
        .downcast()
        .unwrap()
}

fn visible_cards(root: &gtk::Box) -> Vec<gtk::Widget> {
    descendants(root)
        .into_iter()
        .filter(|w| {
            w.has_css_class("gsa-setting")
                && w.parent().unwrap().is::<gtk::FlowBoxChild>()
                && w.parent().unwrap().is_visible()
        })
        .collect()
}

fn priority_filter(root: &gtk::Box, tone: &str) -> gtk::ToggleButton {
    descendants(root)
        .into_iter()
        .find(|w| w.has_css_class("gsa-priority-filter") && w.has_css_class(tone))
        .unwrap()
        .downcast()
        .unwrap()
}

fn priority_count(root: &gtk::Box, tone: &str) -> String {
    descendants(&priority_filter(root, tone))
        .into_iter()
        .find(|w| w.has_css_class("gsa-filter-count"))
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .to_string()
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn filters_details_and_responsive_layout() {
    on_gtk_thread(|| {
        let mut report = capture();
        let manual: model::Report =
            serde_json::from_str(include_str!("../../../../../tests/golden/manual.json")).unwrap();
        report.assessment.settings = manual.settings;
        report.configuration.game_declarations.insert(
            "cs2.saved.setting.r_low_latency".into(),
            model::SettingValue::Integer(1),
        );
        report.configuration.tools.insert(
            "mangohud.fps_limit".into(),
            model::SettingValue::Integer(120),
        );
        report.evidence.coverage.push(collection::Gap {
            area: collection::Area::System,
            source: "runtime_display".into(),
            issue: collection::CollectionIssue::NotCollected,
        });
        decisions_and_profile_management();
        non_steam_launch_card_and_polish_checks();
        reviewed_defaults_and_edits();
        steam_wrapper_corrections_open_from_advice();
        collapsed_expanders_traverse_focus_without_criticals();
        let report = ReportView::project(report, AttemptToken(7)).unwrap();
        let settings = SettingsView::new();
        let selected = Rc::new(RefCell::new(None));
        let received = selected.clone();
        settings.render_inventory(&report, move |row| {
            received.replace(Some(row.evidence().id.clone()));
        });
        let page = crate::desktop::column();
        page.append(&label("Synthetic Observatory", "display"));
        page.append(&label(
            "Steam · Native installation · Synthetic test data",
            "metadata",
        ));
        page.append(&settings.root);
        let shell = adw::ToolbarView::new();
        shell.add_top_bar(&adw::HeaderBar::new());
        shell.set_content(Some(&crate::desktop::scroll(&page)));
        let window = adw::Window::builder()
            .title("GameSetupAdvisor")
            .default_width(1100)
            .default_height(850)
            .content(&shell)
            .build();
        window.add_css_class("gsa-workspace");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
        window.present();
        settle();
        assert_eq!(visible_cards(&settings.root).len(), 5);
        screenshot(&window, "settings-wide.png");
        dropdown(&settings.root, "status-filter").set_selected(2);
        assert_eq!(
            visible_cards(&settings.root).len(),
            3,
            "draft filter excludes collected-only settings"
        );
        dropdown(&settings.root, "category-filter").set_selected(SetupArea::Runner as u32 + 1);
        let cards = visible_cards(&settings.root);
        assert_eq!(cards.len(), 1, "category and status filters intersect");
        cards[0]
            .clone()
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        assert_eq!(
            selected.borrow().as_deref(),
            Some(report.settings[0].detail.id.as_str())
        );
        settings.render_inventory(&report, |_| {});
        assert_eq!(
            dropdown(&settings.root, "status-filter").selected(),
            2,
            "same-result filters survive navigation"
        );
        dropdown(&settings.root, "status-filter").set_selected(1);
        assert!(
            visible_cards(&settings.root).is_empty(),
            "drafts cannot populate approved advice"
        );
        dropdown(&settings.root, "status-filter").set_selected(0);
        dropdown(&settings.root, "category-filter").set_selected(0);
        window.set_default_size(620, 780);
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        settle();
        for card in visible_cards(&settings.root) {
            assert!(
                card.width() <= window.width(),
                "card must fit the narrow window"
            );
        }
        screenshot(&window, "settings-narrow-dark.png");
        window.close();
        settle();
        library_separates_manual_profiles();
        draft_preview_is_explicit();
        priorities_are_visible();
        structured_details_keep_conditions_and_draft_boundaries();
        gamescope_limits_are_readable();
        pacing_sources_are_readable();
        pacing_cleanup_button_previews_and_applies_via_async_channel();
        component_session_labels_are_visible();
        fps_overview_is_paused_and_optional_context_remains_accessible();
        selected_goverlay_profile_and_unset_values_are_visible();
        unresolved_launch_syntax_stays_neutral_and_separate_from_drafts();
        overlapping_sources_are_visible();
        graphics_configuration_is_searchable_and_reviewable();
        low_latency_setup_proof_is_visible_and_neutral();
        session_log_evidence_is_visually_separate();
        controller_policy_guidance_is_clear_and_copyable();
        gamemode_switch_mismatches_are_neutral();
        crate::desktop::tests::discovery_confirmation_keeps_the_operation();
        crate::desktop::history_view::tests::save_reopen_compare_and_failure_stay_local();
        vkd3d_options_keep_distinct_meanings();
        proton_switch_literals_and_aliases_stay_neutral();
        launcher_configuration_shows_selected_sources_and_checkbox_values();
        wrapper_host_checks_remain_neutral_and_distinguish_candidates();
        about_dialog_is_readable_and_dismissible();
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
    });
}
