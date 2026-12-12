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
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be shared with plugins",
    label = "not shareable with plugins",
    note = "use u8..u64, i8..i64, f32, f64, [T; N], Text<N>, String, Vec<T>, Option<T> or a #[derive(Data)] type; or mark the type holding it #[native] to keep it host-only"
)]
pub trait Data: 'static {
    #[doc(hidden)]
    const SCHEMA: &'static Schema;
}

macro_rules! numbers {
    ($($t:ident => $shape:ident),* $(,)?) => {$(
        impl Data for $t {
            const SCHEMA: &'static Schema = &Schema::new(stringify!($t), Shape::$shape);
        }
    )*};
}

numbers! {
    u8 => U8, u16 => U16, u32 => U32, u64 => U64,
    i8 => I8, i16 => I16, i32 => I32, i64 => I64,
    f32 => F32, f64 => F64,
}

impl Data for () {
    const SCHEMA: &'static Schema = &Schema::new("()", Shape::Unit);
}

impl<T: Data, const N: usize> Data for [T; N] {
    const SCHEMA: &'static Schema = &Schema::new(
        "Array",
        Shape::Array {
            of: T::SCHEMA,
            len: len_u32(N),
        },
    );
}

const STRING: &Schema = &Schema::new("String", Shape::String);

impl Data for String {
    const SCHEMA: &'static Schema = STRING;
}

/// Same schema as `String`: a borrowed string goes over as one.
impl Data for str {
    const SCHEMA: &'static Schema = STRING;
}

impl<T: Data> Data for Vec<T> {
    const SCHEMA: &'static Schema = &Schema::new("Vec", Shape::Vec(T::SCHEMA));
}

/// Same schema as `Vec<T>`: a borrowed slice goes over as one.
impl<T: Data> Data for [T] {
    const SCHEMA: &'static Schema = <Vec<T> as Data>::SCHEMA;
}

impl<T: Data> Data for Option<T> {
    const SCHEMA: &'static Schema = &Schema::new("Option", Shape::Option(T::SCHEMA));
}

impl<const N: usize> Data for Text<N> {
    const SCHEMA: &'static Schema = &Schema::new("Text", Shape::Text { cap: len_u32(N) });
}

/// A length as the schema stores it; a longer one fails the build.
const fn len_u32(n: usize) -> u32 {
    assert!(n <= u32::MAX as usize, "length does not fit in u32");
    n as u32
}

/// Text of at most `N` bytes, stored inline and padded with NUL, so it is
/// plain and can be mapped.
///
/// Plugins write mapped memory, so any bytes can be in it: [`Text::as_str`]
/// reads them safely.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Text<const N: usize>([u8; N]);

/// [`Text::new`] got a string longer than the text holds.
#[derive(Debug, PartialEq, Eq)]
pub struct TextTooLong;

impl fmt::Display for TextTooLong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("text too long")
    }
}

impl std::error::Error for TextTooLong {}

impl<const N: usize> Text<N> {
    /// `s` padded with NUL, or [`TextTooLong`] if it is over `N` bytes.
    pub fn new(s: &str) -> Result<Self, TextTooLong> {
        let src = s.as_bytes();
        if src.len() > N {
            return Err(TextTooLong);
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

impl<const N: usize> fmt::Debug for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}
