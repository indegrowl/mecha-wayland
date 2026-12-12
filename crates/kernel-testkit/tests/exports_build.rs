//! `assert_exports_build` passes on a program whose names are unique.

#[derive(kernel::Resource)]
#[repr(C)]
pub struct Lux(pub u32);

#[test]
fn unique_names_build() {
    kernel_testkit::assert_exports_build();
}
