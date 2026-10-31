use clap::Command;
use gamesetupadvisor::{DISPLAY_NAME, TOOL_ID, VERSION};

const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\nLicense: MIT\n\n",
    "GameSetupAdvisor is an independent project. It is not affiliated with, ",
    "endorsed by or sponsored by Valve (Steam, Proton), the Wine project, ",
    "Lutris, Heroic Games Launcher, Faugus Launcher, GOverlay, Linus Torvalds ",
    "or the Linux Foundation. Product names are used only to describe what ",
    "the tool reads and supports and belong to their owners."
);

pub fn run() {
    Command::new(TOOL_ID)
        .display_name(DISPLAY_NAME)
        .version(VERSION)
        .long_version(LONG_VERSION)
        .about("Read-only, per-game setup advice for Linux®")
        .after_help(concat!(
            "Development scaffold: help and version are available. ",
            "Game analysis is planned; see PLAN.md for the implementation stages.\n",
            "The short command alias is gsadvisor.\n\n",
            "Linux® is the registered trademark of Linus Torvalds ",
            "in the U.S. and other countries."
        ))
        .arg_required_else_help(true)
        .get_matches();
}
