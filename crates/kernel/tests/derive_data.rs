//! `#[derive(Data)]`, and the `Data` impl `#[derive(Resource)]` and
//! `#[derive(Event)]` write for `pub` types.

#![allow(dead_code)]

use kernel::__private::EventSchema;
use kernel::registry::Shape;
use kernel::{Data, Event, Resource};

#[test]
fn plain_struct_is_plain() {
    #[derive(Data)]
    #[repr(C)]
    pub struct P {
        a: u32,
        b: u32,
    }
    let schema = <P as Data>::SCHEMA;
    assert!(schema.plain);
    assert_eq!(schema.name, "kernel::P");
    let Shape::Struct(fields) = schema.shape else {
        panic!("not a struct");
    };
    let names: Vec<_> = fields.iter().map(|f| f.name).collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(fields[0].ty.hash, <u32 as Data>::SCHEMA.hash);
}

#[test]
fn string_field_is_copied() {
    #[derive(Data)]
    pub struct C {
        s: String,
    }
    assert!(!<C as Data>::SCHEMA.plain);
}

#[test]
fn padded_by_hand_is_plain() {
    #[derive(Data)]
    #[repr(C)]
    struct Padded {
        a: u8,
        _pad: [u8; 3],
        b: u32,
    }
    assert!(<Padded as Data>::SCHEMA.plain);
}

#[test]
fn tuple_struct_fields_are_numbered() {
    #[derive(Data)]
    #[repr(C)]
    struct Pair(u32, u32);
    let Shape::Struct(fields) = <Pair as Data>::SCHEMA.shape else {
        panic!("not a struct");
    };
    let names: Vec<_> = fields.iter().map(|f| f.name).collect();
    assert_eq!(names, ["0", "1"]);
}

#[test]
fn enum_schema_lists_variants() {
    #[derive(Data)]
    pub enum Mode {
        Auto,
        Manual,
    }
    let schema = <Mode as Data>::SCHEMA;
    let Shape::Enum(variants) = schema.shape else {
        panic!("not an enum");
    };
    assert_eq!(variants, ["Auto", "Manual"]);
    assert!(!schema.plain);
}

#[test]
fn nested_name_changes_hash() {
    mod a {
        #[derive(kernel::Data)]
        #[repr(C)]
        pub struct Inner(pub u32);
        #[derive(kernel::Data)]
        #[repr(C)]
        pub struct Outer {
            pub x: Inner,
        }
    }
    mod b {
        #[derive(kernel::Data)]
        #[repr(C)]
        pub struct Other(pub u32);
        #[derive(kernel::Data)]
        #[repr(C)]
        pub struct Outer {
            pub x: Other,
        }
    }
    use kernel::Data;
    assert_ne!(
        <a::Outer as Data>::SCHEMA.hash,
        <b::Outer as Data>::SCHEMA.hash
    );
}

#[test]
fn pub_resource_gets_a_schema() {
    #[derive(Resource)]
    #[repr(C)]
    pub struct Level(pub u32);
    let schema = <Level as Data>::SCHEMA;
    assert_eq!(schema.name, "kernel::Level");
    assert!(schema.plain);
}

#[test]
fn private_resource_needs_nothing() {
    #[derive(Resource)]
    struct Cache(Box<u32>);
}

#[test]
fn native_pub_resource_needs_nothing() {
    #[derive(Resource)]
    #[native]
    pub struct Ring(std::rc::Rc<u32>);
}

#[test]
fn event_without_repr_c() {
    #[derive(Event)]
    pub struct Moved {
        x: u32,
        y: u8,
    }
    let schema = <Moved as EventSchema>::SCHEMA;
    assert_eq!(schema.name, "kernel::Moved");
    assert!(schema.plain);
}

#[test]
fn kernel_events_have_schemas() {
    assert_eq!(<kernel::Exit as EventSchema>::SCHEMA.name, "kernel::Exit");
    assert_eq!(<kernel::Tick as EventSchema>::SCHEMA.name, "kernel::Tick");
}
