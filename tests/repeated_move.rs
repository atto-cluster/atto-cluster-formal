//! Bounded refinement check against the real actor host. The transport may
//! delay, duplicate or reorder any exported image. It cannot forge one.
use atto_node::{guest::{Reducer, Program}, mobile::Mobile, Outcome::*};
use std::collections::{HashSet, VecDeque};

struct Fold;
impl Program for Fold {
    const SCHEMA: u64 = 701;
    const SOURCE: &'static str = include_str!("fold.atto");
}
type Key = Mobile<Reducer<Fold>>;

#[derive(Clone, PartialEq, Eq, Hash)]
struct World {
    stores: [Vec<u8>;2],
    packets: Vec<Vec<u8>>,
    // Independent oracle: number of installs and accepted deliveries.
    moves: usize,
    delivered: u64,
}

impl World {
    fn load(&self, side: usize) -> Key {
        Key::restore(8,0,side as u16,&self.stores[side]).unwrap()
    }
}

#[test]
fn repeated_move_recover_every_prefix_and_reorder_all_exports() {
    let mut queue = VecDeque::from([World {
        stores: std::array::from_fn(|i| Key::new(8,0,i as u16).unwrap().image()),
        packets: Vec::new(), moves: 0, delivered: 0,
    }]);
    let mut seen = HashSet::new();
    let mut edges = 0;
    let mut complete = 0;
    while let Some(w) = queue.pop_front() {
        if !seen.insert(w.clone()) { continue; }
        let pending = w.moves < w.packets.len();
        let owner = w.moves % 2;
        let generation = 1 + w.moves as u64;
        let value = (1..=w.delivered).fold(0u64, |n,m| 2*n+m);
        if w.moves == 4 && w.delivered == 4 { complete += 1; }
        for side in 0..2 {
            let active = !pending && side == owner;
            let actor = w.load(side);
            assert_eq!(actor.active(),active);
            assert_eq!(actor.image(),w.stores[side]);
            if active {
                assert_eq!(actor.generation(),generation);
                assert_eq!(actor.state().unwrap(),value.to_be_bytes());
            } else { assert!(actor.state().is_none()); }
            if !active && actor.generation() > 1 {
                assert_eq!(actor.export().unwrap(),w.packets[actor.generation() as usize-2]);
            }
            for epoch in 1..=6 {
                for seq in 1..=4 {
                    for input in [seq,99] {
                        if input == 99 && seq == w.delivered+1 { continue; }
                        let mut node = w.load(side);
                        let result = node.deliver(epoch,seq,input);
                        edges += 1;
                        let wanted = if active && epoch == generation && input == seq {
                            if seq == w.delivered+1 { Applied }
                            else if seq == w.delivered { Duplicate }
                            else { Rejected }
                        } else { Rejected };
                        assert_eq!(result,wanted);
                        if result == Applied {
                            let mut next = w.clone();
                            next.delivered += 1;
                            next.stores[side] = node.image();
                            queue.push_back(next);
                        } else { assert_eq!(node.image(),w.stores[side]); }
                    }
                }
                if w.moves < 4 {
                    let mut node = w.load(side);
                    let ok = node.freeze(epoch);
                    edges += 1;
                    assert_eq!(ok,active && epoch == generation && w.delivered != 0);
                    if ok {
                        let mut next = w.clone();
                        next.packets.push(node.export().unwrap());
                        next.stores[side] = node.image();
                        queue.push_back(next);
                    } else { assert_eq!(node.image(),w.stores[side]); }
                }
            }
            for (i,packet) in w.packets.iter().enumerate() {
                for from in 0..2 {
                    let mut node = w.load(side);
                    let ok = node.install(from as u16, packet);
                    edges += 1;
                    assert_eq!(ok,pending && i == w.moves && from == owner && side != owner);
                    if ok {
                        let mut next = w.clone();
                        next.moves += 1;
                        next.stores[side] = node.image();
                        queue.push_back(next);
                    } else { assert_eq!(node.image(),w.stores[side]); }
                }
            }
        }
    }
    assert_eq!(complete,35);
    println!("repeated_move {} states {edges} transitions {complete} completed histories",seen.len());
}
