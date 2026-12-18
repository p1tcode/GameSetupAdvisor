// Focused types for projected setting cards and values.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationCardKind {
    FrameLimit,
    Vsync,
    Cs2LowLatency,
    GameMode,
    MangoHud,
    Gamescope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdviceCardKind {
    Standard,
    GameModePriorityOverlap,
    GameModePowerOverlap,
    GameModeFalcondOverlap,
    Cs2LowLatency,
    NativeProtonDeclarations,
    Sm2Vkd3dContext,
    GameSpecific,
    FrameLimit,
    Vsync,
    PacingCleanup,
    GamescopeFix(gsa_launch::gamescope_profile::GamescopeAdviceFix),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    SteamBuild,
    PrefixMatch,
    RunnerComponent,
    GpuInventory,
    UnmappedDeclaration,
    LauncherConfiguration,
    LauncherControl,
    LutrisWine,
    WrapperFile,
    GoverlayProfile,
    GoverlayGamemode,
    GoverlayGamePerformance,
    CpuPolicyControllers,
    ControllerSetting,
    ControllerRequest,
    GraphicsSetting,
    ProtonSetting,
    AssessedSetting,
    Overlap,
    LaunchPlacement,
    Pacing(collection::pacing::OptionKey),
    GamescopeLimit(collection::GamescopeLimitKind),
    Declaration(Option<DeclarationCardKind>),
    Advice { index: usize, kind: AdviceCardKind },
    CyberpunkFrameGeneration,
    AntiCheatModHygiene,
    SessionLog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindingState {
    Keep,
    Change,
    Conditional,
    Draft,
    Conflict,
    LaunchUnresolved,
    Overlap,
    Unknown,
    Observed,
    Historical,
    ImportFailed,
    Withheld,
}
impl FindingState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Keep => "Keep",
            Self::Change => "Change suggested",
            Self::Conditional => "Conditional",
            Self::Draft => "Draft · not approved",
            Self::Conflict => "Advice conflict",
            Self::LaunchUnresolved => "Launch syntax unresolved",
            Self::Overlap => "Multiple declarations",
            Self::Unknown => "Needs evidence",
            Self::Observed => "Collected",
            Self::Historical => "Earlier session",
            Self::ImportFailed => "Import failed",
            Self::Withheld => "Advice withheld",
        }
    }
    pub fn actionable(self) -> bool {
        matches!(self, Self::Keep | Self::Change | Self::Conditional)
    }
}

