//! All permutations of two promotions, stale and current writes and a duplicate.
//! This assumes an authoritative external grant stream and local SQLite serialization.
use atto_streams::{Log, Outcome};
fn visit(order: &mut [usize], index: usize, count: &mut usize) {
    if index < order.len() {
        for j in index..order.len() {
            order.swap(index, j);
            visit(order, index + 1, count);
            order.swap(index, j);
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("actor");
    let mut owners = [Some(Log::activate(&path, 1, 11).unwrap()), None, None];
    let mut current = 0;
    let mut applied = false;
    for &op in order.iter() {
        if op < 2 {
            let i = op + 1;
            let log = Log::activate(&path, i as u64 + 1, i as u64 + 11);
            assert_eq!(log.is_ok(), i > current, "{order:?}");
            if i > current {
                current = i;
                owners[i] = Some(log.unwrap());
            }
        } else {
            let i = (op - 2).min(2);
            if let Some(o) = owners[i].as_mut() {
                let expected = if i != current {
                    Outcome::Stale
                } else if applied {
                    Outcome::Duplicate
                } else {
                    applied = true;
                    Outcome::Applied
                };
                assert_eq!(o.apply(2, 99, 7).unwrap(), expected, "{order:?}");
            }
        }
        assert_eq!(
            owners[current].as_ref().unwrap().total().unwrap(),
            if applied { 7 } else { 0 }
        );
    }
    // Eventual delivery after connectivity returns and the current owner is reachable.
    let o = owners[2].as_mut().unwrap();
    assert_eq!(
        o.apply(2, 99, 7).unwrap(),
        if applied {
            Outcome::Duplicate
        } else {
            Outcome::Applied
        }
    );
    assert_eq!(o.total().unwrap(), 7);
    *count += 1;
}
#[test]
fn schedules() {
    let mut count = 0;
    visit(&mut [0, 1, 2, 3, 4, 5], 0, &mut count);
    assert_eq!(count, 720);
    println!("{count} grant and delivery schedules");
}
#[test]
fn five_voter_intersection() {
    let majority = |mask: u32| mask.count_ones() >= 3;
    let mut pairs = 0;
    for left in 0u32..32 {
        assert_ne!(majority(left), majority(!left & 31));
        for right in 0u32..32 {
            if majority(left) && majority(right) {
                assert_ne!(left & right, 0);
                pairs += 1;
            }
        }
    }
    assert_eq!(pairs, 256);
}
