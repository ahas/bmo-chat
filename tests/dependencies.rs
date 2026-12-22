//! Each crate's dependencies of the bmo family: the plugin takes the client it drives a provider through, and a
//! base library takes none, not even another base library.

use toml::{Table, Value};

const SECTIONS: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

fn manifest(folder: &str) -> Table {
  let path = format!("{}/{folder}/Cargo.toml", env!("CARGO_MANIFEST_DIR"));
  let text = std::fs::read_to_string(&path).expect("the manifest is readable");
  text.parse().expect("the manifest is TOML")
}

/// Every dependency the manifest names, by the key it is written under and by the package it renames, in
/// the plain sections and in each target's own.
fn dependency_names(manifest: &Table) -> Vec<String> {
  let mut tables: Vec<&Table> =
    SECTIONS.iter().filter_map(|section| manifest.get(*section)?.as_table()).collect();
  if let Some(targets) = manifest.get("target").and_then(Value::as_table) {
    for target in targets.values().filter_map(Value::as_table) {
      tables.extend(SECTIONS.iter().filter_map(|section| target.get(*section)?.as_table()));
    }
  }
  let mut names = Vec::new();
  for table in tables {
    for (key, spec) in table {
      names.push(key.clone());
      if let Some(package) = spec.get("package").and_then(Value::as_str) {
        names.push(package.to_owned());
      }
    }
  }
  names
}

#[test]
fn only_the_plugin_depends_on_the_bmo_family_and_only_on_the_client() {
  let root = manifest(".");
  let members = root["workspace"]["members"].as_array().expect("the workspace lists its members");
  for member in members.iter().filter_map(Value::as_str) {
    let mut family = dependency_names(&manifest(member));
    family.retain(|name| name.starts_with("bmo-"));
    let allowed: &[&str] = if member == "plugin" { &["bmo-chat-client"] } else { &[] };
    assert_eq!(family, allowed, "the bmo-* dependencies of {member}");
  }
}
