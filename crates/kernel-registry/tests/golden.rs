#![forbid(unsafe_code)]
//! Golden hashes: one per [`Shape`] variant and one per [`Kind`], pinned.
//! Plugins built against one kernel check their imports by these values
//! (parts 9 and 10), so a change here breaks every installed plugin. Each is
//! a `const` assert, so `cargo check --tests --target wasm32-unknown-unknown`
//! proves the same values on wasm32.
//!
//! Then the hash's sensitivity: [`Export`]s that differ only in one thing a
//! call's shape is made of each hash differently.

use kernel_registry::{Data, Export, Field, Kind, Param, Schema, Shape};

const TEXT16: Schema = Schema::new("Text", Shape::Text { cap: 16 });
const POINT: Schema = Schema::new(
    "golden::Point",
    Shape::Struct(&[
        Field {
            name: "x",
            ty: <i32 as Data>::SCHEMA,
        },
        Field {
            name: "y",
            ty: <i32 as Data>::SCHEMA,
        },
    ]),
);
const MODE: Schema = Schema::new("golden::Mode", Shape::Enum(&["Off", "Dim", "On"]));

/// Every shape, by its schema, with its pinned hash.
const GOLDEN: [(&Schema, u64); 18] = [
    (<u8 as Data>::SCHEMA, 0xbef0_9bae_db20_4a10),
    (<u16 as Data>::SCHEMA, 0x63a5_80c9_82cf_31d1),
    (<u32 as Data>::SCHEMA, 0x3281_54cf_6d22_2df4),
    (<u64 as Data>::SCHEMA, 0xbb89_a4b1_dadc_b6be),
    (<i8 as Data>::SCHEMA, 0xa998_f585_93c5_3ba0),
    (<i16 as Data>::SCHEMA, 0xdab0_b8a5_e0ce_7f81),
    (<i32 as Data>::SCHEMA, 0x32dd_9cac_188b_93d4),
    (<i64 as Data>::SCHEMA, 0x020b_a48e_ae3f_7f56),
    (<f32 as Data>::SCHEMA, 0x54b6_2fdc_1d74_5177),
    (<f64 as Data>::SCHEMA, 0xb2a1_b210_e988_0861),
    (<() as Data>::SCHEMA, 0xe642_6ce1_c4f6_c1c4),
    (&TEXT16, 0xb1b0_b92b_91f2_d12d),
    (<[u32; 4] as Data>::SCHEMA, 0x3395_f2a1_f6cd_9429),
    (<String as Data>::SCHEMA, 0x2327_a1ed_bfca_b34f),
    (<Vec<u32> as Data>::SCHEMA, 0x991e_1594_36c4_f47e),
    (<Option<u32> as Data>::SCHEMA, 0x3e97_5215_fbcf_02e3),
    (&POINT, 0xbd0d_d170_510f_59b2),
    (&MODE, 0x9597_9c17_6d2b_1901),
];

const fn all_pinned() -> bool {
    let mut i = 0;
    while i < GOLDEN.len() {
        if GOLDEN[i].0.hash != GOLDEN[i].1 {
            return false;
        }
        i += 1;
    }
    true
}

const _: () = assert!(all_pinned(), "a shape hash changed");

fn slot() -> u32 {
    0
}

/// `golden::rank(query: &String, items: Vec<u32>) -> Vec<u32>`.
const RANK: Export = Export {
    kind: Kind::Call,
    name: "golden::rank",
    provider: "golden",
    version: "0.1.0",
    module: "golden",
    schema: <Vec<u32> as Data>::SCHEMA,
    params: &[
        Param {
            name: "query",
            ty: <String as Data>::SCHEMA,
            by_ref: true,
        },
        Param {
            name: "items",
            ty: <Vec<u32> as Data>::SCHEMA,
            by_ref: false,
        },
    ],
    slot,
};

/// `RANK` as each kind, with its pinned hash: pins the kind's byte too.
const KINDS: [(Kind, u64); 4] = [
    (Kind::Resource, 0xb26f_cc55_3db2_c91a),
    (Kind::Event, 0xa716_fce2_830d_8945),
    (Kind::Changed, 0xa18c_05f5_054b_fb4c),
    (Kind::Call, 0x629d_8c11_2c4d_3f4f),
];

const fn as_kind(kind: Kind) -> Export {
    Export { kind, ..RANK }
}

const fn kinds_pinned() -> bool {
    let mut i = 0;
    while i < KINDS.len() {
        if as_kind(KINDS[i].0).hash() != KINDS[i].1 {
            return false;
        }
        i += 1;
    }
    true
}

const _: () = assert!(kinds_pinned(), "an export hash changed");
const _: () = assert!(Kind::Resource as u8 == 0);
const _: () = assert!(Kind::Event as u8 == 1);
const _: () = assert!(Kind::Changed as u8 == 2);
const _: () = assert!(Kind::Call as u8 == 3);

/// `RANK` with `with` applied: the same in every way but that.
fn rank_with(params: &'static [Param]) -> Export {
    Export { params, ..RANK }
}

#[test]
fn by_ref_alone_changes_the_hash() {
    let owned = rank_with(&[
        Param {
            name: "query",
            ty: <String as Data>::SCHEMA,
            by_ref: false,
        },
        Param {
            name: "items",
            ty: <Vec<u32> as Data>::SCHEMA,
            by_ref: false,
        },
    ]);
    assert_ne!(owned.hash(), RANK.hash());
}

#[test]
fn a_param_name_alone_changes_the_hash() {
    let renamed = rank_with(&[
        Param {
            name: "text",
            ty: <String as Data>::SCHEMA,
            by_ref: true,
        },
        Param {
            name: "items",
            ty: <Vec<u32> as Data>::SCHEMA,
            by_ref: false,
        },
    ]);
    assert_ne!(renamed.hash(), RANK.hash());
}

#[test]
fn param_order_alone_changes_the_hash() {
    let swapped = rank_with(&[
        Param {
            name: "items",
            ty: <Vec<u32> as Data>::SCHEMA,
            by_ref: false,
        },
        Param {
            name: "query",
            ty: <String as Data>::SCHEMA,
            by_ref: true,
        },
    ]);
    assert_ne!(swapped.hash(), RANK.hash());
}

#[test]
fn the_same_export_hashes_the_same() {
    assert_eq!(rank_with(RANK.params).hash(), RANK.hash());
}
