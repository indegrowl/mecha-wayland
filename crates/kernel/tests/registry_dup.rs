//! The same name exported twice is a registry build error naming both
//! providers and versions.

use kernel::Data;
use kernel::registry::{Export, Kind, Registry};

fn slot() -> u32 {
    0
}

static TWO: [Export; 2] = [
    Export {
        kind: Kind::Resource,
        name: "shell::Lux",
        provider: "shell",
        version: "0.3",
        schema: <u32 as Data>::SCHEMA,
        params: &[],
        slot,
    },
    Export {
        kind: Kind::Resource,
        name: "shell::Lux",
        provider: "shell",
        version: "0.4",
        schema: <u32 as Data>::SCHEMA,
        params: &[],
        slot,
    },
];

#[test]
fn duplicate_name_is_an_error() {
    let err = Registry::build(&TWO).err().expect("a duplicate");
    assert_eq!(err.name, "shell::Lux");
    let text = err.to_string();
    assert!(text.contains("0.3") && text.contains("0.4"), "{text}");
    assert_eq!(
        text,
        "shell::Lux is exported twice: by shell 0.3 and shell 0.4"
    );
}

#[test]
fn distinct_names_build() {
    let registry = Registry::build(&TWO[..1]).expect("one entry");
    assert_eq!(registry.len(), 1);
    assert!(registry.get("shell::Lux").is_some());
}
