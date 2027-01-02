//! Bounded refinement of the real replicated application. Raft supplies a
//! per-group committed order. No progress or correctness of Raft is assumed
//! from counting abstract quorum masks. A delayed installation may remain
//! in the network indefinitely, even after its sender has moved again.
use atto_consensus::oaid::{Book,Call,Domain,Op,Status};
use std::collections::{BTreeMap,VecDeque};

const KEY:&[u8]=b"OAID\x01\0\x01t\0\x01n\0\x01f\x03\0\0\0\0\0\0\0\x2a";
const LAST:u64=3;
const MOVES:usize=3;
type Replica=[Book;3];
type Image=[Vec<u8>;3];

#[derive(Clone,Debug,Eq,PartialEq,Ord,PartialOrd)]
struct Model {
    group:u8,
    pending:bool,
    seq:u64,
    // Keep the exact committed transfer history for arbitrary redelivery.
    moves:Vec<(u8,u8,u64)>,
    terms:[u64;3],
}

fn value(seq:u64)->u64 {seq+1}
fn fold(seq:u64)->u64 {(1..=seq).fold(0,|s,i|2*s+value(i))}
fn deliver(g:u8,term:u64,generation:u64,seq:u64)->Call {
    Call{op:Op::Deliver,group:g,other:g,term,generation,sequence:seq,
        value:value(seq),state:0,deadline_ms:1,key:KEY.into()}
}
fn packet(m:&Model,i:usize)->Call {
    let (source,target,seq)=m.moves[i];
    Call{op:Op::Install,group:target,other:source,term:0,generation:i as u64+2,
        sequence:seq,value:value(seq),state:fold(seq),deadline_ms:1,key:KEY.into()}
}
fn accept_scheduled(groups:&mut Replica,m:&Model) {
    let c=packet(m,m.moves.len()-1);
    let g=m.group as usize;
    assert_eq!(groups[g].apply(&c,m.terms[g]).status,Status::Processed);
}
fn image(a:&Replica)->Image {std::array::from_fn(|g|a[g].image(9))}
fn restored(data:&Image)->Replica {std::array::from_fn(|g|Book::restore(9,&data[g]).unwrap())}

