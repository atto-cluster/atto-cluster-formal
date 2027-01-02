//! Bounded exploration using actual Mobile images, Atto reducers and permits.
//! Commits below model a quorum decision. Never manufacture an export.
use atto_messaging::{credits::Credits, Error};
use atto_node::{guest::{Program, Reducer}, mobile::Mobile, Outcome::*};
use std::collections::{HashSet, VecDeque};

struct Fold;
impl Program for Fold {
    const SCHEMA: u64 = 701;
    const SOURCE: &'static str = include_str!("fold.atto");
}
type Key = Mobile<Reducer<Fold>>;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Slot {
    stores: [Vec<u8>; 2],
    // Even phases are active. Odd phases await an independent install.
    phase: u16,
    // 0 = pending, 1 = committed without a reply, 2 = observed success.
    progress: u8,
}

impl Slot {
    fn initial(home: u16) -> Self {
        let stores = std::array::from_fn(|i| {
            let mut k = Key::new(264 + u64::from(home),home,i as u16).unwrap();
            if i == home as usize {
                assert_eq!(k.deliver(1,1,11 + u64::from(home)),Applied);
            }
            k.image()
        });
        Self { stores, phase:0, progress:0 }
    }

    fn restore(&self, home: u16, side: u16) -> Key {
        let k = Key::restore(264 + u64::from(home),home,side,&self.stores[side as usize]).unwrap();
        assert_eq!(k.image(),self.stores[side as usize]);
        k
    }

    fn owner(&self, home: u16) -> u16 { home ^ (self.phase/2 % 2) }

    fn invariant(&self, home: u16) {
        let first = 11 + u64::from(home);
        let value = if self.progress == 0 { first } else { first*2 + 3 + u64::from(home) };
        for side in 0..2 {
            let active = self.phase % 2 == 0 && side == self.owner(home);
            let mut k = self.restore(home,side);
            assert_eq!(k.active(),active);
            if active {
                assert_eq!(k.state().unwrap(),value.to_be_bytes());
                assert_eq!(k.generation(),1 + u64::from(self.phase/2));
            } else {
                assert!(k.state().is_none());
            }
            // Reused owners must reject earlier as well as future generations.
            for generation in 1..=4 {
                if !active || generation != k.generation() {
                    assert_eq!(k.deliver(generation,2,99),Rejected);
                    assert!(!k.freeze(generation));
                } else if self.progress > 0 {
                    assert_eq!(k.deliver(generation,2,99),Rejected);
                }
                assert_eq!(k.image(),self.stores[side as usize]);
            }
        }
    }

    fn handoff(&mut self, home: u16) {
        let side = self.owner(home);
        let mut source = self.restore(home,side);
        if self.phase % 2 == 0 {
            assert!(source.freeze(1 + u64::from(self.phase/2)));
            self.stores[side as usize] = source.image();
        } else {
            // Every pending handoff loses its volatile cache before a pull.
            let frozen = source.export().unwrap();
            let mut target = self.restore(home,1-side);
            assert!(target.install(side,&frozen));
            let installed = target.image();
            assert!(!target.install(side,&frozen));
            assert_eq!(target.image(),installed);
            self.stores[(1-side) as usize] = installed;
        }
        self.phase += 1;
    }

    fn attempt(&mut self, home: u16, lost: bool) {
        let side = self.owner(home);
        let mut k = self.restore(home,side);
        let outcome = k.deliver(1 + u64::from(self.phase/2),2,3 + u64::from(home));
        assert_eq!(outcome,if self.progress == 0 { Applied } else { Duplicate });
        self.stores[side as usize] = k.image();
        self.progress = if lost { 1 } else { 2 };
    }
}

#[test]
fn two_keys_lost_replies_restarts_and_return_migrations() {
    let mut queue = VecDeque::from([[Slot::initial(0),Slot::initial(1)]]);
    let mut seen = HashSet::new();
    let mut transitions = 0;
    let mut worst_recovery = 0;
    let mut witnesses = 0;
    while let Some(world) = queue.pop_front() {
        if !seen.insert(world.clone()) { continue; }
        let mut recovery = 0;
        for i in 0..2 {
            let home = i as u16;
            let slot = &world[i];
            slot.invariant(home);
            if slot.phase < 4 {
                let mut next = world.clone();
                next[i].handoff(home);
                queue.push_back(next);
                transitions += 1;
            }
            if slot.phase % 2 == 0 && slot.progress < 2 {
                for lost in [true,false] {
                    let mut next = world.clone();
                    next[i].attempt(home,lost);
                    queue.push_back(next);
                    transitions += 1;
                }
            }
            // Construct a recovery suffix from every reachable state. After
            // healing, finish existing moves, admit one key at a time and
            // deliver receipts fairly. No more moves, crashes or packet loss.
            let mut healed = slot.clone();
            if healed.phase % 2 == 1 { healed.handoff(home); recovery += 1; }
            if healed.progress < 2 { healed.attempt(home,false); recovery += 1; }
            healed.invariant(home);
            assert_eq!(healed.progress,2);
            if slot.progress == 1 && slot.phase == 4 { witnesses += 1; }
        }
        worst_recovery = worst_recovery.max(recovery);
    }
    assert!(witnesses > 0);
    assert_eq!(worst_recovery,4);
    assert!(seen.len() >= 225);
    println!("generation_recovery {} states {transitions} transitions {witnesses} lost-ack returns, max {worst_recovery} fair steps",seen.len());
}

#[test]
fn mixed_credit_traces_across_leadership_change() {
    // All six-event histories of two mobile requests, a legacy request,
    // each corresponding settlement, and a leadership change.
    let bytes = [16usize,16,8];
    let mut refused = 0;
    let mut retained = 0;
    for mut history in 0..7usize.pow(6) {
        let pool = Credits::new(2,24);
        let mut term = 1;
        pool.publish(Some(term));
        let mut live = [None,None,None];
        for _ in 0..6 {
            let op = history % 7;
            history /= 7;
            let count = live.iter().flatten().count();
            let used = (0..3).filter(|&i| live[i].is_some()).map(|i| bytes[i]).sum::<usize>();
            assert!(count <= 2 && used <= 24);
            match op {
                0..=2 if live[op].is_none() => {
                    let grant = pool.acquire(term,bytes[op],None);
                    if count == 2 || used + bytes[op] > 24 {
                        assert!(matches!(grant,Err(Error::Full)));
                        refused += 1;
                    } else {
                        live[op] = Some(grant.unwrap());
                    }
                }
                3..=5 => drop(live[op-3].take()),
                6 => {
                    pool.publish(None);
                    assert!(matches!(pool.acquire(term,8,None),Err(Error::Stale)));
                    term += 1;
                    pool.publish(Some(term));
                    assert!(matches!(pool.acquire(term-1,8,None),Err(Error::Stale)));
                    if count != 0 {
                        assert!(matches!(pool.acquire(term,24,None),Err(Error::Full)));
                        retained += 1;
                    }
                }
                _ => (),
            }
        }
        drop(live);
        let a = pool.acquire(term,16,None).unwrap();
        let b = pool.acquire(term,8,None).unwrap();
        assert!(matches!(pool.acquire(term,1,None),Err(Error::Full)));
        drop((a,b));
    }
    assert!(refused > 0 && retained > 0);
    println!("generation_credits 117649 histories {refused} full {retained} cross-term holds");
}
