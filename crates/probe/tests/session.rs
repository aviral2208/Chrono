//! Desktop notification decoding at the platform boundary.
#![cfg(windows)]
use screentime_probe::session::{decode, Event::*};
#[test]
fn lock_and_suspend_are_distinct() {
    assert_eq!(decode(0x02b1, 7), Some(Locked(true)));
    assert_eq!(decode(0x02b1, 8), Some(Locked(false)));
    assert_eq!(decode(0x02b1, 4), Some(Disconnected(true)));
    assert_eq!(decode(0x02b1, 3), Some(Disconnected(false)));
    assert_eq!(decode(0x218, 4), Some(Sleep(true)));
    assert_eq!(decode(0x218, 18), Some(Sleep(false)));
    assert_eq!(decode(0x218, 10), None);
}
