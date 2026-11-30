use parking_lot::{Condvar, Mutex};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

struct DebounceState<S> {
    dirty: bool,
    stopped: bool,
    first_event: Option<Instant>,
    last_event: Option<Instant>,
    payload: S,
}

impl<S: Default> Default for DebounceState<S> {
    fn default() -> Self {
        Self {
            dirty: false,
            stopped: false,
            first_event: None,
            last_event: None,
            payload: S::default(),
        }
    }
}

/// Trailing-edge debouncer with a bounded `max_wait` cap running on a dedicated thread.
///
/// Events arriving within `quiet` extend the deadline up to `first_event + max_wait`,
/// preventing both dropped trailing writes (unlike leading-edge throttling) and indefinite
/// starvation during sustained bursts. Payloads accumulated across the burst are passed
/// atomically to `on_fire`.
pub struct TrailingDebouncer<S: Default + Send + 'static = ()> {
    state: Arc<(Mutex<DebounceState<S>>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl<S: Default + Send + 'static> TrailingDebouncer<S> {
    pub fn new<F>(thread_name: impl Into<String>, quiet: Duration, max_wait: Duration, on_fire: F) -> Self
    where
        F: Fn(S) + Send + Sync + 'static,
    {
        let max_wait = max_wait.max(quiet);
        let state = Arc::new((Mutex::new(DebounceState::<S>::default()), Condvar::new()));
        let worker_state = Arc::clone(&state);
        let worker = std::thread::Builder::new()
            .name(thread_name.into())
            .spawn(move || {
                let (lock, cvar) = &*worker_state;
                loop {
                    let mut guard = lock.lock();
                    while !guard.dirty && !guard.stopped {
                        cvar.wait(&mut guard);
                    }
                    if guard.stopped {
                        break;
                    }
                    let now = Instant::now();
                    let quiet_deadline = guard.last_event.unwrap_or(now) + quiet;
                    let max_deadline = guard.first_event.unwrap_or(now) + max_wait;
                    let deadline = quiet_deadline.min(max_deadline);

                    if now < deadline {
                        cvar.wait_until(&mut guard, deadline);
                        continue;
                    }

                    guard.dirty = false;
                    guard.first_event = None;
                    guard.last_event = None;
                    let payload = std::mem::take(&mut guard.payload);
                    drop(guard);

                    on_fire(payload);
                }
            })
            .ok();

        Self { state, worker }
    }

    pub fn trigger_with<U>(&self, update: U)
    where
        U: FnOnce(&mut S),
    {
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock();
        if guard.stopped {
            return;
        }
        let now = Instant::now();
        if !guard.dirty {
            guard.first_event = Some(now);
        }
        guard.dirty = true;
        guard.last_event = Some(now);
        update(&mut guard.payload);
        cvar.notify_one();
    }
}

impl TrailingDebouncer<()> {
    pub fn trigger(&self) {
        self.trigger_with(|_| {});
    }
}

impl<S: Default + Send + 'static> Drop for TrailingDebouncer<S> {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.state;
        {
            let mut guard = lock.lock();
            guard.stopped = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

/// Async trailing-edge wait with a bounded `max_wait` cap after an initial `notify` wakeup.
///
/// Callers await the initial `notify.notified().await`, then invoke this function so repeated
/// notifications coalesce within `quiet` while guaranteeing flush no later than `max_wait`.
pub async fn wait_debounced_after_trigger(
    notify: &tokio::sync::Notify,
    quiet: Duration,
    max_wait: Duration,
) {
    let start = tokio::time::Instant::now();
    let max_deadline = start + max_wait.max(quiet);
    let mut quiet_deadline = start + quiet;

    loop {
        let now = tokio::time::Instant::now();
        if now >= max_deadline {
            break;
        }
        let deadline = quiet_deadline.min(max_deadline);
        tokio::select! {
            biased;
            _ = tokio::time::sleep_until(deadline) => break,
            _ = notify.notified() => {
                let now = tokio::time::Instant::now();
                if now >= max_deadline {
                    break;
                }
                quiet_deadline = now + quiet;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    #[test]
    fn trailing_debouncer_accumulates_payload_across_burst() {
        let fires = Arc::new(AtomicUsize::new(0));
        let saw_synced = Arc::new(AtomicBool::new(false));
        let f_cb = Arc::clone(&fires);
        let s_cb = Arc::clone(&saw_synced);

        let debouncer = TrailingDebouncer::<bool>::new(
            "test-config-debounce",
            Duration::from_millis(80),
            Duration::from_millis(400),
            move |affects_synced| {
                f_cb.fetch_add(1, Ordering::SeqCst);
                if affects_synced {
                    s_cb.store(true, Ordering::SeqCst);
                }
            },
        );

        // Local-only write first, followed quickly by a synced file write within quiet window
        debouncer.trigger_with(|acc| *acc |= false);
        std::thread::sleep(Duration::from_millis(30));
        debouncer.trigger_with(|acc| *acc |= true);

        std::thread::sleep(Duration::from_millis(160));
        assert_eq!(fires.load(Ordering::SeqCst), 1);
        assert!(
            saw_synced.load(Ordering::SeqCst),
            "synced flag must be OR-accumulated across events in the debounce burst"
        );
    }

    #[test]
    fn trailing_debouncer_respects_max_wait_under_continuous_burst() {
        let fires = Arc::new(AtomicUsize::new(0));
        let f_cb = Arc::clone(&fires);
        let debouncer = TrailingDebouncer::<()>::new(
            "test-max-wait",
            Duration::from_millis(120),
            Duration::from_millis(220),
            move |_| {
                f_cb.fetch_add(1, Ordering::SeqCst);
            },
        );

        for _ in 0..8 {
            debouncer.trigger();
            std::thread::sleep(Duration::from_millis(40));
        }

        assert!(
            fires.load(Ordering::SeqCst) >= 1,
            "continuous triggers must flush at max_wait instead of starving"
        );
    }

    #[tokio::test]
    async fn async_wait_debounced_flushes_at_max_wait_under_continuous_notifications() {
        let notify = Arc::new(tokio::sync::Notify::new());
        let sender = Arc::clone(&notify);

        let producer = tokio::spawn(async move {
            for _ in 0..12 {
                tokio::time::sleep(Duration::from_millis(35)).await;
                sender.notify_one();
            }
        });

        let start = tokio::time::Instant::now();
        wait_debounced_after_trigger(
            &notify,
            Duration::from_millis(120),
            Duration::from_millis(220),
        )
        .await;
        let elapsed = start.elapsed();

        producer.abort();
        assert!(
            elapsed >= Duration::from_millis(200) && elapsed < Duration::from_millis(380),
            "expected flush near max_wait (~220ms), got {:?}",
            elapsed
        );
    }

    #[tokio::test]
    async fn async_wait_debounced_waits_for_quiet_period() {
        let notify = Arc::new(tokio::sync::Notify::new());
        let sender = Arc::clone(&notify);

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(40)).await;
            sender.notify_one();
        });

        let start = tokio::time::Instant::now();
        wait_debounced_after_trigger(
            &notify,
            Duration::from_millis(90),
            Duration::from_millis(500),
        )
        .await;
        let elapsed = start.elapsed();

        assert!(
            elapsed >= Duration::from_millis(120) && elapsed < Duration::from_millis(300),
            "expected quiet flush after second notification (~130ms), got {:?}",
            elapsed
        );
    }
}
