use super::*;

fn device(host: &mut Memory, id: u16, class: &str) {
    let root = format!("/fixture/sys/devices/fixture-{id}");
    host.aliases.insert(
        format!("/fixture/sys/bus/pci/devices/device-{id:04}").into(),
        root.clone().into(),
    );
    for (key, value) in [("class", class), ("vendor", "0x1002"), ("device", "0x1234")] {
        host.put(format!("{root}/{key}"), value);
    }
}

#[test]
fn pci_inventory_marks_failed_identity_reads_and_bounds_without_guessing_absence() {
    let mut host = Memory::default();
    device(&mut host, 0, "0x030000");
    let system = system::collect(&mut Collector::new(&host), &paths(), None);
    assert!(system.pci_inventory.unwrap().complete);
    assert_eq!(system.pci_inventory.unwrap().devices_checked, 1);
    for (key, content) in [
        ("class", b"INVALID_PRIVATE".as_slice()),
        ("vendor", b"0x10000"),
        ("device", b"0xPRIVATE"),
        ("class", b"\xff"),
        ("class", b"0x1000000"),
    ] {
        let mut host = Memory::default();
        device(&mut host, 0, "0x030000");
        host.put(format!("/fixture/sys/devices/fixture-0/{key}"), content);
        let mut c = Collector::new(&host);
        let system = system::collect(&mut c, &paths(), None);
        assert!(!system.pci_inventory.unwrap().complete);
        assert!(
            c.gaps
                .iter()
                .any(|g| g.issue == CollectionIssue::UnsupportedFormat)
        );
        assert!(!serde_json::to_string(&system).unwrap().contains("PRIVATE"));
    }
    for id in 1..513 {
        device(&mut host, id, "0x060000");
    }
    let mut c = Collector::new(&host);
    let system = system::collect(&mut c, &paths(), None);
    assert!(!system.pci_inventory.unwrap().complete);
    assert_eq!(system.pci_inventory.unwrap().devices_checked, 512);
    assert!(
        c.gaps
            .iter()
            .any(|g| g.source == "pci.devices" && g.issue == CollectionIssue::Limit)
    );
}

#[test]
fn changed_pci_membership_and_unsafe_roots_cannot_be_complete() {
    struct Changing {
        inner: Memory,
        count: std::cell::Cell<usize>,
    }
    impl Host for Changing {
        fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
            self.inner.read(path, limit)
        }
        fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
            self.inner.resolve_root(path)
        }
        fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            let mut entries = self.inner.list(path)?;
            if path == Path::new("/fixture/sys/bus/pci/devices") {
                if self.count.get() > 0 {
                    entries.pop();
                }
                self.count.set(self.count.get() + 1);
            }
            Ok(entries)
        }
    }
    let mut host = Memory::default();
    device(&mut host, 0, "0x030000");
    let changing = Changing {
        inner: host,
        count: std::cell::Cell::new(0),
    };
    let mut c = Collector::new(&changing);
    assert!(
        !system::collect(&mut c, &paths(), None)
            .pci_inventory
            .unwrap()
            .complete
    );
    assert!(
        c.gaps
            .iter()
            .any(|g| g.source == "pci.devices" && g.issue == CollectionIssue::Changed)
    );
    let mut host = Memory::default();
    host.aliases.insert(
        "/fixture/sys/bus/pci/devices/unsafe".into(),
        "/outside/private".into(),
    );
    let system = system::collect(&mut Collector::new(&host), &paths(), None);
    assert!(!system.pci_inventory.unwrap().complete);
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.starts_with("/outside"))
    );
}

#[test]
fn old_system_captures_do_not_acquire_a_completeness_claim() {
    let old = r#"{"gpus":[],"kernel":null,"session":null,"vulkan_manifest_api_versions":[]}"#;
    let system: System = serde_json::from_str(old).unwrap();
    assert!(system.pci_inventory.is_none());
    assert_eq!(serde_json::to_string(&system).unwrap(), old);
}
