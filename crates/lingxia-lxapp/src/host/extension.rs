//! The native extensions this host links: the `(id, version)` table `lingxia::host!` hands
//! over once, from the host crate's build script.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

static LINKED: Mutex<Option<HashMap<&'static str, &'static str>>> = Mutex::new(None);

fn linked() -> MutexGuard<'static, Option<HashMap<&'static str, &'static str>>> {
    LINKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Records the host's linked extensions; `lingxia::host!` calls it with its generated table.
#[doc(hidden)]
pub fn register_linked_extensions(table: &'static [(&'static str, &'static str)]) {
    linked()
        .get_or_insert_with(HashMap::new)
        .extend(table.iter().copied());
}

/// The version of extension `id` this host links, if it links it.
pub fn linked_extension_version(id: &str) -> Option<&'static str> {
    linked().as_ref()?.get(id).copied()
}

