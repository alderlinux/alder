//! `MemFs` passes the shared suite, so the fake agrees with the contract the adapters are held to.

use crate::conformance;
use crate::devices::DeviceId;
use crate::{DeviceSpec, FileSpec, MemFs, Path, Size, Tree};

fn make() -> (MemFs, Path) {
    let mut fs = MemFs::new();
    let root = Path::parse("/work").unwrap();
    fs.create_folder(&root).unwrap();
    (fs, root)
}

#[test]
fn memfs_passes_the_shared_suite() {
    assert_eq!(conformance::all(make, std::thread::sleep), Ok(()));
}

#[test]
fn memrecents_passes_the_shared_suite() {
    assert_eq!(
        conformance::recents(crate::MemRecents::new, std::thread::sleep),
        Ok(())
    );
}

#[test]
fn memfs_passes_the_trash_page_suite() {
    assert_eq!(conformance::purging(&make), Ok(()));
}

#[test]
fn memfs_passes_the_details_suite() {
    assert_eq!(conformance::details(&make), Ok(()));
}

impl conformance::Stage for MemFs {
    fn plug_drive(&mut self, label: &str, password: Option<&str>) -> DeviceId {
        let mut spec = DeviceSpec::new(label, crate::DeviceKind::Drive, Size::new(1_000_000))
            .file("hello.txt", FileSpec::text("hello"));
        if let Some(p) = password {
            spec = spec.password(p);
        }
        self.plug_in(spec).unwrap()
    }

    fn plug_phone(&mut self, label: &str) -> DeviceId {
        self.plug_in(DeviceSpec::phone(label).file("photo.jpg", FileSpec::text("jpeg")))
            .unwrap()
    }

    fn unlock(&mut self, id: DeviceId) {
        MemFs::unlock(self, id).unwrap();
    }

    fn pull_out(&mut self, id: DeviceId) {
        MemFs::pull_out(self, id).unwrap();
    }

    fn set_busy(&mut self, id: DeviceId, busy: bool) {
        MemFs::set_busy(self, id, busy).unwrap();
    }
}

#[test]
fn memfs_passes_the_devices_suite() {
    assert_eq!(conformance::devices(make), Ok(()));
}

impl conformance::NetStage for MemFs {
    fn offer(
        &mut self,
        name: &str,
        address: &str,
        credentials: Option<(&str, &str)>,
        online: bool,
    ) {
        let mut spec = crate::ServerSpec::new(name, address).unwrap().found();
        if let Some((user, password)) = credentials {
            spec = spec.requires(user, password);
        }
        if !online {
            spec = spec.offline();
        }
        self.offer_server(spec);
    }

    fn advance(&mut self, by: std::time::Duration) {
        MemFs::advance(self, by);
    }

    fn drop_connection(&mut self, place: &Path) {
        MemFs::drop_connection(self, place).unwrap();
    }

    fn show_identity(&mut self, address: &str, kind: crate::TrustKind, fingerprint: &str) {
        let address = crate::ServerAddress::parse(address).unwrap();
        MemFs::set_identity(self, &address, kind, fingerprint);
    }
}

#[test]
fn memfs_passes_the_servers_suite() {
    assert_eq!(conformance::servers(make), Ok(()));
}
