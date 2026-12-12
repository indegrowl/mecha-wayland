#![forbid(unsafe_code)]
//! `kernel-registry` from a crate that forbids `unsafe`, as every kernel
//! crate does: `export!` must still place its element in the slice, and
//! `unsafe_impl_data!` and `unsafe_impl_event_schema!` must still write
//! their `unsafe impl`s.

use kernel_registry::{Data, EventSchema, Export, Field, Kind, Schema, Shape};

/// Plain: `#[repr(C)]`, no padding, any bytes valid.
#[repr(C)]
pub struct Pair {
    pub a: u32,
    pub b: u32,
}

kernel_registry::unsafe_impl_data!([] Pair => &Schema::new(
    "forbid::Pair",
    Shape::Struct(&[
        Field { name: "a", ty: <u32 as Data>::SCHEMA },
        Field { name: "b", ty: <u32 as Data>::SCHEMA },
    ]),
));

pub struct Moved {
    pub to: Pair,
}

kernel_registry::unsafe_impl_event_schema!([] Moved => &Schema::new(
    "forbid::Moved",
    Shape::Struct(&[Field { name: "to", ty: <Pair as Data>::SCHEMA }]),
));

#[test]
fn impl_macros_pass_forbid() {
    assert!(<Pair as Data>::SCHEMA.plain);
    assert_eq!(<Pair as Data>::SCHEMA.name, "forbid::Pair");
    assert_eq!(<Moved as EventSchema>::SCHEMA.name, "forbid::Moved");
    assert!(<Vec<Pair> as Data>::SCHEMA.hash != <Pair as Data>::SCHEMA.hash);
}

static UNIT: Schema = Schema::new("()", Shape::Unit);
static U8: Schema = Schema::new("u8", Shape::U8);
static U32: Schema = Schema::new("u32", Shape::U32);
static STRING: Schema = Schema::new("String", Shape::String);

/// `Schema::new("u32", Shape::U32).hash`, pinned. The const check runs on
/// every target, so the wasm32 check proves the same value there.
const U32_HASH: u64 = 0x3281_54cf_6d22_2df4;
const _: () = assert!(Schema::new("u32", Shape::U32).hash == U32_HASH);

// Expanded on every target: on wasm32 it only type-checks the expression.
kernel_registry::export!(
    PING = Export {
        kind: Kind::Event,
        name: "forbid::Ping",
        provider: "forbid",
        version: "0",
        module: "forbid",
        schema: &UNIT,
        params: &[],
        slot: || 7,
    }
);

fn ping() -> Export {
    Export {
        kind: Kind::Event,
        name: "forbid::Ping",
        provider: "forbid",
        version: "0",
        module: "forbid",
        schema: &UNIT,
        params: &[],
        slot: || 7,
    }
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn export_from_forbid_crate_is_collected() {
    assert!(
        kernel_registry::EXPORTS
            .iter()
            .any(|e| e.name == "forbid::Ping" && (e.slot)() == 7)
    );
}

#[test]
fn hash_ignores_provider_version_and_module() {
    let other = Export {
        provider: "elsewhere",
        version: "9.9.9",
        module: "elsewhere::deep",
        ..ping()
    };
    assert_eq!(ping().hash(), other.hash());
}

#[test]
fn hash_covers_kind_and_name() {
    let kind = Export {
        kind: Kind::Call,
        ..ping()
    };
    let name = Export {
        name: "forbid::Pong",
        ..ping()
    };
    assert_ne!(ping().hash(), kind.hash());
    assert_ne!(ping().hash(), name.hash());
}

#[test]
fn plain_follows_fields() {
    static BYTES: Schema = Schema::new("[u8; 4]", Shape::Array { of: &U8, len: 4 });
    static PLAIN: Schema = Schema::new(
        "Plain",
        Shape::Struct(&[
            Field {
                name: "id",
                ty: &U32,
            },
            Field {
                name: "bytes",
                ty: &BYTES,
            },
        ]),
    );
    static NAMED: Schema = Schema::new(
        "Named",
        Shape::Struct(&[
            Field {
                name: "id",
                ty: &U32,
            },
            Field {
                name: "bytes",
                ty: &BYTES,
            },
            Field {
                name: "name",
                ty: &STRING,
            },
        ]),
    );
    static LIST: Schema = Schema::new("Vec<u32>", Shape::Vec(&U32));
    assert!(PLAIN.plain);
    assert!(!NAMED.plain);
    assert!(!LIST.plain);
}

#[test]
fn hash_is_pinned() {
    assert_eq!(Schema::new("u32", Shape::U32).hash, U32_HASH);
}
