use clap::{Arg, ArgAction, Command};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shell {
    Bash,
    Zsh,
    Fish,
}

impl Shell {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw {
            "bash" => Some(Self::Bash),
            "zsh" => Some(Self::Zsh),
            "fish" => Some(Self::Fish),
            _ => None,
        }
    }
}

const BIN_NAMES: [&str; 2] = ["gsadvisor", "gamesetupadvisor"];

fn visible_subcommands(cmd: &Command) -> Vec<&Command> {
    cmd.get_subcommands()
        .filter(|sub| !sub.is_hide_set())
        .collect()
}

fn visible_options(cmd: &Command) -> Vec<&Arg> {
    cmd.get_arguments()
        .filter(|arg| !arg.is_hide_set() && !arg.is_positional())
        .collect()
}

fn visible_positionals(cmd: &Command) -> Vec<&Arg> {
    cmd.get_arguments()
        .filter(|arg| !arg.is_hide_set() && arg.is_positional())
        .collect()
}

fn option_takes_value(arg: &Arg) -> bool {
    matches!(
        arg.get_action(),
        ArgAction::Set | ArgAction::Append | ArgAction::Count
    ) && arg.get_num_args().is_none_or(|r| r.max_values() > 0)
        && !matches!(
            arg.get_action(),
            ArgAction::SetTrue | ArgAction::SetFalse | ArgAction::Help | ArgAction::Version
        )
}

fn option_tokens(arg: &Arg) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(long) = arg.get_long() {
        out.push(format!("--{long}"));
    }
    if let Some(short) = arg.get_short() {
        out.push(format!("-{short}"));
    }
    out
}

fn possible_values(arg: &Arg) -> Vec<String> {
    arg.get_possible_values()
        .into_iter()
        .filter(|pv| !pv.is_hide_set())
        .map(|pv| pv.get_name().to_owned())
        .collect()
}

fn collect_paths<'a>(
    cmd: &'a Command,
    path: Vec<String>,
    out: &mut Vec<(Vec<String>, &'a Command)>,
) {
    out.push((path.clone(), cmd));
    for sub in visible_subcommands(cmd) {
        let mut next = path.clone();
        next.push(sub.get_name().to_owned());
        collect_paths(sub, next, out);
    }
}

fn escape_single_quotes(s: &str) -> String {
    s.replace('\'', "'\\''")
}

