//! Visual evidence summaries and an explicit, session-only comparison goal.
use super::*;
use crate::collection::frame_limits::{Goal, Limit};

pub(super) fn components_panel(view: &ReportView, open: OpenDetail) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    panel.set_widget_name("graphics-components-overview");
    panel.append(&super::super::heading("Graphics components", "heading", 2));
    panel.append(&label(if view.finalizable() {
        "Selected runner · Use during gameplay unverified"
    } else {
        "Incomplete assessment · Retained build records only. Use during gameplay is unverified."
    }, "metadata"));
    let tiles = gtk::FlowBox::builder()
        .focusable(false)
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .column_spacing(8)
        .row_spacing(8)
        .build();
    for component in &view.components {
        let button = gtk::Button::new();
        button.set_widget_name(&format!("component-summary-{}", component.name));
        button.add_css_class("gsa-component-summary");
        button.update_property(&[Property::Label(&format!(
            "{}: selected runner {}. {}. {}View component details",
            component.name,
            component.value,
            component.file_identity,
            component
                .session
                .as_ref()
                .map_or_else(String::new, |session| format!(
                    "Imported session {}. {}. ",
                    session.value, session.comparison
                ))
        ))]);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let body = gtk::Box::new(gtk::Orientation::Vertical, 4);
        body.set_hexpand(true);
        body.append(&label(component.name, "gsa-setting-title"));
        body.append(&label("Selected runner", "metadata"));
        body.append(&label(&component.value, "gsa-value"));
        body.append(&priority_badge(
            &component.file_identity,
            "gsa-neutral",
            "dialog-information-symbolic",
        ));
        if let Some(session) = &component.session {
            body.append(&label("Imported session", "metadata"));
            body.append(&label(&session.value, "gsa-value"));
            body.append(&priority_badge(
                session.comparison,
                "gsa-neutral",
                "dialog-information-symbolic",
            ));
        }
        row.append(&body);
        row.append(&gtk::Image::from_icon_name("go-next-symbolic"));
        button.set_child(Some(&row));
        let detail = component.detail.clone();
        let open = open.clone();
        button.connect_clicked(move |_| open(DetailContent::Evidence(detail.clone())));
        flow_item(&tiles, &button);
    }
    panel.append(&tiles);
    panel
}

#[derive(Clone, Copy)]
pub(super) struct FramePreference {
    goal: Goal,
    target: u16,
    expanded: bool,
}
pub(super) type Targets = Rc<RefCell<BTreeMap<String, FramePreference>>>;

