//! Independent, bottom-up oracle for the pinned common-source manifest.
//! Checks hosted preflight decisions only, not guest linking.
use atto_registry::library::{Capability, Layer::{Core, Alloc, Std, Actor}, Profile};
use std::collections::BTreeSet;

#[test]
fn canonical_library_all_profiles() {
    let manifest: serde_json::Value = serde_json::from_str(
        include_str!("library-layers-v1.json")).unwrap();
    let units = manifest["sources"].as_array().unwrap();
    assert_eq!(units.len(),186);
    assert_eq!(units.iter().map(|u| u["path"].as_str().unwrap()).collect::<BTreeSet<_>>().len(),units.len());
    let mut decisions = 0;
    for layer in [Core,Alloc,Std,Actor] {
        for flags in 0..32 {
            let mut grants = Vec::new();
            for (bit, extra) in [(4,Capability::Filesystem),(8,Capability::Process),(16,Capability::Scheduler)] {
                if flags & bit != 0 { grants.push(extra); }
            }
            let profile = Profile { layer, supplied_allocator: flags & 1 != 0, stdio: flags & 2 != 0 };
            let mut allowed = BTreeSet::new();
            loop {
                let before = allowed.len();
                for unit in units {
                    let visible = match unit["layer"].as_str().unwrap() {
                        "core" => true,
                        "alloc" => layer != Core,
                        "std" => layer == Std,
                        "actor" => layer == Actor,
                        other => panic!("unexpected layer {other}"),
                    };
                    let ready = unit["capabilities"].as_array().unwrap().iter().all(|c|
                        match c.as_str().unwrap() {
                            "pure" => true,
                            "allocator" => flags & 1 != 0,
                            "os.stdio" => flags & 2 != 0,
                            "os.fs" => flags & 4 != 0,
                            "os.process" => flags & 8 != 0,
                            "host.scheduler" => flags & 16 != 0,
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
                let actual = profile.admit_with(path,&grants);
                if grants.is_empty() { assert_eq!(profile.admit(path),actual); }
                assert_eq!(actual.is_ok(),allowed.contains(path),"{path} {profile:?} {grants:?}");
                decisions += 1;
            }
        }
    }
    assert_eq!(decisions,23808);
    println!("canonical_library {decisions} profile decisions");
}
