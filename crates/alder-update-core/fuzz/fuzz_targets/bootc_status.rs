//! `bootc status --format=json` from arbitrary bytes: the parser returns, and what it accepts
//! the machine can read.
#![no_main]

use alder_update_core::BootcStatus;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    if let Ok(status) = BootcStatus::parse(bytes) {
        assert!(status.reading().is_some());
    }
});
