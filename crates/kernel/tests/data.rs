//! The `Data` trait: built-in schemas and `Text<N>`.

use kernel::{Data, Text, TextTooLong};

#[test]
fn numbers_are_plain() {
    assert!(<u32 as Data>::SCHEMA.plain);
    assert!(<[f32; 4] as Data>::SCHEMA.plain);
}

#[test]
fn containers_are_copied() {
    assert!(!<String as Data>::SCHEMA.plain);
    assert!(!<Vec<u8> as Data>::SCHEMA.plain);
    assert!(!<Option<u32> as Data>::SCHEMA.plain);
}

#[test]
fn str_and_string_share_a_schema() {
    assert_eq!(<str as Data>::SCHEMA.hash, <String as Data>::SCHEMA.hash);
    assert_eq!(
        <[u32] as Data>::SCHEMA.hash,
        <Vec<u32> as Data>::SCHEMA.hash
    );
}

#[test]
fn text_round_trips() {
    assert_eq!(Text::<8>::new("hi").unwrap().as_str(), "hi");
    assert_eq!(Text::<2>::new("hey"), Err(TextTooLong));
}

#[test]
fn text_any_bytes_read_safely() {
    let t = Text::<4>::from_bytes([0x68, 0xFF, 0x69, 0]);
    assert_eq!(t.as_str(), "h");
}

#[test]
fn text_is_plain_and_sized() {
    assert_eq!(size_of::<Text<5>>(), 5);
    assert!(<Text<5> as Data>::SCHEMA.plain);
}
