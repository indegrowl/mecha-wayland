//! The registry: what the derives and `#[call]` export, by name. This
//! package is `kernel`, so every name here starts `kernel::`.

use kernel::registry::{Export, Kind, Param, registry};
use kernel::{App, Resource, call};

#[derive(Resource, Default)]
#[repr(C)]
pub struct Lux(pub u32);

#[derive(Resource)]
pub struct Title(pub String);

#[derive(Resource)]
#[allow(dead_code)]
struct Hidden(u32);

#[derive(Resource)]
#[native]
pub struct HostOnly(pub std::rc::Rc<u32>);

mod inner {
    #[derive(kernel::Resource)]
    #[repr(C)]
    pub struct Deep(pub u32);
}

#[call]
fn ping(_app: &mut App) {}

#[call]
fn rank(_app: &mut App, query: &str, items: &[u32]) -> Vec<u32> {
    items
        .iter()
        .copied()
        .filter(|&i| i as usize >= query.len())
        .collect()
}

#[call]
fn rank_owned(_app: &mut App, query: String) -> Vec<u32> {
    vec![query.len() as u32]
}

#[test]
fn the_exports_build() {
    kernel_testkit::assert_exports_build();
}

#[test]
fn kernel_events_are_exported() {
    let exit = registry().unwrap().get("kernel::Exit").expect("Exit");
    assert_eq!(exit.kind, Kind::Event);
    assert!(!exit.mapped());
    for name in ["kernel::Tick", "kernel::Shutdown"] {
        assert_eq!(registry().unwrap().get(name).expect(name).kind, Kind::Event);
    }
}

#[test]
fn pub_plain_resource_is_mapped() {
    let lux = registry().unwrap().get("kernel::Lux").expect("Lux");
    assert_eq!(lux.kind, Kind::Resource);
    assert!(lux.mapped());
    assert_eq!((lux.slot)(), <Lux as Resource>::__slot());
    assert_eq!(lux.provider, "kernel");
    assert_eq!(lux.version, env!("CARGO_PKG_VERSION"));
}

#[test]
fn pub_string_resource_is_copied() {
    let title = registry().unwrap().get("kernel::Title").expect("Title");
    assert_eq!(title.kind, Kind::Resource);
    assert!(!title.mapped());
}

#[test]
fn changed_entry_follows_resource() {
    let changed = registry()
        .unwrap()
        .get("kernel::OnChanged<kernel::Lux>")
        .expect("OnChanged<Lux>");
    assert_eq!(changed.kind, Kind::Changed);
    assert!(!changed.mapped());
    assert_eq!(changed.schema.hash, <() as kernel::Data>::SCHEMA.hash);
    assert_eq!((changed.slot)(), <Lux as Resource>::__slot());
}

#[test]
fn private_and_native_are_absent() {
    let registry = registry().unwrap();
    assert!(registry.get("kernel::Hidden").is_none());
    assert!(registry.get("kernel::OnChanged<kernel::Hidden>").is_none());
    assert!(registry.get("kernel::HostOnly").is_none());
    assert!(registry.get("kernel::__call_ping").is_none());
    let names: Vec<&str> = registry.iter().map(|e| e.name).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "iter is sorted by name");
    assert_eq!(registry.len(), names.len());
}

#[test]
fn private_module_pub_type_is_exported() {
    let deep = registry().unwrap().get("kernel::Deep").expect("Deep");
    assert_eq!(deep.kind, Kind::Resource);
    assert_eq!((deep.slot)(), <inner::Deep as Resource>::__slot());
    // Only in `module`, for error messages (this test binary is `registry`).
    assert_eq!(deep.module, "registry::inner");
    // The module path is never part of the name.
    assert!(registry().unwrap().get("kernel::inner::Deep").is_none());
}

#[test]
fn calls_are_exported_pub_or_not() {
    let ping = registry().unwrap().get("kernel::ping").expect("ping");
    assert_eq!(ping.kind, Kind::Call);
    assert_eq!(ping.schema.hash, <() as kernel::Data>::SCHEMA.hash);
    assert!(ping.params.is_empty());
    assert_eq!((ping.slot)(), <__call_ping as Resource>::__slot());
}

#[test]
fn ref_params_record_referent() {
    let registry = registry().unwrap();
    let rank = registry.get("kernel::rank").expect("rank");
    assert_eq!(rank.schema.hash, <Vec<u32> as kernel::Data>::SCHEMA.hash);
    assert_eq!(rank.params.len(), 2);
    assert_eq!(rank.params[0].name, "query");
    assert!(rank.params[0].by_ref);
    assert_eq!(
        rank.params[0].ty.hash,
        <String as kernel::Data>::SCHEMA.hash
    );
    assert_eq!(rank.params[1].name, "items");
    assert!(rank.params[1].by_ref);
    assert_eq!(
        rank.params[1].ty.hash,
        <Vec<u32> as kernel::Data>::SCHEMA.hash
    );

    let owned = registry.get("kernel::rank_owned").expect("rank_owned");
    assert!(!owned.params[0].by_ref);
    assert_eq!(owned.params[0].ty.hash, rank.params[0].ty.hash);
    // The same entry with only the by-ref flag flipped hashes differently.
    let by_ref = Export {
        params: Box::leak(Box::new([Param {
            by_ref: true,
            ..owned.params[0]
        }])),
        ..*owned
    };
    assert_eq!(by_ref.params[0].ty.hash, owned.params[0].ty.hash);
    assert_ne!(by_ref.hash(), owned.hash());
}

#[test]
fn typed_access_unchanged() {
    registry().unwrap();
    let mut app = App::new();
    app.insert_resource(Lux(7));
    app.resource_mut::<Lux>().0 += 1;
    assert_eq!(app.resource::<Lux>().0, 8);
    ping(&mut app);
    assert_eq!(rank(&mut app, "ab", &[1, 2, 3]), [2, 3]);
    assert_eq!(rank_owned(&mut app, "abc".into()), [3]);
}
