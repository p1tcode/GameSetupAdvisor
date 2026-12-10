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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encodes_rfc3986_unreserved_and_utf8_bytes() {
        assert_eq!(percent_encode("AZaz09-_.~"), "AZaz09-_.~");
        assert_eq!(
            percent_encode("Baldur's Gate 3: Ω"),
            "Baldur%27s%20Gate%203%3A%20%CE%A9"
        );
    }

    #[test]
    fn builds_appid_urls_when_steam_app_id_is_present() {
        let links = build_links(Some(1091500), "Cyberpunk 2077");
        assert_eq!(links.protondb_url, "https://www.protondb.com/app/1091500");
        assert_eq!(links.protondb_label, "ProtonDB");
        assert_eq!(
            links.pcgamingwiki_url,
            "https://www.pcgamingwiki.com/api/appid.php?appid=1091500"
        );
        assert_eq!(links.pcgamingwiki_label, "PCGamingWiki");
        assert_eq!(
            links.upstream_protonfixes_url.as_deref(),
            Some(
                "https://github.com/Open-Wine-Components/umu-protonfixes/blob/master/gamefixes-steam/1091500.py"
            )
        );
    }

    #[test]
    fn builds_search_urls_with_unnamed_fallback_when_app_id_absent_or_zero() {
        let links = build_links(None, "Witcher 3 & DLC");
        assert_eq!(
            links.protondb_url,
            "https://www.protondb.com/search?q=Witcher%203%20%26%20DLC"
        );
        assert_eq!(links.protondb_label, "Search ProtonDB");
        assert_eq!(
            links.pcgamingwiki_url,
            "https://www.pcgamingwiki.com/w/index.php?search=Witcher%203%20%26%20DLC"
        );
        assert_eq!(links.pcgamingwiki_label, "Search PCGamingWiki");
        assert!(links.upstream_protonfixes_url.is_none());

        let zero = build_links(Some(0), "   ");
        assert_eq!(
            zero.protondb_url,
            "https://www.protondb.com/search?q=Unnamed%20game"
        );
        assert!(zero.upstream_protonfixes_url.is_none());
    }

    #[test]
    fn installation_view_links_work_immediately_for_steam_and_non_steam() {
        use crate::workspace::InstallationView;
        let steam = InstallationView {
            key: "steam-native-2183900-0123456789ab".into(),
            title: "Space Marine 2".into(),
            launcher: "Steam",
            kind: "Native",
            manual_profile: None,
            #[cfg(feature = "desktop")]
            cover: None,
        };
        assert_eq!(steam.steam_app_id(), Some(2183900));
        let steam_links = steam.links();
        assert_eq!(
            steam_links.protondb_url,
            "https://www.protondb.com/app/2183900"
        );
        assert_eq!(
            steam_links.pcgamingwiki_url,
            "https://www.pcgamingwiki.com/api/appid.php?appid=2183900"
        );

        let lutris = InstallationView {
            key: "lutris-native-0123456789ab".into(),
            title: "Cyberpunk 2077".into(),
            launcher: "Lutris",
            kind: "Native",
            manual_profile: None,
            #[cfg(feature = "desktop")]
            cover: None,
        };
        assert_eq!(lutris.steam_app_id(), None);
        let lutris_links = lutris.links();
        assert_eq!(
            lutris_links.protondb_url,
            "https://www.protondb.com/search?q=Cyberpunk%202077"
        );
        assert!(lutris_links.upstream_protonfixes_url.is_none());
    }
}
