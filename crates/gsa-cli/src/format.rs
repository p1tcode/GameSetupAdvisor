use std::fmt::Write as _;
use std::io::IsTerminal;

/// Semantic styling hint for TTY table cells (ignored when `NO_COLOR` is active or stdout is not a TTY).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CellTone {
    Normal,
    Positive,
    Warning,
    Negative,
    Muted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TableCell {
    pub text: String,
    pub tone: CellTone,
}

impl TableCell {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: CellTone::Normal,
        }
    }

    pub fn styled(text: impl Into<String>, tone: CellTone) -> Self {
        Self {
            text: text.into(),
            tone,
        }
    }
}

/// Determine whether ANSI color sequences should be emitted on stdout (`NO_COLOR`-aware).
pub(crate) fn should_use_color() -> bool {
    should_use_color_with(
        std::io::stdout().is_terminal(),
        std::env::var_os("NO_COLOR").as_deref(),
        std::env::var_os("TERM").as_deref(),
    )
}

pub(crate) fn should_use_color_with(
    is_tty: bool,
    no_color: Option<&std::ffi::OsStr>,
    term: Option<&std::ffi::OsStr>,
) -> bool {
    if !is_tty {
        return false;
    }
    if no_color.is_some_and(|v| !v.is_empty()) {
        return false;
    }
    if term.is_some_and(|v| v == "dumb") {
        return false;
    }
    true
}

/// Format a Unix-epoch millisecond timestamp as UTC ISO-8601 (`YYYY-MM-DDTHH:MM:SSZ`).
///
/// Uses Howard Hinnant's civil-from-days algorithm in pure Rust without external crates.
pub(crate) fn format_iso8601_utc(unix_ms: u64) -> String {
    let total_secs = unix_ms / 1000;
    let secs_of_day = total_secs % 86_400;
    let days = (total_secs / 86_400) as i64;

    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Shift epoch from 1970-01-01 to 0000-03-01.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let month = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = y + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Render an aligned plain or ANSI-colored table depending on `use_color`.
pub(crate) fn render_table(headers: &[&str], rows: &[Vec<TableCell>], use_color: bool) -> String {
    if headers.is_empty() {
        return String::new();
    }
    let cols = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (idx, cell) in row.iter().take(cols).enumerate() {
            let w = cell.text.chars().count();
            if w > widths[idx] {
                widths[idx] = w;
            }
        }
    }

    let mut out = String::new();
    if use_color {
        out.push_str("\x1b[1m");
    }
    for (idx, header) in headers.iter().enumerate() {
        if idx > 0 {
            out.push_str("  ");
        }
        if idx + 1 == cols {
            out.push_str(header);
        } else {
            let pad = widths[idx].saturating_sub(header.chars().count());
            let _ = write!(out, "{header}{}", " ".repeat(pad));
        }
    }
    if use_color {
        out.push_str("\x1b[0m");
    }
    out.push('\n');

    for (idx, width) in widths.iter().enumerate() {
        if idx > 0 {
            out.push_str("  ");
        }
        out.push_str(&"-".repeat((*width).max(1)));
    }
    out.push('\n');

    for row in rows {
        for (idx, width) in widths.iter().enumerate().take(cols) {
            if idx > 0 {
                out.push_str("  ");
            }
            let cell = row.get(idx);
            let text = cell.map(|c| c.text.as_str()).unwrap_or("");
            let tone = cell.map(|c| c.tone).unwrap_or(CellTone::Normal);
            let prefix = if use_color {
                match tone {
                    CellTone::Normal => "",
                    CellTone::Positive => "\x1b[32m",
                    CellTone::Warning => "\x1b[33m",
                    CellTone::Negative => "\x1b[31m",
                    CellTone::Muted => "\x1b[2m",
                }
            } else {
                ""
            };
            let suffix = if !prefix.is_empty() { "\x1b[0m" } else { "" };
            if idx + 1 == cols {
                let _ = write!(out, "{prefix}{text}{suffix}");
            } else {
                let pad = width.saturating_sub(text.chars().count());
                let _ = write!(out, "{prefix}{text}{suffix}{}", " ".repeat(pad));
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn iso8601_utc_formats_known_epochs_and_leap_days() {
        assert_eq!(format_iso8601_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(
            format_iso8601_utc(1_700_000_000_000),
            "2023-11-14T22:13:20Z"
        );
        // 2024-02-29T12:34:56Z (leap year) -> 1709210096s
        assert_eq!(
            format_iso8601_utc(1_709_210_096_999),
            "2024-02-29T12:34:56Z"
        );
        // 2000-02-29T00:00:00Z (400-year leap) -> 951782400s
        assert_eq!(format_iso8601_utc(951_782_400_000), "2000-02-29T00:00:00Z");
        // 2100-03-01T00:00:00Z (non-leap century) -> 4107542400s
        assert_eq!(
            format_iso8601_utc(4_107_542_400_000),
            "2100-03-01T00:00:00Z"
        );
    }

    #[test]
    fn no_color_disables_ansi_even_on_tty() {
        assert!(should_use_color_with(true, None, Some(OsStr::new("xterm"))));
        assert!(should_use_color_with(
            true,
            Some(OsStr::new("")),
            Some(OsStr::new("xterm"))
        ));
        assert!(!should_use_color_with(
            true,
            Some(OsStr::new("1")),
            Some(OsStr::new("xterm"))
        ));
        assert!(!should_use_color_with(
            true,
            Some(OsStr::new("anything")),
            None
        ));
        assert!(!should_use_color_with(
            false,
            None,
            Some(OsStr::new("xterm"))
        ));
        assert!(!should_use_color_with(true, None, Some(OsStr::new("dumb"))));
    }

    #[test]
    fn render_table_omits_ansi_when_color_disabled() {
        let rows = vec![vec![
            TableCell::plain("alpha"),
            TableCell::styled("ok", CellTone::Positive),
        ]];
        let plain = render_table(&["NAME", "STATUS"], &rows, false);
        assert!(!plain.contains('\x1b'));
        assert!(plain.contains("NAME   STATUS"));
        assert!(plain.contains("alpha  ok"));

        let colored = render_table(&["NAME", "STATUS"], &rows, true);
        assert!(colored.contains("\x1b[1m"));
        assert!(colored.contains("\x1b[32mok\x1b[0m"));
    }
}
