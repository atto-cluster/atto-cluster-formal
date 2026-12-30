//! Fixed two-group refinement check. Election and storage are abstract inputs.
//! Every step checks both real registries and both real actor hosts.
use atto_node::{Actor, Outcome, virtual_actor::Virtual};
use atto_registry::{layout::Layout, term_owner::TermOwner};

struct Sum;
impl Actor for Sum {
    const SCHEMA: u64 = 1;
    fn initial() -> Vec<u8> { vec![0] }
    fn valid(s: &[u8]) -> bool { s.len() == 1 }
    fn receive(s: &[u8], m: u64) -> Option<Vec<u8>> {
        Some(vec![s[0].checked_add(m.try_into().ok()?)?])
    }
}

fn owner(group: usize, term: u64) -> TermOwner {
    let mut entry = TermOwner::new(8 + group as u64);
    assert!(entry.install(1 + (term - 1) % 5, term));
    entry
}

#[test]
fn paired_histories_preserve_fences_receipts_and_independence() {
    let layout = Layout::paired();
    let mut steps = 0;
    for history in 0..100_000usize {
        let mut code = history;
        let mut terms = [1u64; 2];
        let mut counts = [0u64; 2];
        let mut owners = [owner(0, 1), owner(1, 1)];
        let mut hosts = [Virtual::<Sum>::default(), Virtual::<Sum>::default()];
        for _ in 0..5 {
            let action = code % 10;
            code /= 10;
            let group = action % 2;
            let id = 8 + group as u64;
            let term = terms[group];
            let node = 1 + (term - 1) % 5;
            let other = hosts[1-group].image();
            match action / 2 {
                0 => {
                    assert!(owners[group].permits(true, node, term));
                    let routed = layout.group(id).unwrap() as usize;
                    counts[group] += 1;
                    assert_eq!(hosts[routed].deliver(id, counts[group], 1), Outcome::Applied);
                }
                1 => {
                    terms[group] += 1;
                    assert!(owners[group].install(1 + term % 5, term + 1));
                    assert!(!owners[group].permits(true, node, term));
                    assert!(!owners[group].install(node, term));
                }
                2 => {
                    let saved = hosts[group].image();
                    let (voter, epoch) = owners[group].assignment().unwrap();
                    hosts[group] = Virtual::default();
                    assert!(hosts[group].restore(&saved));
                    owners[group] = TermOwner::new(id);
                    assert!(owners[group].install(voter, epoch));
                }
                3 => {
                    let seq = counts[group];
                    let expected = if seq == 0 { Outcome::Rejected } else { Outcome::Duplicate };
                    assert_eq!(hosts[group].deliver(id, seq, 1), expected);
                    assert_eq!(hosts[group].deliver(id, seq, 2), Outcome::Rejected);
                }
                _ => {
                    hosts[group].passivate();
                    assert!(!owners[group].permits(false, node, term));
                    assert_eq!(hosts[group].deliver(id, counts[group] + 2, 1), Outcome::Rejected);
                }
            }
            assert_eq!(other, hosts[1-group].image(), "history {history}");
            for i in 0..2 {
                assert_eq!(owners[i].assignment(), Some((1 + (terms[i]-1)%5, terms[i])));
                let expected = (counts[i] > 0).then(|| vec![counts[i] as u8]);
                assert_eq!(hosts[i].state(8 + i as u64), expected);
                assert_eq!(hosts[i].state(9 - i as u64), None);
            }
            steps += 1;
        }
    }
    assert_eq!(steps, 500_000);
    println!("paired histories 100000, verified transitions {steps}");
}
