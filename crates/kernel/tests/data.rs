//! The `Data` trait: built-in schemas and `Text<N>`.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use kernel::{Data, Text, TextError};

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
    assert_eq!(Text::<2>::new("hey"), Err(TextError::TooLong));
}

#[test]
fn text_refuses_nul() {
    assert_eq!(Text::<8>::new("a\0b"), Err(TextError::Nul));
}

fn hash_of<T: Hash>(t: &T) -> u64 {
    let mut h = DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

#[test]
fn text_compares_what_it_reads() {
    // A plugin may leave bytes past the NUL or broken UTF-8 behind.
    let clean = Text::<4>::new("h").unwrap();
    let past_nul = Text::<4>::from_bytes([0x68, 0, 0x7A, 0x7A]);
    let broken = Text::<4>::from_bytes([0x68, 0xFF, 0x69, 0]);
    assert_eq!(clean, past_nul);
    assert_eq!(clean, broken);
    assert_eq!(hash_of(&clean), hash_of(&past_nul));
    assert_eq!(hash_of(&clean), hash_of(&broken));
    assert_ne!(clean, Text::<4>::new("hi").unwrap());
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
