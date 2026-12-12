//! The exported set: what the kernel itself exports, pinned. A change here
//! changes what every plugin built against the kernel links to.
//!
//! The snapshot lists a fixed set of names, not the whole registry: this
//! test binary is also package `kernel`, so its own types would share the
//! `kernel::` prefix. For the same reason no test type may be named `Tick`,
//! `Shutdown` or `Exit`: that is a duplicate name, and the registry of
//! that test binary fails to build.
//!
//! Columns: kind, name, mapped or copied, schema hash, entry hash.

use kernel::__private::EventSchema;
use kernel::registry::{Export, Kind, Schema};

// The kernel's events are copied, never mapped; their schema hashes are
// pinned here as consts, so `cargo check --target wasm32-unknown-unknown
// --test exports` proves they are the same on wasm32.
const _: () = assert!(<kernel::Exit as EventSchema>::SCHEMA.hash == 0x49c4_2688_b7ce_1134);
const _: () = assert!(<kernel::Shutdown as EventSchema>::SCHEMA.hash == 0x0b86_3809_191d_097c);
const _: () = assert!(<kernel::Tick as EventSchema>::SCHEMA.hash == 0xf079_d263_3200_b8ab);

fn no_slot() -> u32 {
    0
}

/// The entry `#[derive(Event)]` writes for the kernel event `name`, as far
/// as [`Export::hash`] sees it: on wasm32 there is no registry to read it
/// from. `exported_set_snapshot` checks it against the real entry.
const fn event(name: &'static str, schema: &'static Schema) -> Export {
    Export {
        kind: Kind::Event,
        name,
        provider: "kernel",
        version: "",
        module: "kernel::lifecycle",
        schema,
        params: &[],
        slot: no_slot,
    }
}

const EXIT: Export = event("kernel::Exit", <kernel::Exit as EventSchema>::SCHEMA);
const SHUTDOWN: Export = event(
    "kernel::Shutdown",
    <kernel::Shutdown as EventSchema>::SCHEMA,
);
const TICK: Export = event("kernel::Tick", <kernel::Tick as EventSchema>::SCHEMA);

// The entry hashes, which plugins check their imports by, pinned the same way.
const _: () = assert!(EXIT.hash() == 0x2707_ad09_bba8_5ebc);
const _: () = assert!(SHUTDOWN.hash() == 0x1727_eb42_7578_cd74);
const _: () = assert!(TICK.hash() == 0xf91b_aed9_b694_01a9);

#[cfg(not(target_family = "wasm"))]
#[test]
fn exported_set_snapshot() {
    let registry = kernel::registry().unwrap();
    let rendered: String = [EXIT, SHUTDOWN, TICK]
        .into_iter()
        .map(|literal| {
            let export = registry.get(literal.name).expect(literal.name);
            assert_eq!(export.hash(), literal.hash(), "{}", literal.name);
            let how = if export.mapped() { "mapped" } else { "copied" };
            format!(
                "{:?} {} {how} {:016x} {:016x}\n",
                export.kind,
                export.name,
                export.schema.hash,
                export.hash()
            )
        })
        .collect();
    assert_eq!(
        rendered,
        "\
Event kernel::Exit copied 49c42688b7ce1134 2707ad09bba85ebc
Event kernel::Shutdown copied 0b863809191d097c 1727eb427578cd74
Event kernel::Tick copied f079d2633200b8ab f91baed9b69401a9
"
    );
}
