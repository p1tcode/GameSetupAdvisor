//! Native entry. The self-reexecuted inspector must never initialize a display.
fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(code) = gsa_collect::inspection::dispatch_worker(&arguments) {
        std::process::exit(code);
    }
    let _ = gsa_core::logging::init_global();
    std::panic::set_hook(Box::new(|info| {
        let report = format_panic_report(info);
        gsa_core::logging::record_redacted_panic(&report);
        eprintln!("{report}");
    }));
    if arguments.len() == 2 && arguments[0] == "--launch-splash" {
        let Some(key) = arguments[1].to_str() else {
            eprintln!("Invalid desktop arguments.");
            std::process::exit(2);
        };
        std::process::exit(gsa_desktop::desktop::run_launch_splash(key).into());
    }
    if !arguments.is_empty() {
        eprintln!("Invalid desktop arguments.");
        std::process::exit(2);
    }
    std::process::exit(gsa_desktop::desktop::run().into());
}

fn sanitize_panic_file(file: &str) -> &str {
    if let Some(idx) = file.rfind("/src/") {
        return &file[idx + 1..];
    }
    if let Some(idx) = file.rfind("/crates/") {
        return &file[idx + 1..];
    }
    if file.starts_with('/') {
        return file.rsplit('/').next().unwrap_or("unknown");
    }
    file
}

fn sanitize_thread_name(name: Option<&str>) -> String {
    let raw = name.unwrap_or("main");
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).take(48).collect();
    if cleaned.is_empty() {
        "unnamed".to_owned()
    } else {
        cleaned
    }
}

fn redact_panic_message(msg: &str) -> String {
    let mut sanitized: String = msg
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();

    for key in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
        "USER",
        "LOGNAME",
    ] {
        if let Ok(val) = std::env::var(key)
            && val.len() >= 2
        {
            sanitized = sanitized.replace(&val, "<redacted>");
        }
    }

    let mut out = String::with_capacity(sanitized.len());
    let bytes = sanitized.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &sanitized[i..];
        let at_boundary = i == 0
            || matches!(
                bytes[i - 1],
                b' ' | b'\t' | b'\'' | b'"' | b'=' | b'(' | b'[' | b':' | b','
            );
        let token_end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | ')' | ']' | ',' | ';'))
            .unwrap_or(rest.len());
        let token = &rest[..token_end];
        let is_path_prefix = at_boundary
            && (token.starts_with("file://")
                || token.starts_with("~/")
                || (token.starts_with('/') && token.len() > 1 && token[1..].contains('/')));
        if is_path_prefix {
            out.push_str("<redacted-path>");
            i += token_end;
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    let mut truncated = String::new();
    for ch in out.chars().take(240) {
        truncated.push(ch);
    }
    if out.chars().count() > 240 {
        truncated.push_str("...");
    }
    if truncated.trim().is_empty() {
        "unspecified panic".to_owned()
    } else {
        truncated
    }
}

fn format_panic_report(info: &std::panic::PanicHookInfo<'_>) -> String {
    let thread = sanitize_thread_name(std::thread::current().name());
    let location = info.location().map_or_else(
        || "unknown location".to_owned(),
        |loc| {
            format!(
                "{}:{}:{}",
                sanitize_panic_file(loc.file()),
                loc.line(),
                loc.column()
            )
        },
    );
    let payload = if let Some(s) = info.payload().downcast_ref::<&'static str>() {
        redact_panic_message(s)
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        redact_panic_message(s)
    } else {
        "non-string panic payload".to_owned()
    };
    format!("Desktop panic ({thread}) at {location}: {payload}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_panic_file_strips_absolute_prefixes() {
        assert_eq!(
            sanitize_panic_file("/home/alice/Projects/GameSetupAdvisor/src/desktop/mod.rs"),
            "src/desktop/mod.rs"
        );
        assert_eq!(
            sanitize_panic_file(
                "/home/alice/.cargo/registry/src/index.crates.io-123/gtk4-0.11.5/src/auto/widget.rs"
            ),
            "src/auto/widget.rs"
        );
        assert_eq!(sanitize_panic_file("/home/alice/secret/lib.rs"), "lib.rs");
        assert_eq!(
            sanitize_panic_file("src/desktop/settings_view.rs"),
            "src/desktop/settings_view.rs"
        );
    }

    #[test]
    fn redact_panic_message_hides_paths_and_preserves_static_context() {
        assert_eq!(
            redact_panic_message("called `Option::unwrap()` on a `None` value"),
            "called `Option::unwrap()` on a `None` value"
        );
        let leaked = redact_panic_message(
            "failed to open '/home/secretuser/.config/gamesetupadvisor/global.json' or ~/Games/Foo or file:///var/home/secretuser/bar",
        );
        assert!(!leaked.contains("secretuser"), "{leaked}");
        assert!(!leaked.contains("global.json"), "{leaked}");
        assert!(!leaked.contains("Games/Foo"), "{leaked}");
        assert!(leaked.contains("<redacted-path>"), "{leaked}");
    }
}
