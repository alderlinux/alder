use std::num::NonZeroU64;

use alder_proc::{AppKey, Bytes, CgroupPath, GroupKey, GroveKey, MemProcs, ProcSnapshot, Procs};
use alder_view::{Chip, Tone, Trailing};
use groves_core::{
    fake::FakeGroves,
    kernel::GroveName,
    port::{GroveResources, Groves, MilliCores, Row},
};
use proptest::prelude::*;

use crate::{Directory, MemoryUse, fixtures, overview, size, size_of};

fn port() -> FakeGroves {
    let row = |name: &str| Row {
        name: name.into(),
        image: "registry.fedoraproject.org/fedora-toolbox:45".into(),
        state: "running".into(),
        updates: -1,
        is_default: false,
    };
    FakeGroves::new("/Groves", &[row("rust"), row("work")])
}

proptest! {
    #[test]
    fn mn3_limit_only_from_groves(cpu in 0u32..12_001, cap in prop::option::of(1u64..32_000_000_000), current in 1u64..16_000_000_000) {
        let port = port();
        port.set_limits(&GroveName::parse("rust").unwrap(), MilliCores::new(cpu), cap.and_then(NonZeroU64::new));
        let mut resources = port.resources().unwrap();
        resources.reverse();
        let mut input = fixtures::overview_building().unwrap();
        input.groves = Directory::join(port.list().unwrap(), resources).unwrap();
        let path = &input.groves.running[&GroveKey::new("rust")].cgroup;
        let bytes = Bytes::new(current);
        input.cgroups.cgroups.iter_mut().find(|c| &c.path==path).unwrap().usage.memory = bytes;
        let page = overview(&input);
        let rust = &page.groves[0];
        prop_assert_eq!(rust.processor.as_ref().unwrap().limit.map(|n| n.0.get()),(cpu!=0).then_some(cpu));
        match (&rust.memory, cap) {
            (Some(MemoryUse::Limited {figure,..}), Some(limit)) => prop_assert_eq!(*figure,size_of(bytes,Bytes::new(limit))),
            (Some(MemoryUse::Unlimited {figure,..}),None) => prop_assert_eq!(*figure,size(bytes)),
            _ => prop_assert!(false,"limit did not follow Resources"),
        }
        prop_assert!(page.groves[1].processor.as_ref().unwrap().limit.is_none());
    }
}

#[test]
fn ps1_nested_app_process_has_exactly_one_owner_and_stopped_has_no_usage() {
    let mut input = fixtures::overview_building().unwrap();
    let key = GroveKey::new("rust");
    let parent = &input.groves.running[&key].cgroup;
    let child = CgroupPath::parse(&format!("{parent}/app-org.example.Tool-42.scope")).unwrap();
    input
        .apps
        .get_mut(&AppKey::new("files"))
        .unwrap()
        .scopes
        .insert(child.clone());
    let mut records = input.processes.records().to_vec();
    let member = records
        .iter_mut()
        .find(|r| r.command.as_str() == "rustc")
        .unwrap();
    member.cgroup = child;
    let identity = member.process;
    input.processes = MemProcs::new(ProcSnapshot::new(input.processes.at(), records).unwrap())
        .snapshot()
        .unwrap();
    let groups = input.accounts().groups.unwrap();
    let owners: Vec<_> = groups
        .groups
        .iter()
        .flat_map(|g| {
            g.members
                .iter()
                .filter(|p| p.process == identity)
                .map(|_| &g.key)
        })
        .collect();
    assert_eq!(owners, [&GroupKey::Grove(key)]);
    assert_eq!(groups.total(), input.processes.total());
    let page = overview(&input);
    let docs = page
        .groves
        .iter()
        .find(|g| g.key.as_str() == "docs")
        .unwrap();
    assert!(
        matches!(&docs.status,Chip::Pill{tone: Tone::Neutral,text} if text.as_str()=="Stopped")
    );
    assert!(docs.memory.is_none() && docs.processor.is_none());
    assert!(
        page.consumers
            .unwrap()
            .using_most
            .iter()
            .all(|c| c.title.as_str() != "docs")
    );
}

#[test]
fn torn_or_ambiguous_resources_cannot_assign_a_limit() {
    let port = port();
    let mut rows = port.resources().unwrap();
    rows[1].cgroup = rows[0].cgroup.clone();
    assert!(Directory::join(port.list().unwrap(), rows).is_none());
    assert!(Directory::join(port.list().unwrap(), Vec::new()).is_none());
}

#[test]
fn unavailable_is_not_a_successful_empty_reply() {
    let input = fixtures::named("overview-no-groves")
        .unwrap()
        .readings
        .unwrap();
    let page = overview(&input);
    assert_eq!(
        page.grove_empty.unwrap().title.as_str(),
        "Groves is unavailable"
    );
    assert!(page.groves.is_empty());
    assert!(page.memory.breakdown.is_none());
    assert_eq!(
        page.sidebar.unwrap().sections()[0].rows[1].trailing,
        Trailing::None
    );
    assert!(
        page.consumers
            .unwrap()
            .using_most
            .iter()
            .all(|c| matches!(c.key, GroupKey::App(_)))
    );
    assert_eq!(
        Directory::join(vec![], vec![])
            .unwrap()
            .empty()
            .unwrap()
            .title
            .as_str(),
        "No groves yet"
    );
}