pub(super) fn frame_panel(view: &ReportView, targets: Targets, open: OpenDetail) -> gtk::Expander {
    let panel = super::super::expander("Frame-limit overview");
    panel.set_expanded(false);
    panel.set_widget_name("frame-limit-overview");
    panel.add_css_class("gsa-overview");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(12);
    let key = view.installation.key.clone();
    let saved = targets
        .borrow()
        .get(&key)
        .copied()
        .unwrap_or(FramePreference {
            goal: view.frame_goal,
            target: view.frame_goal.target().unwrap_or(60),
            expanded: false,
        });
    panel.set_expanded(saved.expanded);
    let expansion_targets = targets.clone();
    let expansion_key = key.clone();
    panel.connect_expanded_notify(move |panel| {
        expansion_targets
            .borrow_mut()
            .entry(expansion_key.clone())
            .or_insert(saved)
            .expanded = panel.is_expanded();
    });
    let goal =
        gtk::DropDown::from_strings(&["Inspect configured caps", "Maximum FPS", "My FPS target"]);
    goal.set_widget_name("frame-goal");
    goal.set_hexpand(true);
    goal.set_selected(match saved.goal {
        Goal::Inspect => 0,
        Goal::Maximum => 1,
        Goal::Target(_) => 2,
        Goal::Unresolved => gtk::INVALID_LIST_POSITION,
    });
    goal.update_property(&[
        Property::Label("Frame-limit comparison goal"),
        Property::Description(
            "Choose what you want to compare. This changes no game setting or recommendation.",
        ),
    ]);
    let input = gtk::SpinButton::with_range(1.0, 1000.0, 1.0);
    input.set_value(f64::from(saved.target));
    input.set_widget_name("frame-target-fps");
    input.set_numeric(true);
    input.update_property(&[
        Property::Label("Target FPS"),
        Property::Description(
            "Comparison goal only. Saved for this installation until the app closes.",
        ),
    ]);
    input.set_sensitive(saved.goal.target().is_some());
    let controls = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .column_spacing(12)
        .row_spacing(8)
        .build();
    let choice = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let caption = label("Your FPS goal", "metadata");
    caption.set_mnemonic_widget(Some(&goal));
    choice.append(&caption);
    choice.append(&goal);
    flow_item(&controls, &choice);
    let field = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let caption = label("Target FPS", "metadata");
    caption.set_mnemonic_widget(Some(&input));
    field.append(&caption);
    input.set_hexpand(true);
    field.append(&input);
    // Hide the whole layout cell: a visible FlowBoxChild around a hidden field
    // can trap Tab navigation on the only remaining control.
    let target_cell = gtk::FlowBoxChild::builder()
        .focusable(false)
        .child(&field)
        .visible(saved.goal.target().is_some())
        .build();
    controls.insert(&target_cell, -1);
    body.append(&controls);
    let explanation = label(saved.goal.explanation(), "metadata");
    explanation.set_widget_name("frame-goal-explanation");
    body.append(&explanation);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.append(&rows);
    let limits = view.frame_limits.clone();
    let detail_prefix = format!("{}:{}:frame-limit", view.installation.key, view.token.0);
    let redraw: Rc<dyn Fn(Goal)> = Rc::new(move |goal| {
        clear(&rows);
        explanation.set_text(goal.explanation());
        let maximum = limits
            .iter()
            .filter_map(|l| l.fps)
            .fold(f64::from(goal.target().unwrap_or(1)), f64::max);
        if limits.is_empty() {
            rows.append(&label(
                "No supported frame caps collected. This does not mean the game is uncapped.",
                "metadata",
            ));
        }
        for (index, limit) in limits.iter().enumerate() {
            rows.append(&frame_row(
                limit,
                goal,
                maximum,
                &format!("{detail_prefix}:{index}"),
                open.clone(),
            ));
        }
    });
    redraw(saved.goal);
    body.append(&label(
        "Your goal stays in this app session. No game setting is changed.",
        "metadata",
    ));
    let note = label(
        "Configured values · Active limiter and measured FPS unverified",
        "metadata",
    );
    note.set_tooltip_text(Some(crate::collection::frame_limits::LIMITATION));
    note.update_property(&[Property::Description(
        crate::collection::frame_limits::LIMITATION,
    )]);
    body.append(&note);
    let weak_input = input.downgrade();
    let weak_field = target_cell.downgrade();
    let toggle_targets = targets.clone();
    let toggle_key = key.clone();
    let draw = redraw.clone();
    goal.connect_selected_notify(move |selector| {
        if let Some(input) = weak_input.upgrade() {
            input.set_sensitive(selector.selected() == 2);
            if let Some(field) = weak_field.upgrade() {
                field.set_visible(selector.selected() == 2);
            }
            let goal = match selector.selected() {
                0 => Goal::Inspect,
                1 => Goal::Maximum,
                2 => Goal::Target(input.value_as_int() as u16),
                _ => Goal::Unresolved,
            };
            toggle_targets
                .borrow_mut()
                .entry(toggle_key.clone())
                .or_insert(saved)
                .goal = goal;
            draw(goal);
        }
    });
    let weak_goal = goal.downgrade();
    input.connect_value_changed(move |input| {
        if weak_goal.upgrade().is_some_and(|g| g.selected() == 2) {
            let target = input.value_as_int() as u16;
            let mut preferences = targets.borrow_mut();
            let preference = preferences.entry(key.clone()).or_insert(saved);
            preference.goal = Goal::Target(target);
            preference.target = target;
            drop(preferences);
            redraw(Goal::Target(target));
        }
    });
    panel.set_child(Some(&body));
    panel.update_property(&[Property::Label("Frame-limit overview")]);
    panel
}