fn bash_completions(root: &Command) -> String {
    let mut nodes = Vec::new();
    collect_paths(root, Vec::new(), &mut nodes);

    let mut out = String::from(
        "# Bash completion for gsadvisor / gamesetupadvisor\n\
         # Generated deterministically from the clap::Command tree.\n\n\
         _gsadvisor_completions() {\n\
         \x20   local cur prev\n\
         \x20   COMPREPLY=()\n\
         \x20   cur=\"${COMP_WORDS[COMP_CWORD]}\"\n\
         \x20   prev=\"\"\n\
         \x20   if [[ $COMP_CWORD -gt 0 ]]; then\n\
         \x20       prev=\"${COMP_WORDS[COMP_CWORD-1]}\"\n\
         \x20   fi\n\
         \x20   local cmd_path=\"root\"\n\
         \x20   local i=1\n\
         \x20   while [[ $i -lt $COMP_CWORD ]]; do\n\
         \x20       local word=\"${COMP_WORDS[$i]}\"\n\
         \x20       case \"$word\" in\n\
         \x20           -*) ;;\n\
         \x20           *)\n\
         \x20               case \"$cmd_path/$word\" in\n",
    );

    for (path, sub) in &nodes {
        let children = visible_subcommands(sub);
        if children.is_empty() {
            continue;
        }
        let parent_key = if path.is_empty() {
            "root".to_owned()
        } else {
            format!("root/{}", path.join("/"))
        };
        for child in children {
            let name = child.get_name();
            let _ = writeln!(
                out,
                "                    \"{parent_key}/{name}\") cmd_path=\"{parent_key}/{name}\" ;;"
            );
        }
    }

    out.push_str(
        "                esac\n\
         \x20               ;;\n\
         \x20       esac\n\
         \x20       ((i++))\n\
         \x20   done\n\n\
         \x20   case \"$cmd_path\" in\n",
    );

    for (path, cmd) in &nodes {
        let key = if path.is_empty() {
            "root".to_owned()
        } else {
            format!("root/{}", path.join("/"))
        };
        let _ = writeln!(out, "        \"{key}\")");

        // Handle option value completions first.
        let mut value_cases = Vec::new();
        for arg in visible_options(cmd) {
            if !option_takes_value(arg) {
                continue;
            }
            let pvs = possible_values(arg);
            if pvs.is_empty() {
                continue;
            }
            let tokens = option_tokens(arg);
            if !tokens.is_empty() {
                value_cases.push((tokens.join("|"), pvs.join(" ")));
            }
        }
        if !value_cases.is_empty() {
            out.push_str("            case \"$prev\" in\n");
            for (pat, vals) in value_cases {
                let _ = writeln!(
                    out,
                    "                {pat}) COMPREPLY=( $(compgen -W \"{vals}\" -- \"$cur\") ); return 0 ;;"
                );
            }
            out.push_str("            esac\n");
        }

        let mut words: Vec<String> = visible_subcommands(cmd)
            .into_iter()
            .map(|c| c.get_name().to_owned())
            .collect();
        for arg in visible_options(cmd) {
            words.extend(option_tokens(arg));
        }
        words.push("--help".to_owned());
        words.push("-h".to_owned());
        if path.is_empty() {
            words.push("--version".to_owned());
            words.push("-V".to_owned());
        }
        for pos in visible_positionals(cmd) {
            words.extend(possible_values(pos));
        }
        let joined = words.join(" ");
        let _ = writeln!(
            out,
            "            COMPREPLY=( $(compgen -W \"{joined}\" -- \"$cur\") )\n\
             \x20           return 0\n\
             \x20           ;;"
        );
    }

    out.push_str("    esac\n}\n\n");
    for bin in BIN_NAMES {
        let _ = writeln!(out, "complete -F _gsadvisor_completions {bin}");
    }
    out
}

fn zsh_fn_name(path: &[String]) -> String {
    if path.is_empty() {
        "_gsadvisor".to_owned()
    } else {
        format!(
            "_gsadvisor_{}",
            path.iter()
                .map(|s| s.replace('-', "_"))
                .collect::<Vec<_>>()
                .join("_")
        )
    }
}

fn zsh_escape_desc(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('\'', "'\\''")
        .replace(':', "\\:")
        .replace('[', "\\[")
        .replace(']', "\\]")
        .replace('\n', " ")
}

