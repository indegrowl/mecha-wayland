//! The same name exported twice is a registry build error naming, for each
//! entry, its kind, module, provider and version; every such name is
//! reported at once, in an order that does not depend on link order.

use kernel::Data;
use kernel::registry::{Duplicate, Export, Kind, Origin, Registry};

fn slot() -> u32 {
    0
}

const fn entry(
    kind: Kind,
    name: &'static str,
    version: &'static str,
    module: &'static str,
) -> Export {
    Export {
        kind,
        name,
        provider: "shell",
        version,
        module,
        schema: <u32 as Data>::SCHEMA,
        params: &[],
        slot,
    }
}

static TWO: [Export; 2] = [
    entry(Kind::Resource, "shell::Lux", "0.3", "shell"),
    entry(Kind::Resource, "shell::Lux", "0.4", "shell"),
];

/// `shell::Changed` twice in one crate (a resource and an event of one
/// name in two modules) and `shell::Lux` three times, among unique names.
static MANY: [Export; 7] = [
    entry(Kind::Resource, "shell::Lux", "0.4", "shell::b"),
    entry(Kind::Resource, "shell::Changed", "0.3", "shell::state"),
    entry(Kind::Resource, "shell::Unique", "0.3", "shell"),
    entry(Kind::Resource, "shell::Lux", "0.3", "shell::a"),
    entry(Kind::Event, "shell::Changed", "0.3", "shell::events"),
    entry(Kind::Resource, "shell::Lux", "0.4", "shell::a"),
    entry(Kind::Call, "shell::Other", "0.3", "shell"),
];

/// `MANY` in another link order.
static MANY_REVERSED: [Export; 7] = [
    entry(Kind::Call, "shell::Other", "0.3", "shell"),
    entry(Kind::Resource, "shell::Lux", "0.4", "shell::a"),
    entry(Kind::Event, "shell::Changed", "0.3", "shell::events"),
    entry(Kind::Resource, "shell::Lux", "0.3", "shell::a"),
    entry(Kind::Resource, "shell::Unique", "0.3", "shell"),
    entry(Kind::Resource, "shell::Changed", "0.3", "shell::state"),
    entry(Kind::Resource, "shell::Lux", "0.4", "shell::b"),
];

fn origin(kind: Kind, version: &'static str, module: &'static str) -> Origin {
    Origin {
        kind,
        provider: "shell",
        version,
        module,
    }
}

#[test]
fn duplicate_name_is_an_error() {
    let err = Registry::build(&TWO).err().expect("a duplicate");
    assert_eq!(
        err.duplicates,
        [Duplicate {
            name: "shell::Lux",
            entries: vec![
                origin(Kind::Resource, "0.3", "shell"),
                origin(Kind::Resource, "0.4", "shell"),
            ],
        }]
    );
    assert_eq!(
        err.to_string(),
        "shell::Lux is exported twice: Resource in shell by shell 0.3 \
         and Resource in shell by shell 0.4"
    );
}

#[test]
fn every_duplicate_is_reported_with_kind_and_module() {
    let err = Registry::build(&MANY).err().expect("duplicates");
    assert_eq!(
        err.duplicates,
        [
            Duplicate {
                name: "shell::Changed",
                entries: vec![
                    origin(Kind::Event, "0.3", "shell::events"),
                    origin(Kind::Resource, "0.3", "shell::state"),
                ],
            },
            Duplicate {
                name: "shell::Lux",
                entries: vec![
                    origin(Kind::Resource, "0.3", "shell::a"),
                    origin(Kind::Resource, "0.4", "shell::a"),
                    origin(Kind::Resource, "0.4", "shell::b"),
                ],
            },
        ]
    );
    assert_eq!(
        err.to_string(),
        "shell::Changed is exported twice: Event in shell::events by shell 0.3 \
         and Resource in shell::state by shell 0.3; \
         shell::Lux is exported 3 times: Resource in shell::a by shell 0.3, \
         Resource in shell::a by shell 0.4 and Resource in shell::b by shell 0.4"
    );
}

#[test]
fn the_error_does_not_depend_on_link_order() {
    let one = Registry::build(&MANY).err().expect("duplicates");
    let other = Registry::build(&MANY_REVERSED).err().expect("duplicates");
    assert_eq!(one, other);
}

#[test]
fn distinct_names_build() {
    let registry = Registry::build(&TWO[..1]).expect("one entry");
    assert_eq!(registry.len(), 1);
    assert!(registry.get("shell::Lux").is_some());
}
