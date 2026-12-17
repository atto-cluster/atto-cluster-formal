use atto_messaging::{Window, Ticket, Error};
use atto_registry::{Registry, Route};
use std::collections::{BTreeSet, VecDeque};

// Saturate the reachable graph for two slots, two bytes, two epochs,
// at most three successful reservations per epoch, including empty messages.
// Failed reservations and arbitrary settlements remain enabled at the bound.
#[test]
fn credit_graph() {
    let mut seen = BTreeSet::new();
    let mut q = VecDeque::from([(Window::new(1,2,2),1u64,0u64,[None::<usize>;3])]);
    let mut edges = 0usize;
    while let Some((w,e,last,live)) = q.pop_front() {
        if !seen.insert((w.clone(),e,last,live)) { continue; }
        let slots = live.iter().flatten().count();
        let bytes = live.iter().flatten().sum::<usize>();
        assert_eq!(w.available(),(2-slots,2-bytes));
        for epoch in 0..=2 {
            for size in 0..=3 {
                let mut next = w.clone();
                let mut model = live;
                let err = if epoch!=e { Some(Error::Stale) }
                    else if slots==2 || size+bytes>2 { Some(Error::Full) } else { None };
                if let Some(err) = err {
                    assert_eq!(next.reserve(epoch,size),Err(err));
                    assert_eq!(next,w);
                } else if last<3 {
                    assert_eq!(next.reserve(epoch,size),Ok(Ticket{epoch,sequence:last+1}));
                    model[last as usize]=Some(size);
                    q.push_back((next,e,last+1,model));
                } else { continue; }
                edges+=1;
            }
            for sequence in 0..=4 {
                let mut next = w.clone();
                let mut model = live;
                let ok = epoch==e && (1..=3).contains(&sequence) &&
                    model[sequence as usize-1].take().is_some();
                assert_eq!(next.settle(Ticket{epoch,sequence}),ok);
                if !ok { assert_eq!(next,w); }
                q.push_back((next,e,last,model));
                edges+=1;
            }
            let mut next = w.clone();
            if epoch>e && slots==0 {
                next.advance(epoch).unwrap();
                q.push_back((next,epoch,0,live));
            } else {
                assert!(next.advance(epoch).is_err());
                assert_eq!(next,w);
            }
            edges+=1;
        }
    }
    println!("{} reachable states, {edges} transitions",seen.len());
    assert!(seen.len()>50 && edges>1500);
}

// All four-event traces of grants by either owner and tombstones at epochs 1..3.
// Highest epoch wins, with the first event breaking ties.
#[test]
fn ownership_traces() {
    for mut trace in 0..9usize.pow(4) {
        let mut r = Registry::default();
        let mut history = vec![];
        for _ in 0..4 {
            let node = (trace%3) as u64;
            let epoch = (trace/3%3+1) as u64;
            trace/=9;
            let changed = if node==0 { r.revoke(1,epoch) }
                else { r.grant(1,Route{node,epoch,incarnation:node+2,until:7}) };
            assert_eq!(changed,history.iter().all(|&(e,_)| e<epoch));
            history.push((epoch,node));
            let &(best,owner) = history.iter().rev().max_by_key(|x| x.0).unwrap();
            for n in 1..=2 {
                for e in 1..=3 {
                    assert_eq!(r.accepts(1,n,n+2,e,6), (e,n)==(best,owner));
                    assert!(!r.accepts(1,n,n+3,e,6));
                }
            }
        }
        assert!(r.resolve(1,7).is_none());
    }
}