fn zsh_completions(root: &Command) -> String {
    let mut nodes = Vec::new();
    collect_paths(root, Vec::new(), &mut nodes);

    let mut out = format!(
        "#compdef {}\n\
         # Zsh completion for gsadvisor / gamesetupadvisor\n\
         # Generated deterministically from the clap::Command tree.\n\n",
        BIN_NAMES.join(" ")
    );

    for (path, cmd) in nodes.iter().rev() {
        let fn_name = zsh_fn_name(path);
        let children = visible_subcommands(cmd);
        let options = visible_options(cmd);
        let positionals = visible_positionals(cmd);

        let _ = writeln!(out, "{fn_name}() {{");
        if !children.is_empty() {
            out.push_str("    local context state state_descr line\n");
            out.push_str("    typeset -A opt_args\n");
        }
        out.push_str("    _arguments -C \\\n");

        for arg in &options {
            let desc = arg
                .get_help()
                .map(|h| zsh_escape_desc(&h.to_string()))
                .unwrap_or_default();
            let val_spec = if option_takes_value(arg) {
                let vname = arg
                    .get_value_names()
                    .and_then(|v| v.first())
                    .map(|v| v.as_str())
                    .unwrap_or("VALUE");
                let pvs = possible_values(arg);
                if pvs.is_empty() {
                    format!(":{vname}: ")
                } else {
                    format!(":{vname}:({})", pvs.join(" "))
                }
            } else {
                String::new()
            };
            let repeat = if matches!(arg.get_action(), ArgAction::Append) {
                "*"
            } else {
                ""
            };
            for tok in option_tokens(arg) {
                let _ = writeln!(out, "        '{repeat}{tok}[{desc}]{val_spec}' \\");
            }
        }
        out.push_str("        '(-h --help)'{-h,--help}'[Print help]' \\\n");
        if path.is_empty() {
            out.push_str("        '(-V --version)'{-V,--version}'[Print version]' \\\n");
        }

        if !children.is_empty() {
            out.push_str("        '1:command:->cmds' \\\n");
            out.push_str("        '*::arg:->args'\n\n");
            out.push_str("    case \"$state\" in\n");
            out.push_str("        cmds)\n");
            out.push_str("            local -a commands=(\n");
            for child in &children {
                let name = child.get_name();
                let about = child
                    .get_about()
                    .map(|a| zsh_escape_desc(&a.to_string()))
                    .unwrap_or_default();
                let _ = writeln!(out, "                '{name}:{about}'");
            }
            out.push_str("            )\n");
            out.push_str("            _describe 'command' commands\n");
            out.push_str("            ;;\n");
            out.push_str("        args)\n");
            out.push_str("            case \"$line[1]\" in\n");
            for child in &children {
                let name = child.get_name();
                let mut child_path = path.clone();
                child_path.push(name.to_owned());
                let child_fn = zsh_fn_name(&child_path);
                let _ = writeln!(out, "                {name}) {child_fn} ;;");
            }
            out.push_str("            esac\n");
            out.push_str("            ;;\n");
            out.push_str("    esac\n");
        } else {
            for (idx, pos) in positionals.iter().enumerate() {
                let n = idx + 1;
                let vname = pos
                    .get_value_names()
                    .and_then(|v| v.first())
                    .map(|v| v.as_str())
                    .unwrap_or_else(|| pos.get_id().as_str());
                let pvs = possible_values(pos);
                let action = if pvs.is_empty() {
                    " ".to_owned()
                } else {
                    format!("({})", pvs.join(" "))
                };
                let _ = writeln!(out, "        '{n}:{vname}:{action}' \\");
            }
            // Terminate trailing backslash cleanly with empty ret check.
            out.push_str("        && return 0\n");
        }
        out.push_str("}\n\n");
    }

    out.push_str("_gsadvisor \"$@\"\n");
    out
}

fn fish_completions(root: &Command) -> String {
    let mut nodes = Vec::new();
    collect_paths(root, Vec::new(), &mut nodes);

    let mut out = String::from(
        "# Fish completion for gsadvisor / gamesetupadvisor\n\
         # Generated deterministically from the clap::Command tree.\n\n",
    );

    for bin in BIN_NAMES {
        let _ = writeln!(out, "complete -c {bin} -e");
    }
    out.push('\n');

    for (path, cmd) in &nodes {
        let cond = if path.is_empty() {
            "__fish_use_subcommand".to_owned()
        } else if path.len() == 1 {
            let sub = &path[0];
            let sub_children: Vec<String> = visible_subcommands(cmd)
                .into_iter()
                .map(|c| c.get_name().to_owned())
                .collect();
            if sub_children.is_empty() {
                format!("__fish_seen_subcommand_from {sub}")
            } else {
                format!(
                    "__fish_seen_subcommand_from {sub}; and not __fish_seen_subcommand_from {}",
                    sub_children.join(" ")
                )
            }
        } else {
            path.iter()
                .map(|p| format!("__fish_seen_subcommand_from {p}"))
                .collect::<Vec<_>>()
                .join("; and ")
        };

        for bin in BIN_NAMES {
            for child in visible_subcommands(cmd) {
                let name = child.get_name();
                let desc = child
                    .get_about()
                    .map(|a| escape_single_quotes(&a.to_string().replace('\n', " ")))
                    .unwrap_or_default();
                let _ = writeln!(
                    out,
                    "complete -c {bin} -f -n '{cond}' -a '{name}' -d '{desc}'"
                );
            }
            for arg in visible_options(cmd) {
                let desc = arg
                    .get_help()
                    .map(|h| escape_single_quotes(&h.to_string().replace('\n', " ")))
                    .unwrap_or_default();
                let mut flags = String::new();
                if let Some(short) = arg.get_short() {
                    let _ = write!(flags, " -s {short}");
                }
                if let Some(long) = arg.get_long() {
                    let _ = write!(flags, " -l {long}");
                }
                if option_takes_value(arg) {
                    flags.push_str(" -r");
                    let pvs = possible_values(arg);
                    if !pvs.is_empty() {
                        let _ = write!(flags, " -f -a '{}'", pvs.join(" "));
                    }
                }
                let _ = writeln!(out, "complete -c {bin} -n '{cond}'{flags} -d '{desc}'");
            }
            for pos in visible_positionals(cmd) {
                let pvs = possible_values(pos);
                if !pvs.is_empty() {
                    let desc = pos
                        .get_help()
                        .map(|h| escape_single_quotes(&h.to_string().replace('\n', " ")))
                        .unwrap_or_default();
                    let _ = writeln!(
                        out,
                        "complete -c {bin} -f -n '{cond}' -a '{}' -d '{desc}'",
                        pvs.join(" ")
                    );
                }
            }
        }
    }

    out
}

