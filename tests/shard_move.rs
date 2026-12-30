//! Exhaust the finite control graph for three moves and two image values.
//! Assumes ordered, committed input. No clock or network fairness assumption.
use atto_registry::{layout::Layout, migration::{Bucket, Entry, Fence}};
use atto_node::{guest::{Program, Reducer}, virtual_actor::Virtual, Outcome::*};
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum Phase { Serving, Frozen(u8), Installed(u8) }

#[test]
fn shard_move_graph() {
    use Entry::*;
    use Phase::*;
    let bucket = Layout::paired().shard(8).unwrap();
    let mut alphabet = Vec::new();
    for generation in 1..=4 {
        for group in 0..=1 {
            for id in [bucket, bucket ^ 2] {
                let f = Fence { bucket: id, group, generation };
                for image in [vec![1], vec![2]] {
                    if generation < 4 {
                        alphabet.push(Freeze { source: f, image: image.clone() });
                    }
                    alphabet.push(Stage { target: f, image });
                }
                alphabet.extend([Publish(f), Abort(f)]);
            }
        }
    }
    let mut queue = VecDeque::from([(Vec::<Entry>::new(), 0u16, 1u64, Serving)]);
    let mut seen = HashSet::new();
    let mut edges = 0;
    while let Some((log, owner, generation, phase)) = queue.pop_front() {
        let state = Bucket::recover(bucket, &log).unwrap();
        let live = Fence { bucket, group: owner, generation };
        let next = Fence { bucket, group: 1-owner, generation: generation+1 };
        assert_eq!(state.route(8), (phase == Serving).then_some(live));
        assert_eq!(state.route(9), None);
        match phase {
            Serving => assert!(state.transfer().is_none()),
            Frozen(x) | Installed(x) => {
                let (token, image) = state.transfer().unwrap();
                assert_eq!(token, next);
                assert_eq!(image, [x]);
            }
        }
        if !seen.insert((state.clone(), owner, generation, phase)) { continue; }
        let mut progress = 0;
        for e in &alphabet {
            edges += 1;
            let expected = match (phase, e) {
                (Serving, Freeze { source, image }) if *source == live =>
                    Some((owner, generation, Frozen(image[0]))),
                (Frozen(x), Stage { target, image }) if *target == next && image[0] == x =>
                    Some((owner, generation, Installed(x))),
                (Installed(_), Publish(t)) if *t == next => Some((1-owner, generation+1, Serving)),
                (Frozen(_) | Installed(_), Abort(t)) if *t == next => Some((owner, generation+1, Serving)),
                _ => None,
            };
            let mut actual = state.clone();
            assert_eq!(actual.apply(e), expected.is_some(), "{log:?} -> {e:?}");
            if let Some((group, epoch, status)) = expected {
                progress += 1;
                let mut path = log.clone();
                path.push(e.clone());
                assert_eq!(Bucket::recover(bucket, &path), Some(actual));
                queue.push_back((path, group, epoch, status));
            } else {
                assert_eq!(actual, state);
            }
        }
        if phase != Serving { assert_eq!(progress, 2); }
    }
    // Five owner/generation combinations have five phases each, two terminal owners.
    assert_eq!(seen.len(), 27);
    assert_eq!(edges, 27 * 88);
    println!("shard_move {} states {edges} transitions", seen.len());
}

struct Fold;
impl Program for Fold {
    const SCHEMA: u64 = 701;
    const SOURCE: &'static str = include_str!("fold.atto");
}

#[test]
fn shard_move_restores_guest_and_delivery_history() {
    use Entry::*;
    let bucket = Layout::paired().shard(8).unwrap();
    let mut src = Virtual::<Reducer<Fold>>::default();
    assert_eq!(src.deliver(8, 1, 11), Applied);
    src.passivate();
    let mut state = Bucket::new(bucket).unwrap();
    let source = state.route(8).unwrap();
    let mut log = vec![Freeze { source, image: src.image() }];
    assert!(state.apply(&log[0]));
    let (target, image) = state.transfer().unwrap();
    let mut dst = Virtual::<Reducer<Fold>>::default();
    assert!(dst.restore(image));
    log.push(Stage { target, image: dst.image() });
    assert!(Bucket::recover(bucket, &log).unwrap().route(8).is_none());
    log.push(Publish(target));
    let recovered = Bucket::recover(bucket, &log).unwrap();
    assert_ne!(recovered.route(8), Some(source));
    assert_eq!(recovered.route(8), Some(target));
    assert_eq!(dst.deliver(8, 1, 11), Duplicate);
    assert_eq!(dst.deliver(8, 1, 99), Rejected);
    assert_eq!(dst.deliver(8, 2, 3), Applied);
    assert_eq!(dst.state(8).unwrap(), 25u64.to_be_bytes());
    assert_eq!(src.state(8).unwrap(), 11u64.to_be_bytes());
}
