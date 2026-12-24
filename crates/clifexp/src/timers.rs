use std::time::{Duration, Instant};

use clifexp_core::event::TICK_INTERVAL;
use clifexp_core::state::AppState;

pub fn next_wake(state: &AppState, last_tick: Instant) -> Option<Instant> {
    [
        state.status.message.as_ref().and_then(|m| m.expires_at),
        state.pending_key.map(|p| p.expires_at),
        state.explorer.preview.deadline,
        state.next_doc_resize(),
        (state.status.active_jobs > 0).then(|| last_tick + TICK_INTERVAL),
    ]
    .into_iter()
    .flatten()
    .min()
}

pub fn wait_for(deadline: Instant, now: Instant) -> Duration {
    deadline.saturating_duration_since(now)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use clifexp_core::state::{FakeClock, PendingKey};

    use super::*;

    fn state_at(now: Instant) -> AppState {
        AppState::with_clock(PathBuf::from("/tmp"), Arc::new(FakeClock::new(now)))
    }

    #[test]
    fn idle_state_needs_no_wake() {
        let now = Instant::now();
        assert_eq!(next_wake(&state_at(now), now), None);
    }

    #[test]
    fn earliest_pending_timer_wins() {
        let now = Instant::now();
        let mut state = state_at(now);
        state.set_info("saved");
        state.pending_key = Some(PendingKey {
            prefix: 'g',
            expires_at: now + Duration::from_millis(900),
        });
        state.explorer.preview.deadline = Some(now + Duration::from_millis(80));
        assert_eq!(next_wake(&state, now), Some(now + Duration::from_millis(80)));
        state.explorer.preview.deadline = None;
        assert_eq!(next_wake(&state, now), Some(now + Duration::from_millis(900)));
        state.pending_key = None;
        assert!(next_wake(&state, now).is_some_and(|d| d > now + Duration::from_secs(1)));
    }

    #[test]
    fn running_jobs_tick_the_spinner_at_the_tick_interval() {
        let now = Instant::now();
        let mut state = state_at(now);
        state.status.active_jobs = 1;
        assert_eq!(next_wake(&state, now), Some(now + TICK_INTERVAL));
    }

    #[test]
    fn wait_for_saturates_at_zero() {
        let now = Instant::now();
        assert_eq!(wait_for(now, now + Duration::from_secs(1)), Duration::ZERO);
        assert_eq!(
            wait_for(now + Duration::from_millis(5), now),
            Duration::from_millis(5)
        );
    }
}
