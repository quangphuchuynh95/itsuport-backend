//! Retry delays: exponential, capped, with jitter.

use time::Duration;

/// The largest jitter, in percent of the delay.
pub const MAX_JITTER_PERCENT: i64 = 20;

/// The delay after the `attempt`-th failed run (1-based): `min(base × 2^(attempt−1), max)`, changed by
/// `jitter_percent`, which is clamped to ±[`MAX_JITTER_PERCENT`].
#[must_use]
pub fn delay(base_secs: u32, max_secs: u32, attempt: u32, jitter_percent: i64) -> Duration {
    let factor = 1_i64 << attempt.saturating_sub(1).min(30);
    let secs = i64::from(base_secs).saturating_mul(factor).min(max_secs.into());
    let percent = 100 + jitter_percent.clamp(-MAX_JITTER_PERCENT, MAX_JITTER_PERCENT);
    Duration::milliseconds(secs * 10 * percent)
}

#[cfg(test)]
mod tests;
