//! Optional names from the installed PCI database. No command or network lookup.
use super::{adapters::Collector, discovery::Paths, io::Host, model::*};
use gsa_core::model::FactKind;
use std::collections::{BTreeMap, BTreeSet};

const MAX_DATABASE: u64 = 4 * 1024 * 1024;
type Id = (u16, u16);

impl GpuNameSource {
    pub fn path(self) -> &'static str {
        match self {
            Self::Hwdata => "hwdata/pci.ids",
            Self::Misc => "misc/pci.ids",
            Self::Share => "pci.ids",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Hwdata => "gpu.names.hwdata",
            Self::Misc => "gpu.names.misc",
            Self::Share => "gpu.names.share",
        }
    }
}

/// Applied again when displaying saved reports. Reject paths, markup and controls.
pub(super) fn label(raw: &str) -> Option<&str> {
    (!raw.is_empty()
        && raw.len() <= 160
        && raw.trim() == raw
        && raw.as_bytes()[0].is_ascii_alphanumeric()
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" -_+().,[]/".contains(&b))
        && !raw.contains("..")
        && !raw.contains("//")
        && raw.as_bytes().windows(2).all(|pair| {
            (pair[1] != b'/' || pair[0].is_ascii_alphanumeric())
                && (pair[0] != b'/' || pair[1].is_ascii_alphanumeric())
        }))
    .then_some(raw)
}

fn entry(line: &str) -> Option<(u16, &str)> {
    let (id, name) = line.split_once("  ")?;
    if id.len() != 4 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((u16::from_str_radix(id, 16).ok()?, name))
}

fn parse(bytes: &[u8], wanted: &[Id]) -> Result<BTreeMap<Id, String>, CollectionIssue> {
    let text = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
    let wanted: BTreeSet<_> = wanted.iter().copied().collect();
    let mut current = None;
    let mut vendors = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut names = BTreeMap::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("\t\t") {
            continue; // Subsystem labels must not replace the PCI device label.
        }
        if let Some(device_line) = line.strip_prefix('\t') {
            if let (Some(vendor), Some((device, name))) = (current, entry(device_line)) {
                let id = (vendor, device);
                if wanted.contains(&id) {
                    if !seen.insert(id) {
                        return Err(CollectionIssue::Ambiguous);
                    }
                    if let Some(name) = label(name) {
                        names.insert(id, name.to_owned());
                    }
                }
            }
        } else {
            // Unknown sections, including device classes, end vendor scope.
            current = entry(line).map(|(id, _)| id);
            if let Some(vendor) = current
                && wanted.iter().any(|(v, _)| *v == vendor)
                && !vendors.insert(vendor)
            {
                return Err(CollectionIssue::Ambiguous);
            }
        }
    }
    Ok(names)
}

#[doc(hidden)]
pub fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    wanted: &[Id],
) -> BTreeMap<Id, GpuName> {
    if wanted.is_empty() {
        return BTreeMap::new();
    }
    for source in [
        GpuNameSource::Hwdata,
        GpuNameSource::Misc,
        GpuNameSource::Share,
    ] {
        let data = match c.host.read(&paths.share.join(source.path()), MAX_DATABASE) {
            Ok(data) => data,
            Err(CollectionIssue::Missing) => continue,
            Err(issue) => {
                gap(&mut c.gaps, Area::System, source.id(), issue);
                return BTreeMap::new();
            }
        };
        c.observations.push(Observation {
            source: source.id().into(),
            method: Method::Index,
            kind: FactKind::Included,
            sha256: Some(data.hash),
        });
        return match parse(&data.bytes, wanted) {
            Ok(names) => names
                .into_iter()
                .map(|(id, label)| (id, GpuName { label, source }))
                .collect(),
            Err(issue) => {
                gap(&mut c.gaps, Area::System, source.id(), issue);
                BTreeMap::new()
            }
        };
    }
    BTreeMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_device_scope_and_subsystems_remain_distinct() {
        let data = b"# version ignored\n1002  Synthetic AMD\n\t1234  Chip [Radeon Fixture]\n\t\t1234 5678  PRIVATE subsystem\n10de  Synthetic NVIDIA\n\t1234  Chip [GeForce Fixture]\nC 03  Display\n\t1234  PRIVATE class\n";
        let names = parse(data, &[(0x1002, 0x1234), (0x10de, 0x1234)]).unwrap();
        assert_eq!(names[&(0x1002, 0x1234)], "Chip [Radeon Fixture]");
        assert_eq!(names[&(0x10de, 0x1234)], "Chip [GeForce Fixture]");
        assert!(!format!("{names:?}").contains("PRIVATE"));
        for duplicate in ["\t1234  Other", "10de  Repeated\n\t1234  Other"] {
            let data = format!("10de  NVIDIA\n\t1234  Fixture\n{duplicate}\n");
            assert_eq!(
                parse(data.as_bytes(), &[(0x10de, 0x1234)]),
                Err(CollectionIssue::Ambiguous)
            );
        }
        assert_eq!(
            parse(&[0xff], &[(0x10de, 0x1234)]),
            Err(CollectionIssue::UnsupportedFormat)
        );
    }

    #[test]
    fn only_short_display_names_are_retained() {
        for bad in [
            "",
            "/home/PRIVATE",
            "GPU /home/PRIVATE",
            "GPU [/home/PRIVATE]",
            "../PRIVATE",
            "GPU\nPRIVATE",
            "<b>PRIVATE</b>",
            "$(PRIVATE)",
            "GPU@PRIVATE",
            " GPU",
        ] {
            assert!(label(bad).is_none());
        }
        assert!(label(&"x".repeat(161)).is_none());
        assert_eq!(
            label("Navi [Radeon RX Fixture/Fixture XT]"),
            Some("Navi [Radeon RX Fixture/Fixture XT]")
        );
    }
}
