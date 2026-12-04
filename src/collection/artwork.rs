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
        let metadata = self
            .root
            .join("legendaryConfig/legendary/metadata")
            .join(format!("{}.json", self.id));
        let Ok(game) = discovery::document(host, &metadata, "json") else {
            return vec![];
        };
        let Some(images) = game
            .pointer("/metadata/keyImages")
            .and_then(|v| v.as_array())
        else {
            return vec![];
        };
        // Heroic stores images by URL digest. A metadata URL only selects a local cache file.
        images
            .iter()
            .filter(|image| {
                matches!(
                    image["type"].as_str(),
                    Some("DieselGameBoxTall" | "OfferImageTall")
                )
            })
            .filter_map(|image| image["url"].as_str())
            .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
            .take(8)
            .map(|url| {
                self.root
                    .join("images-cache")
                    .join(format!("{:x}", Sha256::digest(url.as_bytes())))
            })
            .collect()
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
}
