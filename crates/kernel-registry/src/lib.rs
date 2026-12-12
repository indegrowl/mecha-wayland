#![allow(unsafe_code)]
//! What the kernel exports, as data: the schema of each exported type, the
//! [`Export`] entries that name them, and the link-time [`EXPORTS`] slice
//! that collects every entry in the program.
//!
//! # Why this is its own crate
//!
//! Collecting exports needs linkme, whose `#[distributed_slice]` element
//! expands to `#[link_section]`, an unsafe attribute. Every kernel crate is
//! `#![forbid(unsafe_code)]`, and a derive that wrote the element itself would
//! trip that lint in the deriving crate. [`export!`] is a `macro_rules!`
//! defined here, outside every calling crate, so the code it expands to is
//! not linted against the caller's `forbid`. Derives write
//! `kernel_registry::export!(...)` and stay safe; `tests/forbid.rs` checks
//! this from a crate that forbids `unsafe`. This crate is the only one that
//! allows `unsafe`, and uses it for nothing but linkme's attributes.
//!
//! The same goes for [`Data`] and [`EventSchema`], `unsafe` traits: a type's
//! schema is a promise the registry maps memory on, so safe code can't make
//! it. Their impls are written by [`unsafe_impl_data!`] and
//! [`unsafe_impl_event_schema!`], here, for the built-in types, the kernel's
//! `Text<N>` and the derives.
//!
//! linkme does not build for wasm32, so there [`EXPORTS`] does not exist and
//! [`export!`] only type-checks its expression. The schema types, the hash
//! and the traits exist on every target.

/// The schema of one type: its name and shape, whether it is plain (fixed
/// size, no pointers: safe to map), and the hash of its shape.
pub struct Schema {
    pub name: &'static str,
    pub shape: Shape,
    /// Whether the field types are all plain: fixed size, no pointers.
    ///
    /// A property of the field types only, never of the type's layout. A
    /// byte layout (`#[repr(C)]`, no padding) is guaranteed only for a
    /// [`Data`] type, and so for a resource [`Export::mapped`] says is
    /// mapped. An event's schema can be plain without either: part 9 must
    /// never byte-copy a value on `plain` alone.
    pub plain: bool,
    pub hash: u64,
}

/// How a type is laid out, in terms of other schemas.
pub enum Shape {
    U8,
    U16,
    U32,
    U64,
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    Unit,
    /// Inline text of at most `cap` bytes.
    Text {
        cap: u32,
    },
    Array {
        of: &'static Schema,
        len: u32,
    },
    String,
    Vec(&'static Schema),
    Option(&'static Schema),
    Struct(&'static [Field]),
    /// A fieldless enum, by variant name. A variant is identified by its
    /// index, in declaration order: explicit discriminants (`A = 5`) are
    /// not in the schema or the hash.
    Enum(&'static [&'static str]),
}

/// One named field of a [`Shape::Struct`].
pub struct Field {
    pub name: &'static str,
    pub ty: &'static Schema,
}

/// One parameter of a [`Kind::Call`] export.
pub struct Param {
    pub name: &'static str,
    pub ty: &'static Schema,
    pub by_ref: bool,
}

/// What an export is. [`Export::hash`] hashes the discriminant, so each is
/// written out and never changes (`tests/golden.rs` pins them).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Kind {
    Resource = 0,
    Event = 1,
    Changed = 2,
    Call = 3,
}

/// One entry in [`EXPORTS`]: a named resource, event, change or call, the
/// schema of its data, and the slot it lives in.
pub struct Export {
    pub kind: Kind,
    pub name: &'static str,
    pub provider: &'static str,
    pub version: &'static str,
    /// The `module_path!()` the entry was written in: for error messages
    /// only, never hashed or looked up.
    pub module: &'static str,
    pub schema: &'static Schema,
    pub params: &'static [Param],
    pub slot: fn() -> u32,
}

impl Schema {
    /// A schema for `shape`, with `plain` and `hash` computed from it.
    pub const fn new(name: &'static str, shape: Shape) -> Schema {
        let plain = plain(&shape);
        let hash = shape_hash(name, &shape);
        Schema {
            name,
            shape,
            plain,
            hash,
        }
    }
}

impl Export {
    /// The hash of what the export is: its kind, name, schema and params.
    /// Never the provider, version or module, so a new provider of the same
    /// shape matches.
    pub const fn hash(&self) -> u64 {
        let mut h = Fnv::new().byte(self.kind as u8).str(self.name);
        h = h.u64(self.schema.hash).u32(self.params.len() as u32);
        let mut i = 0;
        while i < self.params.len() {
            let p = &self.params[i];
            h = h.str(p.name).u64(p.ty.hash).byte(p.by_ref as u8);
            i += 1;
        }
        h.0
    }

