//! `assert_exports_build` fails on a program exporting one name twice: two
//! `pub` resources of one name in two modules of one crate. The message
//! names both modules.

mod a {
    #[derive(kernel::Resource)]
    #[repr(C)]
    pub struct Lux(pub u32);
}

mod b {
    #[derive(kernel::Resource)]
    #[repr(C)]
    pub struct Lux(pub u32);
}

#[test]
#[should_panic(
    expected = "the exports don't build: kernel-testkit::Lux is exported twice: \
                           Resource in exports_dup::a by kernel-testkit 0.1.0 \
                           and Resource in exports_dup::b by kernel-testkit 0.1.0"
)]
fn a_name_exported_twice_fails() {
    kernel_testkit::assert_exports_build();
}