#[test]
fn canonical_committed_interleavings_refine_exclusive_ownership() {
    let d=Domain::parse(b"3\nt\nn\nf\n").unwrap();
    let home=d.home(KEY).unwrap();
    let mut initial:Replica=std::array::from_fn(|g|Book::new(d.clone(),g as u8).unwrap());
    let r=initial[home as usize].apply(&deliver(home,1,1,1),1);
    assert_eq!((r.status,r.state),(Status::Processed,2));
    let mut queue=VecDeque::from([(Model{group:home,pending:false,seq:1,
        moves:vec![],terms:[1;3]},initial)]);
    let mut seen=BTreeMap::<Model,Image>::new();
    let (mut edges,mut denied,mut delayed,mut progress,mut gaps)=(0,0,0,0,0);
    while let Some((m,a))=queue.pop_front() {
        let bytes=image(&a);
        if let Some(prior)=seen.get(&m) {
            assert_eq!(prior,&bytes,"path-dependent durable state at {m:?}");
            continue;
        }
        // Simultaneous loss of all volatile data also covers a cold
        // restart of any subset because each restore is local and pure.
        let a=restored(&bytes);
        assert_eq!(image(&a),bytes);
        seen.insert(m.clone(),bytes);
        let generation=1+m.moves.len() as u64;
        let owner=m.group as usize;
        let mut active=0;
        for g in 0..3 {
            let term=m.terms[g];
            let obs=a[g].inspect(KEY,term);
            if obs.status==Status::Active {
                active+=1;
                assert_eq!((g,obs.generation,obs.sequence,obs.state),
                    (owner,generation,m.seq,fold(m.seq)));
            }
            // A stale actor or a superseded incarnation cannot commit
            // a fresh delivery or freeze the new owner.
            for epoch in 1..=generation+1 {
                for election in 1..=term {
                    if !m.pending && g==owner && epoch==generation && election==term {continue;}
                    let old=deliver(g as u8,election,epoch,m.seq+1);
                    let freeze=Call{op:Op::Freeze,other:((g+1)%3) as u8,sequence:0,value:0,..old.clone()};
                    for c in [old,freeze] {
                        let mut x=a[g].clone();
                        assert_ne!(x.apply(&c,term).status,Status::Processed);
                        assert_eq!(x.image(9),a[g].image(9));
                        denied+=1;
                    }
                }
            }
            if term==1 {
                let mut next=m.clone();
                next.terms[g]+=1;
                queue.push_back((next,a.clone()));
                edges+=1;
            }
        }
        assert_eq!(active,usize::from(!m.pending));
        // Arbitrary delayed copies of all previously authorized exports.
        for i in 0..m.moves.len() {
            let c=packet(&m,i);
            let g=c.group as usize;
            let mut next=a.clone();
            let r=next[g].apply(&c,m.terms[g]);
            if m.pending && i+1==m.moves.len() {
                assert_eq!(r.status,Status::Processed);
                queue.push_back((Model{pending:false,..m.clone()},next));
                edges+=1;
            } else {
                assert_eq!(image(&next),image(&a));
                if r.status==Status::Processed {
                    assert_eq!((g,c.generation,c.sequence),(owner,generation,m.seq));
                    assert!(!m.pending);
                }
                delayed+=1;
            }
        }
        // Construct a progress witness from every reachable state once
        // communication resumes, elections and moves cease and capacity
        // and both quorums are available. Rank is 2 in a gap, 1 otherwise.
        let mut healed=a.clone();
        if m.pending {
            gaps+=1;
            let export=packet(&m,m.moves.len()-1);
            assert_eq!(a[export.other as usize].exports(1),vec![export]);
            accept_scheduled(&mut healed,&m);
        }
        let term=m.terms[owner];
        let command=deliver(m.group,term,generation,m.seq+1);
        let receipt=healed[owner].apply(&command,term);
        assert_eq!((receipt.status,receipt.sequence,receipt.state),
            (Status::Processed,m.seq+1,fold(m.seq+1)));
        progress+=1;
        if m.pending {continue;}
        if m.seq<LAST {
            queue.push_back((Model{seq:m.seq+1,..m.clone()},healed));
            edges+=1;
        }
        let duplicate=deliver(m.group,term,generation,m.seq);
        let mut copy=a[owner].clone();
        assert_eq!(copy.apply(&duplicate,term).status,Status::Processed);
        if m.seq>1 {
            let passed=deliver(m.group,term,generation,m.seq-1);
            assert_eq!(copy.apply(&passed,term).status,Status::Stale);
        }
        let wrong=Call{value:99,..duplicate.clone()};
        assert_eq!(copy.apply(&wrong,term).status,Status::Rejected);
        assert_eq!(copy.image(9),a[owner].image(9));
        if m.moves.len()<MOVES {
            for other in 0..3 {
                if other==m.group {continue;}
                let freeze=Call{op:Op::Freeze,other,sequence:0,value:0,..duplicate.clone()};
                let mut next=a.clone();
                let result=next[owner].apply(&freeze,term);
                assert_eq!((result.status,result.generation),(Status::Processed,generation+1));
                let mut dest=m.clone();
                dest.moves.push((m.group,other,m.seq));
                dest.pending=true;
                dest.group=other;
                queue.push_back((dest,next));
                edges+=1;
            }
        }
    }
    // For k moves, 2^k destinations, 8 term vectors and nondecreasing
    // sequence cut points. Count frozen states separately from active ones.
    assert_eq!(seen.len(),8*(3+2*(6+3)+4*(10+6)+8*(15+10)));
    assert_eq!(gaps,8*(2*3+4*6+8*10));
    assert_eq!(progress,seen.len());
    assert!(delayed>0 && denied>0);
    println!("canonical states={} edges={edges} gaps={gaps} denied={denied} delayed={delayed} progress={progress}",seen.len());
}