    /// Whether the export can be mapped: a resource of plain data.
    pub fn mapped(&self) -> bool {
        self.kind == Kind::Resource && self.schema.plain
    }
}

/// Every [`Export`] in the program, gathered at link time.
#[cfg(not(target_family = "wasm"))]
#[linkme::distributed_slice]
pub static EXPORTS: [Export];

#[cfg(not(target_family = "wasm"))]
pub use linkme;

/// Adds an [`Export`] to [`EXPORTS`] as `static $id`. On wasm32 the slice
/// does not exist, and the expression is only type-checked.
#[macro_export]
macro_rules! export {
    ($id:ident = $e:expr) => {
        #[cfg(not(target_family = "wasm"))]
        #[$crate::linkme::distributed_slice($crate::EXPORTS)]
        #[linkme(crate = $crate::linkme)]
        static $id: $crate::Export = $e;
        #[cfg(target_family = "wasm")]
        const _: $crate::Export = $e;
    };
}

/// A type that can be shared with plugins: it has a [`Schema`] the registry
/// checks across the plugin boundary. Re-exported as `kernel::Data`, whose
/// docs say what implements it and how.
///
/// # Safety
///
/// `SCHEMA` truthfully describes the type: its shape is the type's fields,
/// in order, each with its own `Data` schema. If `SCHEMA.plain`, the type is
/// `#[repr(C)]` with no padding and every bit pattern of its size is a
/// valid value: a plugin may map it and write any bytes there.
///
/// Only [`unsafe_impl_data!`] writes impls, for the built-in types and for
/// `#[derive(Data)]` and `#[derive(Resource)]`, which check all of this.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be shared with plugins",
    label = "not shareable with plugins",
    note = "use u8..u64, i8..i64, f32, f64, [T; N], Text<N>, String, Vec<T>, Option<T> or a #[derive(Data)] type; or mark the type holding it #[native] to keep it host-only"
)]
pub unsafe trait Data: 'static {
    #[doc(hidden)]
    const SCHEMA: &'static Schema;
}

/// The schema of a shared (`pub`, not `#[native]`) event, which
/// `#[derive(Event)]` writes; re-exported as `kernel::__private::EventSchema`.
/// Not [`Data`]: an event is copied, never mapped, so it skips `Data`'s
/// `#[repr(C)]` and padding checks, and must not be a field of a type that
/// is mapped.
///
/// # Safety
///
/// `SCHEMA` truthfully describes the type's fields, in order, each with its
/// own `Data` schema. Its `plain` says nothing about the event's layout.
/// Only [`unsafe_impl_event_schema!`] writes impls.
#[doc(hidden)]
pub unsafe trait EventSchema: 'static {
    const SCHEMA: &'static Schema;
}

/// `unsafe impl Data for $ty` with `SCHEMA = $schema`, generic over
/// `[$generics]`. Defined here, outside every calling crate, so the `unsafe`
/// passes their `forbid(unsafe_code)`, as for [`export!`]. For the built-in
/// impls and the derives only: the caller upholds [`Data`]'s contract.
#[doc(hidden)]
#[macro_export]
macro_rules! unsafe_impl_data {
    ([$($generics:tt)*] $ty:ty => $schema:expr) => {
        unsafe impl<$($generics)*> $crate::Data for $ty {
            const SCHEMA: &'static $crate::Schema = $schema;
        }
    };
}

/// `unsafe impl EventSchema for $ty` with `SCHEMA = $schema`, written as
/// [`unsafe_impl_data!`]. For `#[derive(Event)]` only: the caller upholds
/// [`EventSchema`]'s contract.
#[doc(hidden)]
#[macro_export]
macro_rules! unsafe_impl_event_schema {
    ([$($generics:tt)*] $ty:ty => $schema:expr) => {
        unsafe impl<$($generics)*> $crate::EventSchema for $ty {
            const SCHEMA: &'static $crate::Schema = $schema;
        }
    };
}

macro_rules! numbers {
    ($($t:ident => $shape:ident),* $(,)?) => {$(
        unsafe_impl_data!([] $t => &Schema::new(stringify!($t), Shape::$shape));
    )*};
}

numbers! {
    u8 => U8, u16 => U16, u32 => U32, u64 => U64,
    i8 => I8, i16 => I16, i32 => I32, i64 => I64,
    f32 => F32, f64 => F64,
}

unsafe_impl_data!([] () => &Schema::new("()", Shape::Unit));