pub(crate) fn render_completions(cmd: &Command, shell: Shell) -> String {
    match shell {
        Shell::Bash => bash_completions(cmd),
        Shell::Zsh => zsh_completions(cmd),
        Shell::Fish => fish_completions(cmd),
    }
}

fn roff_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for (idx, line) in raw.lines().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let escaped = line.replace('\\', "\\\\").replace('-', "\\-");
        if escaped.starts_with('.') || escaped.starts_with('\'') {
            out.push_str("\\&");
        }
        out.push_str(&escaped);
    }
    out
}

fn format_arg_synopsis(arg: &Arg) -> String {
    if arg.is_positional() {
        let name = arg
            .get_value_names()
            .and_then(|v| v.first())
            .map(|v| v.as_str())
            .unwrap_or_else(|| arg.get_id().as_str());
        if arg.is_required_set() {
            format!("<{name}>")
        } else {
            format!("[{name}]")
        }
    } else {
        let mut flag = String::new();
        if let Some(long) = arg.get_long() {
            let _ = write!(flag, "--{long}");
        } else if let Some(short) = arg.get_short() {
            let _ = write!(flag, "-{short}");
        }
        if option_takes_value(arg) {
            let vname = arg
                .get_value_names()
                .and_then(|v| v.first())
                .map(|v| v.as_str())
                .unwrap_or("VALUE");
            let _ = write!(flag, " <{vname}>");
        }
        if arg.is_required_set() {
            flag
        } else {
            format!("[{flag}]")
        }
    }
}

fn render_command_args_roff(out: &mut String, cmd: &Command) {
    let positionals = visible_positionals(cmd);
    let options = visible_options(cmd);
    for pos in positionals {
        let name = pos
            .get_value_names()
            .and_then(|v| v.first())
            .map(|v| v.as_str())
            .unwrap_or_else(|| pos.get_id().as_str());
        let _ = writeln!(out, ".TP\n.B {}", roff_escape(&format!("<{name}>")));
        if let Some(help) = pos.get_help() {
            let _ = writeln!(out, "{}", roff_escape(&help.to_string()));
        }
        let pvs = possible_values(pos);
        if !pvs.is_empty() {
            let _ = writeln!(out, "Possible values: {}.", roff_escape(&pvs.join(", ")));
        }
    }
    for opt in options {
        let mut names = option_tokens(opt).join(", ");
        if option_takes_value(opt) {
            let vname = opt
                .get_value_names()
                .and_then(|v| v.first())
                .map(|v| v.as_str())
                .unwrap_or("VALUE");
            let _ = write!(names, " <{vname}>");
        }
        let _ = writeln!(out, ".TP\n.B {}", roff_escape(&names));
        if let Some(help) = opt.get_help() {
            let _ = writeln!(out, "{}", roff_escape(&help.to_string()));
        }
        let pvs = possible_values(opt);
        if !pvs.is_empty() {
            let _ = writeln!(out, "Possible values: {}.", roff_escape(&pvs.join(", ")));
        }
    }
}