fn frame_row(limit: &Limit, goal: Goal, maximum: f64, id: &str, open: OpenDetail) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_widget_name(id);
    button.add_css_class("gsa-cap-row");
    if limit.attention(goal) {
        button.add_css_class("gsa-goal-attention");
    }
    button.update_property(&[
        Property::Label(&format!(
            "{}: {}. {}. View source and evidence",
            limit.title,
            limit.setting,
            limit.comparison(goal)
        )),
        Property::Description(limit.guidance(goal)),
    ]);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 5);
    content.set_hexpand(true);
    content.append(&label(&limit.title, "metadata"));
    content.append(&label(&limit.setting, "gsa-assignment"));
    content.append(&label(
        &format!("{} · {}", limit.current, limit.comparison(goal)),
        "body",
    ));
    if limit.attention(goal) {
        content.append(&label(limit.guidance(goal), "metadata"));
    }
    if let (Some(fps), Some(_)) = (limit.fps, goal.target()) {
        let bar = gtk::ProgressBar::new();
        bar.set_fraction((fps / maximum).clamp(0.0, 1.0));
        bar.set_can_focus(false);
        bar.add_css_class("gsa-cap-bar");
        bar.update_property(&[Property::Label(&format!(
            "Configured cap: {}. Comparison goal: {}",
            limit.current,
            goal.label()
        ))]);
        content.append(&bar);
    }
    row.append(&content);
    row.append(&gtk::Image::from_icon_name("go-next-symbolic"));
    button.set_child(Some(&row));
    button.set_tooltip_text(Some("View source and evidence"));
    let mut facts = vec![
        format!("Setting: {}", limit.setting),
        format!("Collected value: {}", limit.current),
        format!("Comparison goal: {}", goal.label()),
        format!("{}: {}", limit.comparison(goal), limit.guidance(goal)),
        crate::collection::frame_limits::LIMITATION.into(),
    ];
    facts.extend(limit.facts.clone());
    let detail = EvidenceRow {
        id: id.into(),
        title: limit.title.clone(),
        facts,
    };
    button.connect_clicked(move |_| open(DetailContent::Evidence(detail.clone())));
    button
}

pub(super) fn session_panel(coverage: &SessionCoverage, open: OpenDetail) -> gtk::Expander {
    let panel = super::super::expander("Imported log · Earlier session");
    panel.set_expanded(false);
    panel.set_widget_name("session-evidence-overview");
    panel.add_css_class("gsa-overview");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(12);
    body.append(&label("Optional context from an earlier session. Missing log messages do not indicate a setup problem.", "metadata"));
    let checks = gtk::FlowBox::builder()
        .focusable(false)
        .can_focus(false)
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .column_spacing(12)
        .row_spacing(12)
        .homogeneous(true)
        .build();
    for (title, value) in &coverage.checks {
        let tile = gtk::Box::new(gtk::Orientation::Vertical, 6);
        tile.append(&label(title, "metadata"));
        tile.append(&label(value, "gsa-setting-title"));
        flow_item(&checks, &tile);
    }
    body.append(&checks);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_halign(gtk::Align::Start);
    let detail = gtk::Button::with_label("View imported log details");
    detail.set_widget_name("session-log-details");
    let evidence = coverage.detail.clone();
    detail.connect_clicked(move |_| open(DetailContent::Evidence(evidence.clone())));
    actions.append(&detail);
    body.append(&actions);
    panel.set_child(Some(&body));
    panel.update_property(&[Property::Label("Imported log · Earlier session")]);
    panel
}

pub(super) fn format_api(api: &str) -> String {
    match api {
        "Direct3D 12" => "Direct3D 12 (D3D12)".into(),
        "Direct3D 11" => "Direct3D 11 (D3D11)".into(),
        "Direct3D 10" => "Direct3D 10 (D3D10)".into(),
        "Direct3D 9" => "Direct3D 9 (D3D9)".into(),
        "Direct3D 8" => "Direct3D 8 (D3D8)".into(),
        _ => api.to_owned(),
    }
}

