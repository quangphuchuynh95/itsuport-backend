use time::macros::datetime;

use super::*;
use crate::clock::FakeClock;

fn limiter(enabled: bool) -> (Arc<FakeClock>, RateLimiter) {
    let clock = Arc::new(FakeClock::new(Timestamp::new(datetime!(2026-12-24 04:00 UTC))));
    let config = RateLimitConfig {
        enabled,
        login: Limit {
            max: 2,
            window_secs: 60,
        },
        ..RateLimitConfig::default()
    };
    (clock.clone(), RateLimiter::new(config, clock))
}

#[test]
fn a_full_window_refuses_until_it_ends() {
    let (clock, limiter) = limiter(true);
    assert!(limiter.check(Bucket::Login, "a").is_ok());
    assert!(limiter.check(Bucket::Login, "a").is_ok());
    assert!(limiter.check(Bucket::Login, "a").is_err());
    assert!(limiter.check(Bucket::Login, "b").is_ok(), "others are not affected");
    clock.advance(Duration::seconds(60));
    assert!(limiter.check(Bucket::Login, "a").is_ok());
}

#[test]
fn a_disabled_limiter_allows_everything() {
    let (_, limiter) = limiter(false);
    for _ in 0..5 {
        assert!(limiter.check(Bucket::Login, "a").is_ok());
    }
}