/// Review order, not a prediction of performance gains or confidence.
/// High is reserved for established problems; uncertainty never qualifies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindingPriority {
    High,
    Medium,
    Low,
    None,
}
impl FindingPriority {
    pub fn label(self) -> &'static str {
        match self {
            Self::High => "High priority",
            Self::Medium => "Medium priority",
            Self::Low => "Low priority",
            Self::None => "Not ranked",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SuggestedChange {
    pub set_value: Option<String>,
    pub headline: String,
    pub reason: String,
    pub targets: Vec<String>,
    pub steps: Option<ManualSteps>,
}

#[derive(Clone, Debug)]
pub struct ManualSteps {
    pub instruction: String,
    pub conditions: Vec<String>,
    pub undo: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SettingView {
    pub kind: CardKind,
    pub area: SetupArea,
    pub title: String,
    pub current: String,
    pub suggested: String,
    pub state: FindingState,
    pub priority: FindingPriority,
    pub change: Option<SuggestedChange>,
    pub detail: EvidenceRow,
    pub preview: Option<DraftPreview>,
    /// Exact, allowlisted option syntax for the compact card. Never raw input.
    pub control: Option<ControlView>,
}

#[derive(Clone, Debug)]
pub struct DraftPreview {
    pub suggested: String,
    pub detail: EvidenceRow,
    pub change: SuggestedChange,
}

impl SettingView {
    pub fn current_caption(&self) -> &'static str {
        match self.state {
            FindingState::Historical => "Reported in log",
            FindingState::ImportFailed => "Import issue",
            _ => "Current",
        }
    }
    pub fn change(&self, preview: bool) -> Option<&SuggestedChange> {
        if preview && let Some(draft) = &self.preview {
            Some(&draft.change)
        } else {
            self.change.as_ref()
        }
    }

    pub fn headline(&self, preview: bool) -> &str {
        self.change(preview).map_or_else(
            || match self.state {
                FindingState::Keep => "Keep this setting",
                FindingState::Change => "Change this setting",
                FindingState::Conditional => "Check conditions before changing",
                FindingState::Conflict => "Recommendation unresolved",
                FindingState::Draft => "Advice awaiting review",
                FindingState::LaunchUnresolved => "Check launch syntax",
                FindingState::Overlap => "Compare configuration sources",
                FindingState::Unknown => "More evidence needed",
                FindingState::Withheld => "Retry assessment before changing",
                FindingState::Observed => "No change assessed",
                FindingState::Historical => "Reported in this log",
                FindingState::ImportFailed => "Log import failed",
            },
            |change| change.headline.as_str(),
        )
    }

    pub fn comparison(&self, preview: bool) -> (&str, &str) {
        if preview && let Some(draft) = &self.preview {
            ("Proposed · draft", &draft.suggested)
        } else if self.state == FindingState::LaunchUnresolved {
            ("Check", &self.suggested)
        } else if self.state == FindingState::Overlap {
            ("Configured precedence", &self.suggested)
        } else if self.state == FindingState::Observed {
            ("Assessment", &self.suggested)
        } else if self.state == FindingState::Historical {
            ("Verification", &self.suggested)
        } else if matches!(
            self.state,
            FindingState::ImportFailed | FindingState::Withheld
        ) {
            ("Next step", &self.suggested)
        } else {
            ("Recommended", &self.suggested)
        }
    }

    pub fn details(&self, preview: bool) -> &EvidenceRow {
        if preview && let Some(draft) = &self.preview {
            &draft.detail
        } else {
            &self.detail
        }
    }

    /// True when this card represents title-specific advisory guidance rather than
    /// a general host, driver, launcher, or Proton setup check.
    pub fn is_game_specific_advice(&self) -> bool {
        matches!(
            self.kind,
            CardKind::CyberpunkFrameGeneration
                | CardKind::Advice {
                    kind: AdviceCardKind::GameSpecific
                        | AdviceCardKind::Cs2LowLatency
                        | AdviceCardKind::Sm2Vkd3dContext,
                    ..
                }
        )
    }

    /// True when this card is a `pacing.conflicting_fps_caps` finding with at least one
    /// `MangoHud.conf` or GOverlay `bgmod.conf` target eligible for bounded `fps_limit` cleanup.
    pub fn is_pacing_cleanup_eligible(&self) -> bool {
        matches!(
            self.kind,
            CardKind::Advice {
                kind: AdviceCardKind::PacingCleanup,
                ..
            }
        )
    }

    /// Returns the deterministic Gamescope profile mutation suggested by this advice card, if any.
    pub fn gamescope_fix(&self) -> Option<gsa_launch::gamescope_profile::GamescopeAdviceFix> {
        match self.kind {
            CardKind::Advice {
                kind: AdviceCardKind::GamescopeFix(fix),
                ..
            } => Some(fix),
            _ => None,
        }
    }
}

pub(super) fn compact_value(value: Option<&SettingValue>) -> String {
    match value {
        None => "Not collected".into(),
        Some(SettingValue::Unknown) => "Unknown".into(),
        Some(SettingValue::Boolean(true)) => "On".into(),
        Some(SettingValue::Boolean(false)) => "Off".into(),
        _ => setting_value(value),
    }
}

pub(super) fn declaration_value(key: &str, value: &SettingValue) -> String {
    match (key, value) {
        ("cs2.saved.setting.r_low_latency", SettingValue::Integer(mode)) => match mode {
            0 => "Off (0)".into(),
            1 => "Enabled (1)".into(),
            2 => "Enabled + Boost (2)".into(),
            _ => "Unknown".into(),
        },
        _ => compact_value(Some(value)),
    }
}