pub(super) fn format_anticheat(hint: &str) -> String {
    match hint {
        "Easy Anti-Cheat" => "Easy Anti-Cheat (EasyAntiCheat)".into(),
        _ => hint.to_owned(),
    }
}

pub(super) fn format_runner_summary(family: &str, version: &str) -> String {
    if family.eq_ignore_ascii_case("unknown")
        && (version.is_empty() || version.eq_ignore_ascii_case("unknown"))
    {
        "Unknown runner".into()
    } else if version.is_empty()
        || version.eq_ignore_ascii_case("unknown")
        || family.eq_ignore_ascii_case(version)
    {
        family.to_owned()
    } else {
        format!("{family} {version}")
    }
}

fn diag_chip(text: &str, tone: &str) -> gtk::Label {
    let chip = label(text, "gsa-diag-chip");
    chip.add_css_class(tone);
    chip.set_halign(gtk::Align::Start);
    chip
}

fn suffix_chip(text: &str, tone: &str) -> gtk::Label {
    let chip = diag_chip(text, tone);
    chip.set_wrap(false);
    chip.set_valign(gtk::Align::Center);
    chip
}

fn info_row(title: &str, subtitle: Option<&str>, icon: Option<&str>) -> adw::ActionRow {
    let row = super::super::action_row(title, subtitle);
    row.set_activatable(false);
    row.set_focusable(false);
    if let Some(icon) = icon {
        row.add_prefix(&gtk::Image::from_icon_name(icon));
    }
    row
}