unsafe_impl_data!([T: Data, const N: usize] [T; N] => &Schema::new(
    "Array",
    Shape::Array {
        of: T::SCHEMA,
        len: len_u32(N),
    },
));

const STRING: &Schema = &Schema::new("String", Shape::String);

unsafe_impl_data!([] String => STRING);

// Same schema as `String`: a borrowed string goes over as one.
unsafe_impl_data!([] str => STRING);

unsafe_impl_data!([T: Data] Vec<T> => &Schema::new("Vec", Shape::Vec(T::SCHEMA)));

// Same schema as `Vec<T>`: a borrowed slice goes over as one.
unsafe_impl_data!([T: Data] [T] => <Vec<T> as Data>::SCHEMA);

unsafe_impl_data!([T: Data] Option<T> => &Schema::new("Option", Shape::Option(T::SCHEMA)));

/// A length as the schema stores it; a longer one fails the build.
#[doc(hidden)]
pub const fn len_u32(n: usize) -> u32 {
    assert!(n <= u32::MAX as usize, "length does not fit in u32");
    n as u32
}

const fn plain(shape: &Shape) -> bool {
    match shape {
        Shape::U8
        | Shape::U16
        | Shape::U32
        | Shape::U64
        | Shape::I8
        | Shape::I16
        | Shape::I32
        | Shape::I64
        | Shape::F32
        | Shape::F64
        | Shape::Unit
        | Shape::Text { .. } => true,
        Shape::Array { of, .. } => of.plain,
        Shape::Struct(fields) => {
            let mut i = 0;
            while i < fields.len() {
                if !fields[i].ty.plain {
                    return false;
                }
                i += 1;
            }
            true
        }
        Shape::String | Shape::Vec(_) | Shape::Option(_) | Shape::Enum(_) => false,
    }
}

/// FNV-1a 64 over the canonical encoding: the shape tag byte, the name, then
/// what the shape holds (child hashes as little-endian bytes, field and
/// variant names, lengths, caps). Strings and lists are length-prefixed so
/// no two encodings run together.
const fn shape_hash(name: &'static str, shape: &Shape) -> u64 {
    let h = Fnv::new().byte(tag(shape)).str(name);
    let h = match shape {
        Shape::U8
        | Shape::U16
        | Shape::U32
        | Shape::U64
        | Shape::I8
        | Shape::I16
        | Shape::I32
        | Shape::I64
        | Shape::F32
        | Shape::F64
        | Shape::Unit
        | Shape::String => h,
        Shape::Text { cap } => h.u32(*cap),
        Shape::Array { of, len } => h.u64(of.hash).u32(*len),
        Shape::Vec(of) | Shape::Option(of) => h.u64(of.hash),
        Shape::Struct(fields) => {
            let mut h = h.u32(fields.len() as u32);
            let mut i = 0;
            while i < fields.len() {
                h = h.str(fields[i].name).u64(fields[i].ty.hash);
                i += 1;
            }
            h
        }
        Shape::Enum(variants) => {
            let mut h = h.u32(variants.len() as u32);
            let mut i = 0;
            while i < variants.len() {
                h = h.str(variants[i]);
                i += 1;
            }
            h
        }
    };
    h.0
}

const fn tag(shape: &Shape) -> u8 {
    match shape {
        Shape::U8 => 0,
        Shape::U16 => 1,
        Shape::U32 => 2,
        Shape::U64 => 3,
        Shape::I8 => 4,
        Shape::I16 => 5,
        Shape::I32 => 6,
        Shape::I64 => 7,
        Shape::F32 => 8,
        Shape::F64 => 9,
        Shape::Unit => 10,
        Shape::Text { .. } => 11,
        Shape::Array { .. } => 12,
        Shape::String => 13,
        Shape::Vec(_) => 14,
        Shape::Option(_) => 15,
        Shape::Struct(_) => 16,
        Shape::Enum(_) => 17,
    }
}

/// FNV-1a 64, fed by value so it works in `const fn`.
#[derive(Clone, Copy)]
struct Fnv(u64);

impl Fnv {
    const fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    const fn byte(self, b: u8) -> Fnv {
        Fnv((self.0 ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3))
    }

    const fn bytes(mut self, bytes: &[u8]) -> Fnv {
        let mut i = 0;
        while i < bytes.len() {
            self = self.byte(bytes[i]);
            i += 1;
        }
        self
    }

    const fn u32(self, v: u32) -> Fnv {
        self.bytes(&v.to_le_bytes())
    }

    const fn u64(self, v: u64) -> Fnv {
        self.bytes(&v.to_le_bytes())
    }

    const fn str(self, s: &str) -> Fnv {
        self.u32(s.len() as u32).bytes(s.as_bytes())
    }
}
