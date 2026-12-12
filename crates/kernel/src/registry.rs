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
    /// The registry of `exports`, or every name exported more than once.
    /// Takes each export's slot, so every slot exists from here on.
    pub fn build(exports: &'static [Export]) -> Result<Registry, RegistryError> {
        let mut sorted: Vec<&'static Export> = exports.iter().collect();
        // The whole key, not just the name: the error lists the entries
        // of a name in this order, whatever the link order was.
        sorted.sort_by_key(|export| (export.name, export.provider, export.version, export.module));
        let duplicates: Vec<Duplicate> = sorted
            .chunk_by(|a, b| a.name == b.name)
            .filter(|run| run.len() > 1)
            .map(|run| Duplicate {
                name: run[0].name,
                entries: run.iter().map(|export| Origin::of(export)).collect(),
            })
            .collect();
        if !duplicates.is_empty() {
            return Err(RegistryError { duplicates });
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

/// Names exported more than once: the registry can't tell their entries
/// apart. Each [`Duplicate`] once, sorted by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryError {
    pub duplicates: Vec<Duplicate>,
}

/// One name exported more than once, with every entry exporting it, sorted
/// by provider, version and module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duplicate {
    pub name: &'static str,
    pub entries: Vec<Origin>,
}

/// Where an entry came from, to find it by: what it is, the module it was
/// written in, and the provider and version of its crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin {
    pub kind: Kind,
    pub provider: &'static str,
    pub version: &'static str,
    pub module: &'static str,
}

impl Origin {
    fn of(export: &Export) -> Origin {
        Origin {
            kind: export.kind,
            provider: export.provider,
            version: export.version,
            module: export.module,
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} in {} by {} {}",
            self.kind, self.module, self.provider, self.version
        )
    }
}

/// `shell::Lux is exported twice: Resource in shell::a by shell 0.3 and
/// Resource in shell::b by shell 0.3`.
impl fmt::Display for Duplicate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.entries.len() {
            2 => write!(f, "{} is exported twice: ", self.name)?,
            n => write!(f, "{} is exported {n} times: ", self.name)?,
        }
        let last = self.entries.len() - 1;
        for (i, origin) in self.entries.iter().enumerate() {
            match i {
                0 => {}
                _ if i == last => f.write_str(" and ")?,
                _ => f.write_str(", ")?,
            }
            write!(f, "{origin}")?;
        }
        Ok(())
    }
}

/// Every duplicate, `; `-separated.
impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, duplicate) in self.duplicates.iter().enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            write!(f, "{duplicate}")?;
        }
        Ok(())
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
