use rstest::rstest;

use super::*;

#[rstest]
#[case::first(1, 0, 3_000)]
#[case::doubles(3, 0, 12_000)]
#[case::capped(20, 0, 60_000)]
#[case::huge_attempt(u32::MAX, 0, 60_000)]
#[case::jitter(1, -20, 2_400)]
#[case::jitter_is_clamped(1, 500, 3_600)]
fn delays(#[case] attempt: u32, #[case] jitter: i64, #[case] millis: i64) {
    assert_eq!(delay(3, 60, attempt, jitter), Duration::milliseconds(millis));
}
