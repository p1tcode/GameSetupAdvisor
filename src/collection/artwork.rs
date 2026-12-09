//! Local launcher artwork for the desktop. A cover is independent of assessment evidence.
use super::{
    Game, Launcher, discovery,
    io::{Host, Kind, ReadOnly},
};
use sha2::{Digest, Sha256};
use std::{fmt, path::PathBuf};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct CoverSource {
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
    pub(crate) fn for_game(game: &Game) -> Option<Self> {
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

    pub(crate) fn load<T>(&self, decode: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
        let host = ReadOnly::new(None);
        let candidates = match self.launcher {
            Launcher::Steam => self.steam_candidates(&host),
            Launcher::Lutris => vec![self.root.join("coverart").join(format!("{}.jpg", self.id))],
            Launcher::Faugus => vec![self.root.join("covers").join(format!("{}.png", self.id))],
            Launcher::Heroic => self.heroic_candidates(&host),
            Launcher::Manual => return None,
        };
        candidates.iter().find_map(|path| {
            let data = host.read(path, 8 * 1024 * 1024).ok()?;
            decode(&data.bytes)
        })
    }

    fn steam_candidates(&self, host: &impl Host) -> Vec<PathBuf> {
        const NAMES: [&str; 3] = [
            "library_capsule.jpg",
            "library_600x900.jpg",
            "library_capsule_2x.jpg",
        ];
        let cache = self.root.join("appcache/librarycache");
        let app = cache.join(&self.id);
        let mut candidates = NAMES.map(|name| app.join(name)).to_vec();
        if let Ok(entries) = host.list(&app) {
            for entry in entries
                .iter()
                .filter(|entry| {
                    let bytes = entry.name.as_encoded_bytes();
                    entry.kind == Kind::Directory
                        && bytes.len() == 40
                        && bytes.iter().all(u8::is_ascii_hexdigit)
                })
                .take(64)
            {
                let revision = app.join(&entry.name);
                candidates.extend(NAMES.map(|name| revision.join(name)));
            }
        }
        candidates.push(cache.join(format!("{}_library_600x900.jpg", self.id)));
        candidates
    }

    fn heroic_candidates(&self, host: &impl Host) -> Vec<PathBuf> {
        let cache_for_url = |url: &str| -> Option<PathBuf> {
            (url.starts_with("https://") || url.starts_with("http://")).then(|| {
                self.root
                    .join("images-cache")
                    .join(format!("{:x}", Sha256::digest(url.as_bytes())))
            })
        };

        // 1. Epic Games (Legendary) metadata
        let metadata = self
            .root
            .join("legendaryConfig/legendary/metadata")
            .join(format!("{}.json", self.id));
        if let Ok(game) = discovery::document(host, &metadata, "json")
            && let Some(images) = game
                .pointer("/metadata/keyImages")
                .and_then(|v| v.as_array())
        {
            // Heroic stores images by URL digest. A metadata URL only selects a local cache file.
            let candidates: Vec<_> = images
                .iter()
                .filter(|image| {
                    matches!(
                        image["type"].as_str(),
                        Some("DieselGameBoxTall" | "OfferImageTall")
                    )
                })
                .filter_map(|image| image["url"].as_str())
                .filter_map(cache_for_url)
                .take(8)
                .collect();
            if !candidates.is_empty() {
                return candidates;
            }
        }

        let mut candidates = Vec::new();
        fn push_unique(candidates: &mut Vec<PathBuf>, path: PathBuf) {
            if !candidates.contains(&path) && candidates.len() < 8 {
                candidates.push(path);
            }
        }

        // 2. GOG (`gog_store/library.json`)
        if let Ok(gog_lib) =
            discovery::document(host, &self.root.join("gog_store/library.json"), "json")
            && let Some(entries) = gog_lib
                .get("games")
                .and_then(|v| v.as_array())
                .or_else(|| gog_lib.as_array())
            && let Some(entry) = entries.iter().find(|item| {
                super::formats::string(item, &["app_name"])
                    .or_else(|| super::formats::string(item, &["appName"]))
                    == Some(self.id.as_str())
            })
        {
            for field in ["art_cover", "art_square"] {
                if let Some(url) = super::formats::string(entry, &[field])
                    && let Some(cached) = cache_for_url(url)
                {
                    push_unique(&mut candidates, cached);
                }
            }
        }
        if !candidates.is_empty() {
            return candidates;
        }

        // 3. Amazon Games / Nile (`nile_config/library.json` or `nile_config/nile/library.json`)
        for rel in ["nile_config/library.json", "nile_config/nile/library.json"] {
            let Ok(nile_lib) = discovery::document(host, &self.root.join(rel), "json") else {
                continue;
            };
            let Some(entries) = nile_lib
                .as_array()
                .or_else(|| nile_lib.get("games").and_then(|v| v.as_array()))
            else {
                continue;
            };
            let Some(entry) = entries.iter().find(|item| {
                super::formats::string(item, &["id"])
                    .or_else(|| super::formats::string(item, &["app_name"]))
                    .or_else(|| super::formats::string(item, &["appName"]))
                    .or_else(|| super::formats::string(item, &["product", "id"]))
                    == Some(self.id.as_str())
            }) else {
                continue;
            };
            for path in [
                &["art_cover"][..],
                &["art_square"][..],
                &["product", "productDetail", "details", "logoUrl"][..],
                &["product", "productDetail", "details", "backgroundUrl1"][..],
            ] {
                if let Some(url) = super::formats::string(entry, path)
                    && let Some(cached) = cache_for_url(url)
                {
                    push_unique(&mut candidates, cached);
                }
            }
            if !candidates.is_empty() {
                return candidates;
            }
        }

        // 4. Sideloaded apps (`sideload_apps/library.json`)
        if let Ok(sideload_lib) =
            discovery::document(host, &self.root.join("sideload_apps/library.json"), "json")
            && let Some(entries) = sideload_lib
                .get("games")
                .and_then(|v| v.as_array())
                .or_else(|| sideload_lib.as_array())
            && let Some(entry) = entries.iter().find(|item| {
                super::formats::string(item, &["app_name"])
                    .or_else(|| super::formats::string(item, &["appName"]))
                    == Some(self.id.as_str())
            })
        {
            for field in ["art_cover", "art_square"] {
                if let Some(art) = super::formats::string(entry, &[field]) {
                    if let Some(cached) = cache_for_url(art) {
                        push_unique(&mut candidates, cached);
                    } else if crate::guard::physical_syntax(std::path::Path::new(art)) {
                        push_unique(&mut candidates, PathBuf::from(art));
                    }
                }
            }
        }

        candidates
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
}
