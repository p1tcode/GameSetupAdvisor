//! Private input paths cannot be printed or serialized as raw paths accidentally.

use std::path::{Path, PathBuf};

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[cfg_attr(feature = "schema", schemars(with = "String", extend("const" = "$GAME")))]
pub struct PrivatePath(PathBuf);

impl PrivatePath {
    pub fn new(path: PathBuf) -> Result<Self, &'static str> {
        if !path.is_absolute()
            || path.as_os_str().len() > 4096
            || path.as_os_str().as_encoded_bytes().contains(&0)
        {
            return Err("game path must be absolute, at most 4096 bytes, and contain no NUL");
        }
        Ok(Self(path))
    }

    // Raw paths are private to storage and guarded collection within the workspace.
    pub fn for_local_storage(&self) -> &Path {
        &self.0
    }

    pub fn for_guard(&self) -> &Path {
        &self.0
    }
}

impl std::fmt::Debug for PrivatePath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("$GAME")
    }
}

impl Serialize for PrivatePath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str("$GAME")
    }
}

impl<'de> Deserialize<'de> for PrivatePath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        if value != "$GAME" {
            return Err(serde::de::Error::custom("expected redacted game path"));
        }
        Ok(Self(PathBuf::from("$GAME")))
    }
}
