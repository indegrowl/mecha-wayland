//! [`Data`]: the types plugins can share, each with its [`Schema`], and
//! [`Text`], fixed-size text that can be mapped.

use std::fmt;

use kernel_registry::{Schema, Shape};

/// A type that can be shared with plugins: it has a [`Schema`] the registry
/// checks across the plugin boundary.
///
/// Built in: `u8..u64`, `i8..i64`, `f32`, `f64`, `()`, `[T; N]`, [`Text`],
/// `String` and `str`, `Vec<T>` and `[T]`, `Option<T>`. Other types get it
/// from `#[derive(Data)]`. Types whose layout differs between targets or
/// that hold pointers are refused:
///
/// ```compile_fail
/// fn need<T: kernel::Data>() {}
/// need::<bool>();
/// ```
///
/// # `#[derive(Data)]`
///
/// On a struct (named, tuple or unit fields) or a field-less enum,
/// `#[derive(Data)]` writes the impl: the schema is named after the crate
/// and the type (`my_crate::Point`), and each field must be `Data` itself.
/// An enum's variants go over by index, in declaration order: explicit
/// discriminants (`A = 5`) are neither shared nor hashed, so reordering
/// variants changes the schema and renumbering them does not.
/// `#[derive(Resource)]` writes the same impl for a `pub` type that is not
/// `#[native]`, so it doesn't derive `Data` too. `#[derive(Event)]` checks
/// the fields of such a type the same way but does not make it `Data`:
/// events are copied, so they skip the `#[repr(C)]` and padding checks, and
/// an event can't be a field of another shared type ("`Moved` can't be
/// shared with plugins"). Use a `#[derive(Data)]` struct there:
///
/// ```compile_fail
/// #[derive(kernel::Event)]
/// pub struct Moved {
///     x: u32,
///     y: u8,
/// }
///
/// #[derive(kernel::Resource)]
/// #[repr(C)]
/// pub struct Last {
///     m: Moved,
/// }
/// ```
///
/// ```
/// #[derive(kernel::Data)]
/// #[repr(C)]
/// pub struct Point {
///     x: i32,
///     y: i32,
/// }
///
/// #[derive(kernel::Resource)]
/// #[repr(C)]
/// pub struct Cursor {
///     at: Point,
/// }
/// ```
///
/// A field that can't be shared fails on its type, with the message above
/// ("`bool` can't be shared with plugins"):
///
/// ```compile_fail
/// #[derive(kernel::Resource)]
/// #[repr(C)]
/// pub struct Lit(bool);
/// ```
///
/// ```compile_fail
/// #[derive(kernel::Resource)]
/// #[repr(C)]
/// pub struct Count(usize);
/// ```
///
/// ```compile_fail
/// #[derive(kernel::Resource)]
/// pub struct Boxed(Box<u32>);
/// ```
///
/// Tuples are refused as fields ("tuples can't be shared with plugins: use a
/// #[derive(Data)] struct"):
///
/// ```compile_fail
/// #[derive(kernel::Resource)]
/// pub struct Pair((u32, u32));
/// ```
///
/// A resource or `Data` struct whose fields are all plain is shared in place,
/// so it needs `#[repr(C)]` ("add #[repr(C)] to Level: plugins share it in
/// place")...
///
/// ```compile_fail
/// #[derive(kernel::Resource)]
/// pub struct Level(u32);
/// ```
///
/// ...and no padding ("Gap has padding: reorder the fields or add explicit
/// padding fields"). Events are copied, so they need neither.
///
/// ```compile_fail
/// #[derive(kernel::Resource)]
/// #[repr(C)]
/// pub struct Gap {
///     a: u8,
///     b: u32,
/// }
/// ```
///
/// `packed` is refused: the schema describes C layout, so a plugin would
/// read the fields at the wrong offsets ("Tight can't be packed: plugins
/// read it with C layout").
///
/// ```compile_fail
/// #[derive(kernel::Resource)]
/// #[repr(C, packed)]
/// pub struct Tight {
///     a: u8,
///     b: u32,
/// }
/// ```
///
/// Mapped data sits at 64-byte-aligned offsets, so its alignment can't be
/// over 64 ("Wide is aligned over 64 bytes: mapped data sits at 64-byte
/// offsets"), counting nested fields.
///
/// ```compile_fail
/// #[derive(kernel::Resource)]
/// #[repr(C, align(128))]
/// pub struct Wide([u8; 128]);
/// ```
///
/// ```
/// #[derive(kernel::Resource)]
/// #[repr(C, align(64))]
/// pub struct Line([u8; 64]);
/// ```
///
/// An enum carrying data ("an enum shared with plugins can't carry data")
/// and a generic type ("a generic type can't be shared with plugins") are
/// refused:
///
/// ```compile_fail
/// #[derive(kernel::Data)]
/// enum E {
///     A(u32),
/// }
/// ```
///
/// ```compile_fail
/// #[derive(kernel::Data)]
/// struct G<T>(T);
/// ```
///
/// `Data` is an `unsafe` trait: a type's schema is what plugins map its
/// memory on, so only the derives and the kernel implement it. A hand
/// written impl does not compile:
///
/// ```compile_fail,E0200
/// pub struct Ptr(pub Box<u64>);
///
/// impl kernel::Data for Ptr {
///     const SCHEMA: &'static kernel::registry::Schema = <u64 as kernel::Data>::SCHEMA;
/// }
/// ```
///
/// and `unsafe impl` is refused by `#![forbid(unsafe_code)]`, which every
/// crate on the kernel keeps:
///
/// ```compile_fail
/// #![forbid(unsafe_code)]
///
/// pub struct Ptr(pub Box<u64>);
///
/// unsafe impl kernel::Data for Ptr {
///     const SCHEMA: &'static kernel::registry::Schema = <u64 as kernel::Data>::SCHEMA;
/// }
/// ```
pub use kernel_registry::Data;

