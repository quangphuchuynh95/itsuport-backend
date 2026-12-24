use time::Duration;
use time::macros::datetime;

use super::*;

#[test]
fn text_has_a_fixed_width_and_round_trips() {
    let whole = Timestamp::new(datetime!(2026-12-24 04:00:00 UTC));
    assert_eq!(whole.to_string(), "2026-12-24T04:00:00.000Z");
    let precise = Timestamp::new(datetime!(2026-12-24 11:00:00.123456 +7));
    assert_eq!(precise.to_string(), "2026-12-24T04:00:00.123Z");
    assert_eq!(Timestamp::parse(&precise.to_string()), Some(precise));
    assert_eq!(Timestamp::parse("2026-12-24"), None);
}

#[test]
fn the_fake_clock_moves_only_when_told() {
    let start = Timestamp::new(datetime!(2026-12-24 04:00:00 UTC));
    let clock = FakeClock::new(start);
    clock.advance(Duration::minutes(5));
    assert_eq!(clock.now().since(start), Duration::minutes(5));
}
