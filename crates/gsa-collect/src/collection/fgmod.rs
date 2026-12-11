//! Bounded declaration projection from Goverlay's legacy generated script.
//! Never evaluates control flow, expands shell syntax or reconstructs an environment.
use super::{
    adapters::{Collector, Configuration},
    io::Host,
    model::*,
};
use gsa_core::{launch, model::SettingValue};
use std::{collections::BTreeMap, path::Path};

const START: &str = "# Execute the original command";
const END: &str = "# Filter out leading -- separators (from Steam launch options)";

#[doc(hidden)]
pub fn public_key(key: &str) -> bool {
    matches!(
        key,
        "MANGOHUD"
            | "ENABLE_VKBASALT"
            | "SteamDeck"
            | "LD_PRELOAD"
            | "WINEDLLOVERRIDES"
            | "PROTON_ENABLE_NVAPI"
            | "PROTON_USE_WINED3D"
            | "PROTON_VKD3D_LOWLATENCY"
            | "VKD3D_LOW_LATENCY_OFFSET"
            | "PROTON_ENABLE_NGX_UPDATER"
            | "PROTON_ENABLE_WAYLAND"
            | "PROTON_ENABLE_HDR"
            | "ENABLE_HDR_WSI"
            | "PROTON_NO_ESYNC"
            | "PROTON_NO_FSYNC"
            | "PROTON_USE_NTSYNC"
            | "PROTON_USE_SDL"
            | "PROTON_FORCE_LARGE_ADDRESS_AWARE"
            | "PROTON_HIDE_NVIDIA_GPU"
            | "PROTON_HEAP_DELAY_FREE"
            | "PROTON_FSR4_UPGRADE"
            | "PROTON_DLSS_UPGRADE"
            | "WINE_FULLSCREEN_FSR"
            | "WINE_FULLSCREEN_FSR_STRENGTH"
            | "WINE_CPU_TOPOLOGY"
            | "DXVK_ASYNC"
            | "DXVK_ENABLE_NVAPI"
            | "DXVK_FRAME_RATE"
            | "VKD3D_FRAME_RATE"
            | "DXVK_NVAPI_ALLOW_OTHER_DRIVERS"
            | "DXVK_NVAPI_DRIVER_VERSION"
            | "DISABLE_DXVK_NVAPI_VKREFLEX"
            | "__GL_SYNC_TO_VBLANK"
            | "__GL_THREADED_OPTIMIZATIONS"
            | "__GL_MaxFramesAllowed"
            | "__GL_VRR_ALLOWED"
            | "__GL_GSYNC_ALLOWED"
            | "LOW_LATENCY_LAYER"
            | "LOW_LATENCY_LAYER_REFLEX"
    )
}

pub(super) fn parse(
    bytes: &[u8],
) -> Result<(BTreeMap<String, SettingValue>, bool), CollectionIssue> {
    let text = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
    if bytes.len() > super::io::MAX_CONFIG as usize || text.lines().count() > 4096 {
        return Err(CollectionIssue::TooLarge);
    }
    if !text.starts_with("#!/usr/bin/env bash\n")
        || !text
            .lines()
            .any(|l| matches!(l, "# ver 1.7.2" | "# ver 1.7.3"))
    {
        return Err(CollectionIssue::UnknownVersion);
    }
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    let starts: Vec<_> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| **l == START)
        .map(|(i, _)| i)
        .collect();
    let ends: Vec<_> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| **l == END)
        .map(|(i, _)| i)
        .collect();
    let ([start], [end]) = (starts.as_slice(), ends.as_slice()) else {
        return Err(CollectionIssue::Ambiguous);
    };
    if end <= start || end - start > 128 {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let mut result = BTreeMap::new();
    let mut incomplete = false;
    for line in &lines[start + 1..*end] {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let assignments = line
            .strip_prefix("export ")
            .ok_or(CollectionIssue::UnsupportedFormat)?;
        let words = match launch::tokens(assignments) {
            Some(words) => words,
            None => {
                // The generator appends an inherited Wine override. Its value is
                // deliberately not expanded or exported, and never used for advice.
                if assignments.starts_with("WINEDLLOVERRIDES=") {
                    result.insert("WINEDLLOVERRIDES".into(), SettingValue::Unknown);
                    continue;
                }
                // One dynamic export cannot invalidate an independent literal
                // declaration elsewhere. Never interpret any part of this line.
                incomplete = true;
                continue;
            }
        };
        for (word, plain) in words {
            let (key, value) = word
                .split_once('=')
                .ok_or(CollectionIssue::UnsupportedFormat)?;
            if !plain {
                return Err(CollectionIssue::UnsupportedFormat);
            }
            if !public_key(key) {
                continue;
            }
            let value = if matches!(key, "LD_PRELOAD" | "WINEDLLOVERRIDES" | "WINE_CPU_TOPOLOGY") {
                SettingValue::Unknown
            } else {
                value
                    .parse::<i32>()
                    .ok()
                    .filter(|n| (-1..=65536).contains(n))
                    .map(SettingValue::Integer)
                    .unwrap_or(SettingValue::Unknown)
            };
            // Preserve ambiguity; do not claim a last-write-wins shell evaluation.
            result
                .entry(key.into())
                .and_modify(|old| {
                    if *old != value {
                        *old = SettingValue::Unknown;
                    }
                })
                .or_insert(value);
        }
    }
    Ok((result, incomplete))
}

pub(crate) fn collect<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    path: &Path,
) -> Result<(), CollectionIssue> {
    let bytes = c.bytes(path, Area::Tools, "goverlay.fgmod.script")?;
    let (declarations, incomplete) = parse(&bytes)?;
    if incomplete {
        gap(
            &mut c.gaps,
            Area::Tools,
            "goverlay.fgmod.dynamic_exports_omitted",
            CollectionIssue::NotCollected,
        );
    }
    for (key, value) in declarations {
        config
            .tools
            .insert(format!("goverlay.fgmod.export.{key}"), value);
    }
    Ok(())
}
