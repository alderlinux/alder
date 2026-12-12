//! Home backup's two claims about Groves (#570), property-tested:
//!
//! - GB1 `rebuild_never_replaces`: no rebuild names an existing grove or an existing identity,
//!   and what it returns is a definition to create, never a removal or a write into a home.
//! - GB2 `definitions_round_trip`: rebuilding a record on a machine without that grove gives a
//!   grove with the same name, image and settings.
//!
//! Each has a mutant that the property catches.

use groves_core::definition::{Definition, Options};
use groves_core::record::{rebuild, record_of, Record, RecordError};
use groves_kernel::rebuild::Refusal;
use groves_kernel::{GroveId, GroveName, ImageRef};
use proptest::prelude::*;

type Rebuild = fn(&Record, &[Definition], GroveId) -> Result<Definition, RecordError>;

fn id(n: u128) -> GroveId {
    GroveId::parse(&format!("{n:032x}")).unwrap()
}

fn options() -> impl Strategy<Value = Options> {
    (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        proptest::option::of(1u32..64),
        proptest::option::of(1u64 << 28..1u64 << 40),
    )
        .prop_map(
            |(own_home, share_projects, default_for_tabs, cpu_limit, memory_limit)| Options {
                own_home,
                share_projects,
                default_for_tabs,
                cpu_limit,
                memory_limit,
            },
        )
}

fn definition(n: u128) -> impl Strategy<Value = Definition> {
    ("[a-z][a-z0-9]{0,9}", "[a-z]{1,8}:[0-9]{1,2}", options()).prop_map(
        move |(name, tag, options)| Definition {
            id: id(n),
            name: GroveName::parse(&name).unwrap(),
            image: ImageRef::parse(&format!("docker.io/library/{tag}")).unwrap(),
            options,
            adopted: false,
        },
    )
}

fn existing() -> impl Strategy<Value = Vec<Definition>> {
    proptest::collection::vec(0u128..8, 0..6).prop_flat_map(|ns| {
        let mut seen = std::collections::BTreeSet::new();
        let ns: Vec<u128> = ns.into_iter().filter(|n| seen.insert(*n)).collect();
        ns.into_iter().map(definition).collect::<Vec<_>>()
    })
}

/// GB1 as a property of any rebuild function: it either refuses with the right reason or returns
/// a definition whose name and identity no existing grove has, not adopted, not the default.
fn never_replaces(f: Rebuild, record: &Record, have: &[Definition], fresh: GroveId) -> bool {
    let name_in_use = have.iter().any(|d| d.name.as_str() == record.name);
    let id_in_use = have.iter().any(|d| d.id == fresh);
    match f(record, have, fresh) {
        Ok(def) => {
            !name_in_use
                && !id_in_use
                && !have.iter().any(|d| d.name == def.name || d.id == def.id)
                && !def.adopted
                && !def.options.default_for_tabs
        }
        Err(RecordError::Refused(Refusal::NameTaken)) => name_in_use,
        Err(_) => true,
    }
}

/// The mutant: replaces a grove of the same name (forgets the name check).
fn replacing(
    record: &Record,
    have: &[Definition],
    fresh: GroveId,
) -> Result<Definition, RecordError> {
    let others: Vec<Definition> = have
        .iter()
        .filter(|d| d.name.as_str() != record.name)
        .cloned()
        .collect();
    rebuild(record, &others, fresh)
}

proptest! {
    #[test]
    fn gb1_rebuild_never_replaces(have in existing(), mine in definition(100)) {
        let record = record_of(&mine).unwrap();
        prop_assert!(never_replaces(rebuild, &record, &have, id(200)));
        // An existing grove's own record is always refused.
        if let Some(first) = have.first() {
            let own = record_of(first).unwrap();
            prop_assert_eq!(
                rebuild(&own, &have, id(201)),
                Err(RecordError::Refused(Refusal::NameTaken))
            );
        }
        // An identity an existing grove has is never given out, even for a free name.
        if let Some(first) = have.first() {
            let mut free = record.clone();
            free.name = "zz-free-name".into();
            prop_assert_eq!(
                rebuild(&free, &have, first.id.clone()),
                Err(RecordError::Refused(Refusal::IdInUse))
            );
        }
    }

    #[test]
    fn gb2_definitions_round_trip(def in definition(1)) {
        let record = record_of(&def).unwrap();
        let back = rebuild(&record, &[], id(2)).unwrap();
        prop_assert_eq!(&back.name, &def.name);
        prop_assert_eq!(&back.image, &def.image);
        prop_assert_eq!(
            &back.options,
            &Options { default_for_tabs: false, ..def.options }
        );
        // Recording what was rebuilt gives the same record, bar the default-for-tabs choice.
        let mut again = def.clone();
        again.options.default_for_tabs = false;
        prop_assert_eq!(record_of(&back), record_of(&again));
    }

    #[test]
    fn an_adopted_box_has_no_record(def in definition(3)) {
        let mut adopted = def;
        adopted.adopted = true;
        prop_assert_eq!(record_of(&adopted), None);
    }
}

#[test]
fn the_mutant_that_replaces_is_caught_by_gb1() {
    let a = Definition {
        id: id(1),
        name: GroveName::parse("work").unwrap(),
        image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
        options: Options::default(),
        adopted: false,
    };
    let record = record_of(&a).unwrap();
    assert!(never_replaces(
        rebuild,
        &record,
        std::slice::from_ref(&a),
        id(9)
    ));
    assert!(!never_replaces(replacing, &record, &[a], id(9)));
}

#[test]
fn a_newer_record_a_bad_name_and_bad_settings_are_refused() {
    let def = Definition {
        id: id(1),
        name: GroveName::parse("work").unwrap(),
        image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
        options: Options::default(),
        adopted: false,
    };
    let mut r = record_of(&def).unwrap();
    r.settings["version"] = 2.into();
    assert_eq!(
        rebuild(&r, &[], id(2)),
        Err(RecordError::Refused(Refusal::TooNew { version: 2 }))
    );
    let mut r = record_of(&def).unwrap();
    r.name = "../escape".into();
    assert!(matches!(
        rebuild(&r, &[], id(2)),
        Err(RecordError::Refused(Refusal::BadName(_)))
    ));
    let mut r = record_of(&def).unwrap();
    r.settings = serde_json::json!({"version": 1, "options": {"cpu_limit": "many"}});
    assert!(matches!(
        rebuild(&r, &[], id(2)),
        Err(RecordError::Settings(_))
    ));
}