pub(super) fn diagnostics_panel(view: &ReportView) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 18);
    root.set_widget_name("diagnostics-overview");
    let diag = &view.diagnostics;

    // 1. Game & Binaries
    let game_group = super::super::preferences_group(
        "Game & Binaries",
        Some(
            "Detected platform, executable architecture, graphics APIs, upscalers, and anti-cheat markers.",
        ),
    );
    game_group.set_valign(gtk::Align::Start);
    let arch_text = match diag.game.architecture {
        Some(arch) => format!("{} · {arch}", diag.game.platform),
        None => format!("{} · Architecture unknown", diag.game.platform),
    };
    let platform_row = info_row(
        "Platform & Architecture",
        Some(&arch_text),
        Some("application-x-executable-symbolic"),
    );
    platform_row.add_suffix(&suffix_chip(
        if diag.game.binary_scan_complete {
            "Scan complete"
        } else {
            "Scan incomplete"
        },
        if diag.game.binary_scan_complete {
            "gsa-good"
        } else {
            "gsa-medium"
        },
    ));
    game_group.add(&platform_row);

    let apis_text = if diag.game.graphics_apis.is_empty() {
        "None detected".to_owned()
    } else {
        diag.game
            .graphics_apis
            .iter()
            .map(|api| format_api(api))
            .collect::<Vec<_>>()
            .join(", ")
    };
    game_group.add(&info_row(
        "Detected Graphics APIs",
        Some(&apis_text),
        Some("video-display-symbolic"),
    ));

    if diag.game.components.is_empty() {
        game_group.add(&info_row(
            "Upscalers & Components",
            Some("None detected"),
            Some("applications-graphics-symbolic"),
        ));
    } else {
        let comp_exp = super::super::expander_row(
            "Upscalers & Components",
            Some(&format!("{} detected", diag.game.components.len())),
        );
        comp_exp.add_prefix(&gtk::Image::from_icon_name(
            "applications-graphics-symbolic",
        ));
        comp_exp.set_expanded(true);
        for comp in &diag.game.components {
            let mut details = Vec::new();
            if let Some(arch) = comp.architecture {
                details.push(arch.to_owned());
            }
            if let Some(ver) = &comp.fixed_version {
                details.push(format!("v{ver}"));
            }
            let sub = if details.is_empty() {
                "Detected in game files".to_owned()
            } else {
                details.join(" · ")
            };
            comp_exp.add_row(&info_row(comp.kind, Some(&sub), None));
        }
        game_group.add(&comp_exp);
    }

    let ac_text = if diag.game.anti_cheat_hints.is_empty() {
        "None detected".to_owned()
    } else {
        diag.game
            .anti_cheat_hints
            .iter()
            .map(|h| format_anticheat(h))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let ac_row = info_row(
        "Anti-Cheat Hints",
        Some(&ac_text),
        Some("security-medium-symbolic"),
    );
    if !diag.game.anti_cheat_hints.is_empty() {
        ac_row.add_suffix(&suffix_chip("Anti-cheat present", "gsa-medium"));
    }
    game_group.add(&ac_row);

    // 2. Proton & Runner
    let runner_group = super::super::preferences_group(
        "Proton & Runner",
        Some(
            "Selected Proton/Wine runner, Steam Linux Runtime, app defaults, and supported flags.",
        ),
    );
    runner_group.set_valign(gtk::Align::Start);
    let runner_title = diag
        .runner
        .selection_name
        .as_deref()
        .unwrap_or(diag.runner.family);
    let runner_sub =
        if diag.runner.version.is_empty() || diag.runner.version.eq_ignore_ascii_case("unknown") {
            format_runner_summary(diag.runner.family, &diag.runner.version)
        } else {
            format!("{} · {}", diag.runner.family, diag.runner.version)
        };
    let runner_row = info_row(runner_title, Some(&runner_sub), Some("system-run-symbolic"));
    runner_row.add_suffix(&suffix_chip(
        if diag.runner.selection_found {
            "Installed"
        } else {
            "Not found"
        },
        if diag.runner.selection_found {
            "gsa-good"
        } else {
            "gsa-medium"
        },
    ));
    runner_group.add(&runner_row);

    if let Some(slr) = &diag.runner.steam_linux_runtime {
        runner_group.add(&info_row(
            "Steam Linux Runtime",
            Some(slr),
            Some("package-x-generic-symbolic"),
        ));
    }
    let ll_text = if diag.runner.bundled_vkd3d_low_latency {
        match &diag.runner.bundled_vkd3d_low_latency_revision {
            Some(rev) => format!("Bundled (revision {rev})"),
            None => "Bundled".to_owned(),
        }
    } else {
        "Not bundled".to_owned()
    };
    runner_group.add(&info_row(
        "Bundled VKD3D-Low-Latency",
        Some(&ll_text),
        Some("speedometer-symbolic"),
    ));
    if diag.runner.app_defaults_source.is_some()
        || !diag.runner.app_defaults_vkd3d_tokens.is_empty()
    {
        let mut parts = Vec::new();
        if let Some(src) = diag.runner.app_defaults_source {
            parts.push(src.to_owned());
        }
        if !diag.runner.app_defaults_vkd3d_tokens.is_empty() {
            parts.push(format!(
                "VKD3D tokens: {}",
                diag.runner.app_defaults_vkd3d_tokens.join(", ")
            ));
        }
        runner_group.add(&info_row(
            "Per-Game Runner Defaults",
            Some(&parts.join(" · ")),
            Some("document-properties-symbolic"),
        ));
    }
    if !diag.runner.local_protonfixes.is_empty() {
        let pfix_exp = super::super::expander_row(
            "Local umu-protonfixes",
            Some(&format!(
                "{} gamefix source{} detected",
                diag.runner.local_protonfixes.len(),
                if diag.runner.local_protonfixes.len() == 1 {
                    ""
                } else {
                    "s"
                }
            )),
        );
        pfix_exp.add_prefix(&gtk::Image::from_icon_name("document-properties-symbolic"));
        pfix_exp.set_expanded(true);
        for fix in &diag.runner.local_protonfixes {
            let summary = crate::desktop::online_panel::format_protonfix_summary(&fix.workarounds);
            pfix_exp.add_row(&info_row(
                &format!("{} (AppID {})", fix.source_kind, fix.app_id),
                Some(&summary),
                None,
            ));
        }
        runner_group.add(&pfix_exp);
    }
    let vars_sub = if !diag.runner.script_scanned {
        "Runner script not scanned".to_owned()
    } else if diag.runner.supported_proton_vars.is_empty() {
        "0 supported PROTON_* flags detected".to_owned()
    } else {
        format!(
            "{} supported PROTON_* flags detected",
            diag.runner.supported_proton_vars.len()
        )
    };
    let vars_exp = super::super::expander_row("Supported PROTON_* Variables", Some(&vars_sub));
    vars_exp.add_prefix(&gtk::Image::from_icon_name("utilities-terminal-symbolic"));
    vars_exp.set_expanded(!diag.runner.supported_proton_vars.is_empty());
    if !diag.runner.supported_proton_vars.is_empty() {
        let vars_text = diag.runner.supported_proton_vars.join(", ");
        let vars_row = info_row("Allowlisted variables", Some(&vars_text), None);
        vars_row.set_subtitle_selectable(true);
        vars_row.add_css_class("monospace");
        vars_exp.add_row(&vars_row);
    }
    runner_group.add(&vars_exp);

    // 3. GPU & Vulkan
    let gpu_group = super::super::preferences_group(
        "GPU & Vulkan",
        Some("Detected Vulkan GPUs, kernel drivers, and tracked extensions."),
    );
    gpu_group.set_valign(gtk::Align::Start);
    if diag.system.gpus.is_empty() {
        gpu_group.add(&info_row(
            "GPUs & Vulkan",
            Some("No GPU or Vulkan probe data"),
            Some("video-display-symbolic"),
        ));
    } else {
        let expand_gpus = diag.system.gpus.len() <= 2;
        for gpu in &diag.system.gpus {
            let gpu_title = gpu
                .model_name
                .clone()
                .unwrap_or_else(|| format!("{} GPU ({})", gpu.vendor, gpu.pci_device));
            let mut sub_parts = vec![gpu.vendor.to_owned()];
            if let Some(driver) = gpu.vulkan_driver {
                let dv = match &gpu.vulkan_driver_version {
                    Some(v) => format!("{driver} {v}"),
                    None => driver.to_owned(),
                };
                sub_parts.push(dv);
            }
            if let Some(api) = &gpu.vulkan_api_version {
                sub_parts.push(format!("Vulkan {api}"));
            }
            let gpu_exp = super::super::expander_row(&gpu_title, Some(&sub_parts.join(" · ")));
            gpu_exp.add_prefix(&gtk::Image::from_icon_name("video-display-symbolic"));
            gpu_exp.set_expanded(expand_gpus);

            let kd_text = match (gpu.kernel_driver, &gpu.kernel_driver_version) {
                (Some(d), Some(v)) => format!("{d} {v}"),
                (Some(d), None) => d.to_owned(),
                _ => "Unknown".to_owned(),
            };
            gpu_exp.add_row(&info_row(
                "Kernel Driver",
                Some(&format!(
                    "{kd_text} · {}",
                    if gpu.is_hardware {
                        "Hardware device"
                    } else {
                        "Software/virtual device"
                    }
                )),
                None,
            ));

            let mut exts = Vec::new();
            if gpu.ext_descriptor_heap {
                exts.push("VK_EXT_descriptor_heap");
            }
            if gpu.ext_descriptor_buffer {
                exts.push("VK_EXT_descriptor_buffer");
            }
            if gpu.ext_nv_low_latency2 {
                exts.push("VK_NV_low_latency2");
            }
            let ext_text = if exts.is_empty() {
                "None of the tracked extensions reported".to_owned()
            } else {
                exts.join(", ")
            };
            gpu_exp.add_row(&info_row(
                "Tracked Vulkan Extensions",
                Some(&ext_text),
                None,
            ));
            gpu_group.add(&gpu_exp);
        }
    }

    // 4. Host Capabilities
    let host_group = super::super::preferences_group(
        "Host Capabilities",
        Some("Detected OS distribution, kernel features, audio server, and host wrappers."),
    );
    host_group.set_valign(gtk::Align::Start);
    let mut os_parts = Vec::new();
    if let Some(distro) = diag.system.distro {
        os_parts.push(distro.to_owned());
    }
    if let Some(kernel) = &diag.system.kernel {
        os_parts.push(format!("Kernel {kernel}"));
    }
    if let Some(session) = diag.system.session {
        os_parts.push(session.to_owned());
    }
    let os_text = if os_parts.is_empty() {
        "Host metadata unavailable".to_owned()
    } else {
        os_parts.join(" · ")
    };
    host_group.add(&info_row(
        "OS, Kernel & Session",
        Some(&os_text),
        Some("computer-symbolic"),
    ));

    let bool_state = |name: &str, value: Option<bool>| match value {
        Some(true) => format!("{name}: Available"),
        Some(false) => format!("{name}: Unavailable"),
        None => format!("{name}: Unknown"),
    };
    let caps_text = [
        bool_state("ntsync", diag.system.ntsync_available),
        bool_state("sched_ext", diag.system.sched_ext_active),
        bool_state("PipeWire", diag.system.pipewire_present),
    ]
    .join(" · ");
    host_group.add(&info_row(
        "Kernel & Audio Capabilities",
        Some(&caps_text),
        Some("audio-card-symbolic"),
    ));

    let wrappers_text = match &diag.system.wrappers {
        Some(w) => {
            let mut installed = Vec::new();
            if w.game_performance {
                installed.push("game-performance");
            }
            if w.gamemoderun {
                installed.push("gamemoderun");
            }
            if w.mangohud {
                installed.push("mangohud");
            }
            if w.gamescope {
                installed.push("gamescope");
            }
            if installed.is_empty() {
                "None detected".to_owned()
            } else {
                installed.join(", ")
            }
        }
        None => "Not probed".to_owned(),
    };
    host_group.add(&info_row(
        "Installed Host Wrappers",
        Some(&wrappers_text),
        Some("applications-utilities-symbolic"),
    ));

    let grid = gtk::Box::new(gtk::Orientation::Vertical, 18);
    grid.set_widget_name("diagnostics-grid");
    grid.set_focusable(false);
    grid.set_can_focus(false);
    for pair in [[&game_group, &runner_group], [&gpu_group, &host_group]] {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 18);
        row.add_css_class("gsa-diag-row");
        row.set_homogeneous(true);
        row.set_focusable(false);
        row.set_can_focus(false);
        for group in pair {
            row.append(group);
        }
        grid.append(&row);
    }
    root.append(&grid);

    // 5. Settings Summary
    let sum_group = super::super::preferences_group(
        "Settings Summary",
        Some("Active configuration declarations and detected conflicts."),
    );
    let s = &diag.settings_summary;
    let sum_text = format!(
        "{} recommended · {} to keep · {} active · {} conflicts{}",
        s.recommended_count,
        s.keep_count,
        s.active_count,
        s.conflict_count,
        if s.withheld {
            " · Advice withheld"
        } else {
            ""
        }
    );
    sum_group.add(&info_row(
        "Assessment Breakdown",
        Some(&sum_text),
        Some("view-list-symbolic"),
    ));
    if !s.active_labels.is_empty() {
        let active_exp = super::super::expander_row(
            "Active Settings",
            Some(&format!("{} active", s.active_labels.len())),
        );
        for item in &s.active_labels {
            active_exp.add_row(&info_row(item, None, None));
        }
        sum_group.add(&active_exp);
    }
    if !s.conflict_labels.is_empty() {
        let conflict_exp = super::super::expander_row(
            "Conflicts & Cleanup",
            Some(&format!("{} flagged", s.conflict_labels.len())),
        );
        for item in &s.conflict_labels {
            conflict_exp.add_row(&info_row(item, None, None));
        }
        sum_group.add(&conflict_exp);
    }
    root.append(&sum_group);

    root
}
