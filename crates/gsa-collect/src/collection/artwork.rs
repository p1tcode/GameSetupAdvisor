//! Local launcher artwork for the desktop. A cover is independent of assessment evidence.
use super::{
    Game, Launcher, discovery,
    io::{Host, ReadOnly},
};
#[cfg(test)]
use sha2::{Digest, Sha256};
use std::{fmt, path::PathBuf};

#[derive(Clone, PartialEq, Eq)]
pub struct CoverSource {
    launcher: Launcher,
    root: PathBuf,
    id: String,
}

impl fmt::Debug for CoverSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Local cover")
    }
}

impl CoverSource {
    pub fn for_game(game: &Game) -> Option<Self> {
        let launcher = game.instance.launcher;
        let (root, id) = match launcher {
            Launcher::Manual => return None,
            Launcher::Steam if !game.local_id.bytes().all(|c| c.is_ascii_digit()) => return None,
            Launcher::Lutris => {
                let index = game.library_index.as_ref();
                let root = index.map(|i| i.data_root.clone()).unwrap_or_else(|| {
                    discovery::Paths::environment().map_or_else(
                        |_| game.launcher_root.clone(),
                        |paths| {
                            if game.instance.installation == super::InstallationKind::Flatpak {
                                paths.home.join(".var/app/net.lutris.Lutris/data/lutris")
                            } else {
                                paths.data.join("lutris")
                            }
                        },
                    )
                });
                let id = index.and_then(|i| i.cover_slug.as_deref()).or_else(|| {
                    let (slug, stamp) = game.local_id.strip_suffix(".yml")?.rsplit_once('-')?;
                    (stamp.len() == 10 && stamp.bytes().all(|c| c.is_ascii_digit())).then_some(slug)
                })?;
                (root, id)
            }
            Launcher::Bottles => {
                let id = game
                    .local_id
                    .split_once(':')
                    .map(|(_, p)| p)
                    .unwrap_or(&game.local_id);
                (game.config_root.clone(), id)
            }
            _ => (game.launcher_root.clone(), game.local_id.as_str()),
        };
        if id.is_empty()
            || id.len() > 200
            || id == "."
            || id == ".."
            || id.contains(['/', '\\'])
            || id.chars().any(char::is_control)
        {
            return None;
        }
        Some(Self {
            launcher,
            root,
            id: id.into(),
        })
    }

    pub fn load<T>(&self, decode: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
        self.load_from(false, decode)
    }

    pub fn load_banner<T>(&self, decode: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
        self.load_from(true, decode)
    }

