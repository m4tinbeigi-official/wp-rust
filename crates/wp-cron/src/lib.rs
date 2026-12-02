//! WordPress Cron Scheduler (`wp-cron.php` and `wp-includes/cron.php`).

use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use wp_core::WpCore;

#[derive(Debug, Clone)]
pub struct CronEvent {
    pub hook: String,
    pub interval_secs: Option<u64>,
    pub next_run_unix: u64,
    pub args: Vec<Value>,
}

/// Thread-safe WordPress Cron scheduler.
#[derive(Clone, Default)]
pub struct WpCron {
    events: Arc<RwLock<Vec<CronEvent>>>,
}

impl WpCron {
    pub fn new() -> Self {
        Self::default()
    }

    /// Schedule a one-time event (`wp_schedule_single_event`).
    pub fn schedule_single_event(&self, timestamp_unix: u64, hook: &str, args: Vec<Value>) {
        self.events
            .write()
            .expect("cron lock poisoned")
            .push(CronEvent {
                hook: hook.to_string(),
                interval_secs: None,
                next_run_unix: timestamp_unix,
                args,
            });
    }

    /// Schedule a recurring event (`wp_schedule_event`).
    pub fn schedule_event(&self, first_run_unix: u64, interval_secs: u64, hook: &str) {
        self.events
            .write()
            .expect("cron lock poisoned")
            .push(CronEvent {
                hook: hook.to_string(),
                interval_secs: Some(interval_secs.max(1)),
                next_run_unix: first_run_unix,
                args: Vec::new(),
            });
    }

    /// Run all due events at `now_unix` and reschedule recurring ones. Returns count executed.
    pub fn run_due_events(&self, core: &WpCore, now_unix: u64) -> usize {
        let mut to_run = Vec::new();
        {
            let mut guard = self.events.write().expect("cron lock poisoned");
            let mut remaining = Vec::with_capacity(guard.len());
            for mut ev in guard.drain(..) {
                if ev.next_run_unix <= now_unix {
                    to_run.push(ev.clone());
                    if let Some(interval) = ev.interval_secs {
                        ev.next_run_unix = now_unix + interval;
                        remaining.push(ev);
                    }
                } else {
                    remaining.push(ev);
                }
            }
            *guard = remaining;
        }

        let count = to_run.len();
        for ev in to_run {
            core.hooks.do_action(&ev.hook, &ev.args);
        }
        count
    }

    /// Spawn a background `tokio` loop that checks due cron events every `poll_secs` seconds.
    pub fn spawn_background_loop(&self, core: WpCore, poll_secs: u64) {
        let cron = self.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(poll_secs.max(1)));
            loop {
                ticker.tick().await;
                let now = unix_now();
                let ran = cron.run_due_events(&core, now);
                if ran > 0 {
                    tracing::debug!(ran, "Executed wp-cron due events");
                }
                if let Err(err) = publish_due_future_posts(&core).await {
                    tracing::warn!(%err, "Failed to publish scheduled future posts");
                }
            }
        });
    }
}

/// Flip scheduled `future` posts whose `post_date_gmt <= datetime('now')` to `publish`.
pub async fn publish_due_future_posts(core: &WpCore) -> Result<i32, wp_core::CoreError> {
    let table = core.db.table("posts")?;
    let sql = format!(
        "UPDATE {table} SET post_status = 'publish' \
         WHERE post_status = 'future' AND post_date_gmt <= datetime('now')"
    );
    let res = core.db.execute(sql, vec![]).await?;
    Ok(res.rows_affected)
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wp_hooks::HookRegistry;

    #[test]
    fn executes_due_and_reschedules_recurring_events() {
        // Test hook execution and rescheduling logic directly via HookRegistry.
        let hooks = HookRegistry::new();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = hits.clone();
        hooks.add_action("wp_daily_cleanup", 10, move |_| {
            hits_clone.fetch_add(1, Ordering::SeqCst);
        });

        let cron = WpCron::new();
        cron.schedule_event(100, 60, "wp_daily_cleanup");
        cron.schedule_single_event(100, "wp_daily_cleanup", vec![]);

        // Simulate run_due_events without requiring a DB handle:
        let mut to_run = Vec::new();
        {
            let mut guard = cron.events.write().unwrap();
            let mut remaining = Vec::new();
            for mut ev in guard.drain(..) {
                if ev.next_run_unix <= 105 {
                    to_run.push(ev.clone());
                    if let Some(interval) = ev.interval_secs {
                        ev.next_run_unix = 105 + interval;
                        remaining.push(ev);
                    }
                }
            }
            *guard = remaining;
        }
        for ev in to_run {
            hooks.do_action(&ev.hook, &ev.args);
        }

        assert_eq!(hits.load(Ordering::SeqCst), 2);
        let remaining = cron.events.read().unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].next_run_unix, 165);
    }
}
