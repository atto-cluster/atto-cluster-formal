//! Finite abstraction of one EVEN Fold key on two paired or independent five-voter
//! groups. A commit step assumes a linearizable Raft log and durable majority.
//! Masks describe the currently connected component. A switch can disconnect
//! or crash voters (all lost local bridge copies can be rebuilt by replay).
//! No Byzantine inputs, disk rollback, independent store replacement or
//! simultaneous configuration changes. This does not verify Raft itself.
use std::collections::{HashSet, VecDeque};

const ALL: u8 = 31;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct State {
    live: u8,
    target: u8,
    // Volatile bridge presence at each voter. Durable log replay repopulates it.
    bridge: u8,
    source: u8,
    frozen: Option<u8>,
    installed: Option<u8>,
    // Observer counts successful state transitions, excluding deduplicated retries.
    effects: u8,
}

#[derive(Clone, Copy, Debug)]
enum Step { Component(u8), Destination(u8), Both(u8), Replay(u8), Freeze, Install, OldSend, NewSend }

#[derive(Clone, Copy, PartialEq)]
enum Rule { Real, EarlyExport, LateSource, LostReceipt, WrongQuorum }

fn initial() -> State {
    State { live: ALL, target: ALL, bridge: 0, source: 19, frozen: None, installed: None, effects: 0 }
}

fn step(mut s: State, action: Step, rule: Rule) -> State {
    use Step::*;
    let quorum = s.live.count_ones() >= 3;
    let destination_quorum = if rule == Rule::WrongQuorum { quorum }
        else { s.target.count_ones() >= 3 };
    // Sender retries a single (seq 3, value 7) against both old and new routes.
    match action {
        Both(mask) => { s.live = mask; s.target = mask; s.bridge &= mask; }
        Component(mask) => s.live = mask,
        Destination(mask) => { s.target = mask; s.bridge &= mask; }
        // A successful pull can come from one source replica after replay.
        // Arbitrary omissions model failed pulls. Pending copies are lost on
        // destination crash. Source crashes do not erase target copies.
        Replay(voter) if s.live != 0 && (s.frozen.is_some() || rule == Rule::EarlyExport) =>
            s.bridge |= voter & s.target,
        Freeze if quorum && s.frozen.is_none() => s.frozen = Some(s.source),
        Install if destination_quorum && s.bridge & s.target != 0 && s.installed.is_none() =>
            s.installed = Some(s.frozen.unwrap_or(s.source)),
        OldSend if quorum && (s.frozen.is_none() || rule == Rule::LateSource)
            && s.source == 19 => {
                s.source = 2*s.source + 7;
                s.effects += 1;
            }
        NewSend if destination_quorum => {
            if let Some(value) = s.installed {
                if value == 19 || (rule == Rule::LostReceipt && value == 45) {
                    s.installed = Some(2*value + 7);
                    s.effects += 1;
                }
            }
        }
        _ => {}
    }
    s
}

fn safe(s: State) -> bool {
    s.effects <= 1 &&
    s.frozen.is_none_or(|value| value == s.source) &&
    (s.installed.is_none() || s.frozen.is_some()) &&
    s.installed.unwrap_or(s.source) == if s.effects == 0 { 19 } else { 45 }
}

fn explore(rule: Rule, split: bool) -> Option<(usize, usize)> {
    use Step::*;
    let mut actions = vec![Freeze, Install, OldSend, NewSend];
    actions.extend((0..5).map(|i| Replay(1 << i)));
    if split {
        actions.extend((0..=ALL).map(Component));
        actions.extend((0..=ALL).map(Destination));
    } else {
        actions.extend((0..=ALL).map(Both));
    }
    let mut visited = HashSet::from([initial()]);
    let mut queue = VecDeque::from([initial()]);
    let mut transitions = 0;
    while let Some(s) = queue.pop_front() {
        if !safe(s) { return None; }
        if rule == Rule::Real {
            // Construct a bounded recovery path from *every* reachable state.
            // This is reachability under an explicit schedule, not fairness.
            let mut healed = s;
            let recovery = if split {
                vec![Component(ALL), Destination(ALL), Freeze, Replay(1), Component(0), Install, NewSend]
            } else { vec![Both(ALL), Freeze, Replay(1), Install, NewSend] };
            for action in recovery {
                healed = step(healed, action, rule);
                assert!(safe(healed));
            }
            assert_eq!((healed.installed, healed.effects), (Some(45), 1));
        }
        for &action in &actions {
            let next = step(s, action, rule);
            if ((s.live.count_ones() < 3 && matches!(action, Freeze|OldSend)) ||
                (s.target.count_ones() < 3 && matches!(action, Install|NewSend))) && s != next {
                return None;
            }
            transitions += 1;
            if visited.insert(next) { queue.push_back(next); }
        }
    }
    Some((visited.len(), transitions))
}

#[test]
fn handoff_five_voters_exhaust_components_and_recovery() {
    // Two pre-freeze states x 32 masks. After freeze each voter is offline,
    // online without a copy, or online with a copy. Five durable combinations.
    let (states, edges) = explore(Rule::Real, false).unwrap();
    assert_eq!(states, 2*32 + 5*3usize.pow(5));
    assert_eq!(edges, states * 41);
    println!("handoff graph {states} states, {edges} edges, all states recoverable");
    for mutation in [Rule::EarlyExport, Rule::LateSource, Rule::LostReceipt] {
        assert!(explore(mutation, false).is_none(), "missed unsafe mutation");
    }
}

#[test]
fn disjoint_voter_masks_and_recovery_without_source() {
    let (states, edges) = explore(Rule::Real, true).unwrap();
    // The source can independently occupy each of its 32 connected subsets.
    assert_eq!(states, 32 * (2*32 + 5*3usize.pow(5)));
    assert_eq!(edges, states * 73);
    println!("disjoint handoff: {states} states, {edges} transitions");
    for mutation in [Rule::WrongQuorum, Rule::EarlyExport, Rule::LateSource, Rule::LostReceipt] {
        assert!(explore(mutation, true).is_none());
    }
}