    fn load_from<T>(&self, banner: bool, decode: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
        let host = ReadOnly::new(None);
        let root = host
            .resolve_root(&self.root)
            .unwrap_or_else(|_| self.root.clone());
        let provider = crate::providers::for_launcher(self.launcher)?;
        let candidates = if banner {
            provider.banner_candidates(&host, &root, &self.id)
        } else {
            provider.artwork_candidates(&host, &root, &self.id)
        };
        candidates.iter().find_map(|path| {
            let data = host.read(path, 8 * 1024 * 1024).ok()?;
            decode(&data.bytes)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    fn store(root: &Path, relative: &str, bytes: &[u8]) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn source(root: &Path, launcher: Launcher, id: &str) -> CoverSource {
        CoverSource {
            launcher,
            root: root.into(),
            id: id.into(),
        }
    }

    #[test]
    fn steam_matches_the_app_across_cache_layouts_and_skips_broken_covers() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let app = source(root, Launcher::Steam, "730");
        let decode = |b: &[u8]| b.strip_prefix(b"portrait:").map(Vec::from);
        let cache = "appcache/librarycache";
        store(
            root,
            &format!("{cache}/731/library_600x900.jpg"),
            b"portrait:wrong game",
        );
        store(
            root,
            &format!("{cache}/730/library_hero.jpg"),
            b"portrait:wrong orientation",
        );
        assert!(app.load(decode).is_none());
        store(
            root,
            &format!("{cache}/730_library_600x900.jpg"),
            b"portrait:legacy",
        );
        assert_eq!(app.load(decode).unwrap(), b"legacy");
        store(
            root,
            &format!("{cache}/730/{}/library_capsule.jpg", "f".repeat(40)),
            b"portrait:revision",
        );
        store(root, &format!("{cache}/730/library_600x900.jpg"), b"broken");
        assert_eq!(app.load(decode).unwrap(), b"revision");
        store(
            root,
            &format!("{cache}/730/library_600x900.jpg"),
            b"portrait:direct",
        );
        assert_eq!(app.load(decode).unwrap(), b"direct");
    }

    #[test]
    fn other_launchers_use_their_own_cover_identity_and_local_cache() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let get = |launcher| source(root, launcher, "registered-game").load(|b| Some(b.to_vec()));
        store(root, "coverart/registered-game.jpg", b"lutris");
        store(root, "covers/registered-game.png", b"faugus");
        assert_eq!(get(Launcher::Lutris).unwrap(), b"lutris");
        assert_eq!(get(Launcher::Faugus).unwrap(), b"faugus");
        let url = "https://example.invalid/cover.jpg";
        store(root, "legendaryConfig/legendary/metadata/registered-game.json",
              br#"{"metadata":{"keyImages":[{"type":"OfferImageWide","url":"https://example.invalid/wide.jpg"},{"type":"OfferImageTall","url":"https://example.invalid/cover.jpg"}]}}"#);
        assert!(get(Launcher::Heroic).is_none());
        store(
            root,
            &format!("images-cache/{:x}", Sha256::digest(url)),
            b"heroic",
        );
        assert_eq!(get(Launcher::Heroic).unwrap(), b"heroic");
    }

    #[test]
    fn heroic_multi_store_artwork_supports_gog_nile_and_sideload() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();

        // GOG: art_cover cached by SHA-256 digest of URL
        let gog_url = "https://images.gog-statics.com/cover.jpg";
        store(
            root,
            "gog_store/library.json",
            format!(r#"{{"games":[{{"app_name":"1234567890","art_cover":"{gog_url}"}}]}}"#)
                .as_bytes(),
        );
        store(
            root,
            &format!("images-cache/{:x}", Sha256::digest(gog_url)),
            b"gog-cover",
        );
        assert_eq!(
            source(root, Launcher::Heroic, "1234567890")
                .load(|b| Some(b.to_vec()))
                .unwrap(),
            b"gog-cover"
        );

        // Nile: productDetail logoUrl cached by SHA-256 digest of URL
        let nile_url = "https://m.media-amazon.com/images/nile-cover.png";
        store(
            root,
            "nile_config/library.json",
            format!(
                r#"[{{"product":{{"id":"amzn1.adg.product.demo","productDetail":{{"details":{{"logoUrl":"{nile_url}"}}}}}}}}]"#
            )
            .as_bytes(),
        );
        store(
            root,
            &format!("images-cache/{:x}", Sha256::digest(nile_url)),
            b"nile-cover",
        );
        assert_eq!(
            source(root, Launcher::Heroic, "amzn1.adg.product.demo")
                .load(|b| Some(b.to_vec()))
                .unwrap(),
            b"nile-cover"
        );

        // Sideload: supports both local physical art_cover and rejects relative traversal
        let local_cover = root.join("local/sideload-cover.jpg");
        store(root, "local/sideload-cover.jpg", b"sideload-local");
        store(
            root,
            "sideload_apps/library.json",
            format!(
                r#"{{"games":[{{"app_name":"sl-local","art_cover":"{}"}},{{"app_name":"sl-bad","art_cover":"../escape.jpg"}}]}}"#,
                local_cover.display()
            )
            .as_bytes(),
        );
        assert_eq!(
            source(root, Launcher::Heroic, "sl-local")
                .load(|b| Some(b.to_vec()))
                .unwrap(),
            b"sideload-local"
        );
        assert!(
            source(root, Launcher::Heroic, "sl-bad")
                .load(|b| Some(b.to_vec()))
                .is_none()
        );
    }

    #[test]
    fn banner_artwork_prefers_landscape_headers_and_falls_back_to_portrait_covers() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();

        // Steam: falls back to portrait capsule when no header.jpg exists, prefers header.jpg when present
        let steam = source(root, Launcher::Steam, "730");
        store(
            root,
            "appcache/librarycache/730/library_capsule.jpg",
            b"portrait",
        );
        assert_eq!(
            steam.load_banner(|b| Some(b.to_vec())).unwrap(),
            b"portrait"
        );
        store(
            root,
            &format!("appcache/librarycache/730/{}/header.jpg", "a".repeat(40)),
            b"rev-header",
        );
        assert_eq!(
            steam.load_banner(|b| Some(b.to_vec())).unwrap(),
            b"rev-header"
        );
        store(root, "appcache/librarycache/730/header.jpg", b"header");
        assert_eq!(steam.load_banner(|b| Some(b.to_vec())).unwrap(), b"header");

        // Lutris: prefers banners/<slug>.jpg over coverart/<slug>.jpg
        let lutris = source(root, Launcher::Lutris, "wow");
        store(root, "coverart/wow.jpg", b"lutris-cover");
        assert_eq!(
            lutris.load_banner(|b| Some(b.to_vec())).unwrap(),
            b"lutris-cover"
        );
        store(root, "banners/wow.jpg", b"lutris-banner");
        assert_eq!(
            lutris.load_banner(|b| Some(b.to_vec())).unwrap(),
            b"lutris-banner"
        );

        // Heroic Epic: prefers OfferImageWide for banner while keeping OfferImageTall for portrait cover
        let wide_url = "https://example.invalid/wide.jpg";
        let tall_url = "https://example.invalid/tall.jpg";
        store(
            root,
            "legendaryConfig/legendary/metadata/epic-demo.json",
            br#"{"metadata":{"keyImages":[{"type":"OfferImageWide","url":"https://example.invalid/wide.jpg"},{"type":"OfferImageTall","url":"https://example.invalid/tall.jpg"}]}}"#,
        );
        store(
            root,
            &format!("images-cache/{:x}", Sha256::digest(wide_url)),
            b"epic-wide",
        );
        store(
            root,
            &format!("images-cache/{:x}", Sha256::digest(tall_url)),
            b"epic-tall",
        );
        let heroic = source(root, Launcher::Heroic, "epic-demo");
        assert_eq!(heroic.load(|b| Some(b.to_vec())).unwrap(), b"epic-tall");
        assert_eq!(
            heroic.load_banner(|b| Some(b.to_vec())).unwrap(),
            b"epic-wide"
        );
    }
}
