//! Host for a single checked scalar guest. No records, text, or I/O imports.
//! Region lifetime is observable. Reentry or missed cleanup fails the test.
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};

static PHASE: AtomicU8 = AtomicU8::new(0);
#[no_mangle]
pub extern "C" fn ores_record_region_begin() -> i64 {
    i64::from(PHASE.compare_exchange(0,1,SeqCst,SeqCst).is_err())
}
#[no_mangle]
pub extern "C" fn ores_record_region_end() -> i64 {
    i64::from(PHASE.compare_exchange(1,2,SeqCst,SeqCst).is_err())
}

extern "C" {
    fn oreslang_nominal_entry_v1(result: *mut i64) -> i32;
}

fn main() {
    let mut result = i64::MIN;
    // SAFETY: the pinned nominal compiler exports the entry with this ABI.
    // Its only output is a single i64 and the pointer lives through the call.
    let status = unsafe { oreslang_nominal_entry_v1(&mut result) };
    assert_eq!(status,0);
    assert_eq!(PHASE.load(SeqCst),2);
    println!("{result}");
}
