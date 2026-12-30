//! Independent, bottom-up oracle for the pinned common-source manifest.
//! Checks hosted preflight decisions only, not guest linking.
use atto_registry::library::{Layer::{Core, Alloc, Std}, Profile};
use std::collections::BTreeSet;

#[test]
fn canonical_library_all_profiles() {
    let manifest: serde_json::Value = serde_json::from_str(
        include_str!("library-layers-v1.json")).unwrap();
    let units = manifest["sources"].as_array().unwrap();
    assert_eq!(units.len(),97);
    let mut decisions = 0;
    for layer in [Core,Alloc,Std] {
        for flags in 0..4 {
            let profile = Profile { layer, supplied_allocator: flags & 1 != 0, stdio: flags & 2 != 0 };
            let mut allowed = BTreeSet::new();
            loop {
                let before = allowed.len();
                for unit in units {
                    let visible = match unit["layer"].as_str().unwrap() {
                        "core" => true,
                        "alloc" => layer != Core,
                        "std" => layer == Std,
                        other => panic!("unexpected layer {other}"),
                    };
                    let ready = unit["capabilities"].as_array().unwrap().iter().all(|c|
                        match c.as_str().unwrap() {
                            "pure" => true,
                            "allocator" => flags & 1 != 0,
                            "os.stdio" => flags & 2 != 0,
                            other => panic!("unexpected capability {other}"),
                        });
                    if visible && ready && unit["imports"].as_array().unwrap().iter()
                        .all(|dep| allowed.contains(dep.as_str().unwrap())) {
                        allowed.insert(unit["path"].as_str().unwrap());
                    }
                }
                if before == allowed.len() { break; }
            }
            for unit in units {
                let path = unit["path"].as_str().unwrap();
                assert_eq!(profile.admit(path).is_ok(),allowed.contains(path),"{path} {profile:?}");
                decisions += 1;
            }
        }
    }
    assert_eq!(decisions,1164);
    println!("canonical_library {decisions} profile decisions");
}