// `Text` is `#[repr(C)]` over bytes, with no padding, and any bytes are a
// valid value (`as_str` reads them safely): a truthful plain schema.
kernel_registry::unsafe_impl_data!([const N: usize] Text<N> => &Schema::new(
    "Text",
    Shape::Text {
        cap: kernel_registry::len_u32(N),
    },
));

/// Text of at most `N` bytes, stored inline and padded with NUL, so it is
/// plain and can be mapped.
///
/// Plugins write mapped memory, so any bytes can be in it: [`Text::as_str`]
/// reads them safely, and equality and hashing go by what it reads, so bytes
/// past the first NUL or after broken UTF-8 don't count.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Text<const N: usize>([u8; N]);

/// Why [`Text::new`] refused a string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextError {
    /// Longer than the text holds.
    TooLong,
    /// Has a NUL, which would end the text early.
    Nul,
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TextError::TooLong => "text too long",
            TextError::Nul => "text has a NUL",
        })
    }
}

impl std::error::Error for TextError {}

impl<const N: usize> Text<N> {
    /// `s` padded with NUL; [`TextError::TooLong`] if it is over `N` bytes,
    /// [`TextError::Nul`] if it has a NUL.
    pub fn new(s: &str) -> Result<Self, TextError> {
        let src = s.as_bytes();
        if src.len() > N {
            return Err(TextError::TooLong);
        }
        if src.contains(&0) {
            return Err(TextError::Nul);
        }
        let mut bytes = [0; N];
        bytes[..src.len()].copy_from_slice(src);
        Ok(Text(bytes))
    }

    /// The text up to the first NUL, cut at the longest valid UTF-8 prefix.
    pub fn as_str(&self) -> &str {
        let end = self.0.iter().position(|&b| b == 0).unwrap_or(N);
        let bytes = &self.0[..end];
        match std::str::from_utf8(bytes) {
            Ok(s) => s,
            Err(e) => std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or_default(),
        }
    }

    /// Raw bytes, as a plugin may have written them.
    #[doc(hidden)]
    pub fn from_bytes(b: [u8; N]) -> Self {
        Text(b)
    }
}

impl<const N: usize> PartialEq for Text<N> {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl<const N: usize> Eq for Text<N> {}

impl<const N: usize> std::hash::Hash for Text<N> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl<const N: usize> fmt::Debug for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}
