//! What a unit keeps about itself on this machine: the data root its key stands under, and the refusals of that
//! key it has said.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The platform's data root: `BMO_DATA_DIR`, else `~/.local/share/bmo/data`; none where neither is known.
pub fn data_root() -> Option<PathBuf> {
  std::env::var_os("BMO_DATA_DIR")
    .filter(|root| !root.is_empty())
    .map(PathBuf::from)
    .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/share/bmo/data")))
}

/// One called service's refusal of a unit's key, said once for the process and with no credential in it.
#[derive(Debug)]
pub struct Retried {
  unit: &'static str,
  whom: &'static str,
  said: AtomicBool,
}

impl Retried {
  /// `whom` refusing the key of the unit its lines name as `unit`.
  pub const fn new(unit: &'static str, whom: &'static str) -> Self {
    Self {
      unit,
      whom,
      said: AtomicBool::new(false),
    }
  }

  /// The retry said, the first time alone.
  pub fn say(&self) {
    if !self.said.swap(true, Ordering::Relaxed) {
      eprintln!("{}: {} refused the unit's key and was asked again without it", self.unit, self.whom);
    }
  }
}
