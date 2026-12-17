use super::{Action, Finding, Operation, Value, action};
use gsa_collect::collection::{
    AutomaticReport, SteamWrapperArgument, Wrapper, environment, wrappers,
};

#[doc(hidden)]
pub const PLACEMENT: &str = "steam.wrapper_argument";
#[doc(hidden)]
pub const OVERLAY: &str = "steam.gamescope_overlay";
#[doc(hidden)]
pub const LOCATION: &str = "Steam → Properties → General → Launch Options";

#[derive(Clone, Copy)]
#[doc(hidden)]
pub enum Edit {
    Place(SteamWrapperArgument),
    Overlay { mangoapp_requested: bool },
}

/// The standalone MangoHud command and Gamescope's overlay flag are independent.
/// Match the invocation to its recorded position, including in older snapshots.
#[doc(hidden)]
pub fn overlay_choices(r: &AutomaticReport) -> Option<(bool, bool)> {
    let gs_positions: Vec<usize> = r
        .launch
        .chain
        .wrappers
        .iter()
        .enumerate()
        .filter_map(|(i, w)| (*w == Wrapper::Gamescope).then_some(i))
        .collect();
    let [index] = gs_positions.as_slice() else {
        return None;
    };
    let mangohud_count = r
        .launch
        .chain
        .wrappers
        .iter()
        .filter(|w| **w == Wrapper::Mangohud)
        .count();
    if mangohud_count > 1 {
        return None;
    }
    let regular = mangohud_count == 1;
    let [gamescope] = r.launch.chain.gamescope.as_slice() else {
        return None;
    };
    (gamescope.source == "steam.launch_options" && gamescope.wrapper_index == *index)
        .then_some((regular, gamescope.mangoapp_requested))
}

impl Edit {
    #[doc(hidden)]
    pub fn target(self) -> &'static str {
        match self {
            Self::Place(_) => "steam.wrapper_position",
            Self::Overlay { .. } => "gamescope.overlay",
        }
    }

    #[doc(hidden)]
    pub fn from_capture(r: &AutomaticReport, id: &str) -> Option<Self> {
        if !matches!(id, PLACEMENT | OVERLAY) || !environment::selected_steam_sources_read(r) {
            return None;
        }
        match id {
            PLACEMENT
                if r.launch.chain.wrappers.is_empty() && r.launch.chain.gamescope.is_empty() =>
            {
                Some(Self::Place(r.launch.chain.steam_wrapper_argument?))
            }
            OVERLAY if r.launch.chain.steam_wrapper_argument.is_none() => {
                let (regular, mangoapp_requested) = overlay_choices(r)?;
                regular.then_some(Self::Overlay { mangoapp_requested })
            }
            _ => None,
        }
    }

    #[doc(hidden)]
    pub fn current(self) -> String {
        match self {
            Self::Place(argument) => argument.saved_line(),
            Self::Overlay {
                mangoapp_requested: true,
            } => "mangohud wrapper + --mangoapp".into(),
            Self::Overlay {
                mangoapp_requested: false,
            } => "mangohud wrapper".into(),
        }
    }

    #[doc(hidden)]
    pub fn suggested(self) -> &'static str {
        match self {
            Self::Place(argument) => argument.corrected_line(),
            Self::Overlay { .. } => "--mangoapp",
        }
    }

    #[doc(hidden)]
    pub fn summary(self) -> (&'static str, &'static str) {
        match self {
            Self::Place(_) => (
                "Put the tool before %command%",
                "Steam passes the saved tool name to the game as an argument. Put it before the game command if you want Steam to start the tool.",
            ),
            Self::Overlay {
                mangoapp_requested: true,
            } => (
                "Remove the extra mangohud wrapper",
                "Gamescope already requests its MangoHud overlay. The separate mangohud command adds an unsupported combination.",
            ),
            Self::Overlay {
                mangoapp_requested: false,
            } => (
                "Use Gamescope’s MangoHud overlay",
                "The standalone mangohud wrapper is unsupported with Gamescope. If mangoapp is installed and you want the overlay, use Gamescope’s --mangoapp option.",
            ),
        }
    }

    pub(super) fn action(self, finding: &mut Finding) -> Action {
        let original = self.current();
        match self {
            Self::Place(argument) => {
                let tool = wrappers::name(argument.wrapper());
                let source = match argument.wrapper() {
                    Wrapper::Gamemode => "K008",
                    Wrapper::Mangohud => "K028",
                    _ => "K029",
                };
                finding.sources.retain(|id| id == "K030" || id == source);
                finding.basis.push(format!("The selected Steam Launch Options contain only {original}. Steam passes {tool} as a game argument."));
                let command = argument.corrected_line();
                action(
                    Operation::Set,
                    self.target(),
                    Some(Value::Tokens(
                        command.split_whitespace().map(str::to_owned).collect(),
                    )),
                    &format!("In {LOCATION}, replace {original} with {command}."),
                    &[
                        "Use this edit if you intend to run this game through the named tool and it is available in the game's Steam environment. Preserve deliberate game arguments.",
                    ],
                    Some(&format!(
                        "Restore the original launch options ({original}) to undo the edit."
                    )),
                )
            }
            Self::Overlay { mangoapp_requested } => {
                finding.basis.push(format!("The selected Steam launch command requests both wrappers. Gamescope --mangoapp already requested: {mangoapp_requested}."));
                let edit = if mangoapp_requested {
                    "Keep the existing --mangoapp in the Gamescope options."
                } else {
                    "Add --mangoapp to the Gamescope options before its -- separator."
                };
                action(
                    Operation::Set,
                    self.target(),
                    Some(Value::Tokens(vec!["--mangoapp".into()])),
                    &format!(
                        "In {LOCATION}, remove the separate mangohud wrapper and any --dlsym belonging to it. {edit} Keep the Gamescope executable, its other options, the separator, %command% and the game's arguments."
                    ),
                    &[
                        "Use this edit if you want the in-game overlay inside Gamescope, your Gamescope supports --mangoapp and the mangoapp helper is available in its launch environment.",
                        "Keep a deliberate compositor debugging setup. Check for a separate MangoHud request in your launch options or global environment.",
                    ],
                    Some(
                        "Copy your original Steam Launch Options before editing. Restore that complete line to undo the overlay change.",
                    ),
                )
            }
        }
    }
}
