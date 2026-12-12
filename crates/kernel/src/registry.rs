//! The registry: every [`Export`] in the program, by name. Built once, on
//! the first [`registry()`] call, from the link-time `EXPORTS` slice.
//!
//! Never read by typed access (`resource`, `send`, `flush`): those go by
//! the slots the derives number.

use std::fmt;

pub use kernel_registry::*;

/// Every export, sorted by name; no name twice.
pub struct Registry {
    exports: Vec<&'static Export>,
}

impl Registry {
    /// The registry of `exports`, or the first name exported twice. Takes
    /// each export's slot, so every slot exists from here on.
    pub fn build(exports: &'static [Export]) -> Result<Registry, RegistryError> {
        let mut sorted: Vec<&'static Export> = exports.iter().collect();
        sorted.sort_by_key(|export| export.name);
        if let Some(pair) = sorted.windows(2).find(|pair| pair[0].name == pair[1].name) {
            return Err(RegistryError {
                name: pair[0].name,
                first: (pair[0].provider, pair[0].version),
                second: (pair[1].provider, pair[1].version),
            });
        }
        for export in &sorted {
            (export.slot)();
        }
        Ok(Registry { exports: sorted })
    }

    /// The export named `name` (`crate::Type`, `crate::function`,
    /// `kernel::OnChanged<crate::Type>`).
    pub fn get(&self, name: &str) -> Option<&'static Export> {
        self.exports
            .binary_search_by(|export| export.name.cmp(name))
            .ok()
            .map(|i| self.exports[i])
    }

    /// Every export, sorted by name.
    pub fn iter(&self) -> impl Iterator<Item = &'static Export> + '_ {
        self.exports.iter().copied()
    }

    /// How many exports there are.
    pub fn len(&self) -> usize {
        self.exports.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.exports.is_empty()
    }
}

/// A name exported twice: by whom, `(provider, version)`, each time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryError {
    pub name: &'static str,
    pub first: (&'static str, &'static str),
    pub second: (&'static str, &'static str),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (p1, v1) = self.first;
        let (p2, v2) = self.second;
        write!(
            f,
            "{} is exported twice: by {p1} {v1} and {p2} {v2}",
            self.name
        )
    }
}

impl std::error::Error for RegistryError {}

/// The program's registry, built from every export on the first call.
/// Not on wasm32, where a guest declares its exports through the ABI.
#[cfg(not(target_family = "wasm"))]
pub fn registry() -> Result<&'static Registry, &'static RegistryError> {
    use std::sync::LazyLock;

    static REGISTRY: LazyLock<Result<Registry, RegistryError>> =
        LazyLock::new(|| Registry::build(&EXPORTS));
    REGISTRY.as_ref()
}