pub(crate) fn render_manpage(root: &Command) -> String {
    let version = root.get_version().unwrap_or(gsa_core::VERSION);
    let mut out = format!(
        ".\\\" Generated deterministically from the clap::Command tree.\n\
         .TH GSADVISOR 1 \"\" \"GameSetupAdvisor {}\" \"User Commands\"\n\
         .SH NAME\n\
         gsadvisor, gamesetupadvisor \\- {}\n\
         .SH SYNOPSIS\n\
         .B gsadvisor\n\
         <COMMAND> [OPTIONS]\n",
        roff_escape(version),
        roff_escape(
            &root
                .get_about()
                .map(|a| a.to_string())
                .unwrap_or_else(|| "Read-only, per-game setup advice for Linux".to_owned())
        )
    );

    out.push_str(".SH DESCRIPTION\n");
    if let Some(about) = root.get_about() {
        let _ = writeln!(out, "{}\n.PP", roff_escape(&about.to_string()));
    }
    if let Some(after) = root.get_after_help() {
        for para in after.to_string().split('\n') {
            if para.trim().is_empty() {
                out.push_str(".PP\n");
            } else {
                let _ = writeln!(out, "{}", roff_escape(para));
            }
        }
    }

    out.push_str(".SH OPTIONS\n");
    out.push_str(".TP\n.B \\-h, \\-\\-help\nPrint help information.\n");
    out.push_str(".TP\n.B \\-V, \\-\\-version\nPrint version and license information.\n");
    render_command_args_roff(&mut out, root);

    out.push_str(".SH SUBCOMMANDS\n");
    let mut nodes = Vec::new();
    collect_paths(root, Vec::new(), &mut nodes);
    for (path, cmd) in nodes.into_iter().skip(1) {
        let full_name = format!("gsadvisor {}", path.join(" "));
        let mut synopsis_parts: Vec<String> = Vec::new();
        if !visible_subcommands(cmd).is_empty() {
            synopsis_parts.push("<SUBCOMMAND>".to_owned());
        }
        for arg in cmd.get_arguments().filter(|a| !a.is_hide_set()) {
            synopsis_parts.push(format_arg_synopsis(arg));
        }
        let _ = writeln!(out, ".SS {}", roff_escape(&full_name));
        let _ = writeln!(
            out,
            ".B {}\n{}\n.PP",
            roff_escape(&full_name),
            roff_escape(&synopsis_parts.join(" "))
        );
        if let Some(about) = cmd.get_about() {
            let _ = writeln!(out, "{}", roff_escape(&about.to_string()));
        }
        render_command_args_roff(&mut out, cmd);
        if let Some(after) = cmd.get_after_help() {
            out.push_str(".PP\n");
            for line in after.to_string().lines() {
                if line.trim().is_empty() {
                    out.push_str(".PP\n");
                } else {
                    let _ = writeln!(out, "{}", roff_escape(line));
                }
            }
        }
    }

    out.push_str(
        ".SH ENVIRONMENT\n\
         .TP\n.B XDG_CONFIG_HOME\nConfiguration root (registrations, integrations, launch profiles, network preferences).\n\
         .TP\n.B XDG_DATA_HOME\nSnapshot storage root.\n\
         .TP\n.B XDG_STATE_HOME\nSnapshot user marks and exported diagnostics bundles.\n\
         .TP\n.B NO_COLOR\nDisable ANSI color output in terminal tables when non\\-empty.\n\
         .TP\n.B GSA_LOG\nMinimum tracing level for the path\\-redacted diagnostics ring buffer (error, warn, info, debug, trace).\n\
         .SH EXIT STATUS\n\
         .TP\n.B 0\nSuccess.\n\
         .TP\n.B 1\nUnexpected execution or I/O failure.\n\
         .TP\n.B 2\nInvalid CLI usage, missing target, or safety validation rejection.\n\
         .TP\n.B 3\nPartial analysis report (expected when manual facts are incomplete or runtime use is unverified).\n\
         .TP\n.B 4\nBlocked by the running\\-game process guard.\n\
         .TP\n.B 5\nAborted mid\\-collection because a target game process started.\n",
    );

    out
}
