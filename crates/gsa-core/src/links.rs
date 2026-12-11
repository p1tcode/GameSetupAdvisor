//! Deterministic 1-click workspace URL constructors for ProtonDB, PCGamingWiki, and upstream umu-protonfixes.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceLinks {
    pub protondb_url: String,
    pub protondb_label: &'static str,
    pub pcgamingwiki_url: String,
    pub pcgamingwiki_label: &'static str,
    pub upstream_protonfixes_url: Option<String>,
}

/// Strict RFC 3986 percent-encoding over UTF-8 bytes with zero external dependencies.
/// Unreserved set: `A-Z`, `a-z`, `0-9`, `-`, `_`, `.`, `~`.
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

/// Construct direct AppID links when a non-zero Steam AppID is known, or search links
/// using the percent-encoded game title otherwise.
pub fn build_links(steam_app_id: Option<u32>, title: &str) -> WorkspaceLinks {
    if let Some(app_id) = steam_app_id.filter(|&id| id > 0) {
        WorkspaceLinks {
            protondb_url: format!("https://www.protondb.com/app/{app_id}"),
            protondb_label: "ProtonDB",
            pcgamingwiki_url: format!("https://www.pcgamingwiki.com/api/appid.php?appid={app_id}"),
            pcgamingwiki_label: "PCGamingWiki",
            upstream_protonfixes_url: Some(format!(
                "https://github.com/Open-Wine-Components/umu-protonfixes/blob/master/gamefixes-steam/{app_id}.py"
            )),
        }
    } else {
        let effective_title = if title.trim().is_empty() || title.chars().any(char::is_control) {
            "Unnamed game"
        } else {
            title.trim()
        };
        let encoded_title = percent_encode(effective_title);
        WorkspaceLinks {
            protondb_url: format!("https://www.protondb.com/search?q={encoded_title}"),
            protondb_label: "Search ProtonDB",
            pcgamingwiki_url: format!(
                "https://www.pcgamingwiki.com/w/index.php?search={encoded_title}"
            ),
            pcgamingwiki_label: "Search PCGamingWiki",
            upstream_protonfixes_url: None,
        }
    }
}
