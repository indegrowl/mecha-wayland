//! Writes `registry_1k.rs`: the invocation `registry_1k!(X0, …, X999)`.
//! `macro_rules!` can't make identifiers, and a registry name is the type's
//! name, so the thousand names are written out here rather than by hand.

use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let mut out = String::from("registry_1k!(");
    for i in 0..1000 {
        write!(out, "X{i},").unwrap();
    }
    out.push_str(");\n");
    let path = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("registry_1k.rs");
    std::fs::write(path, out).unwrap();
    println!("cargo::rerun-if-changed=build.rs");
}
