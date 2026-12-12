//! The exported set: what the kernel itself exports, pinned. A change here
//! changes what every plugin built against the kernel links to.
//!
//! The snapshot lists a fixed set of names, not the whole registry: this
//! test binary is also package `kernel`, so its own types would share the
//! `kernel::` prefix. For the same reason no test type may be named `Tick`,
//! `Shutdown` or `Exit`: that is a duplicate name, and the registry of
//! that test binary fails to build.

use kernel::__private::EventSchema;

// The kernel's events are copied, never mapped; their schema hashes are
// pinned here as consts, so `cargo check --target wasm32-unknown-unknown
// --test exports` proves they are the same on wasm32.
const _: () = assert!(<kernel::Exit as EventSchema>::SCHEMA.hash == 0x49c4_2688_b7ce_1134);
const _: () = assert!(<kernel::Shutdown as EventSchema>::SCHEMA.hash == 0x0b86_3809_191d_097c);
const _: () = assert!(<kernel::Tick as EventSchema>::SCHEMA.hash == 0xf079_d263_3200_b8ab);

#[cfg(not(target_family = "wasm"))]
#[test]
fn exported_set_snapshot() {
    let registry = kernel::registry().unwrap();
    let rendered: String = ["kernel::Exit", "kernel::Shutdown", "kernel::Tick"]
        .into_iter()
        .map(|name| {
            let export = registry.get(name).expect(name);
            let how = if export.mapped() { "mapped" } else { "copied" };
            format!(
                "{:?} {} {how} {:016x}\n",
                export.kind, export.name, export.schema.hash
            )
        })
        .collect();
    assert_eq!(
        rendered,
        "\
Event kernel::Exit copied 49c42688b7ce1134
Event kernel::Shutdown copied 0b863809191d097c
Event kernel::Tick copied f079d2633200b8ab
"
    );
}
