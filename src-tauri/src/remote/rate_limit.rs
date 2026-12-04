use crate::config::{
    WS_AUTH_MAX_FAILURES, WS_AUTH_TRACKED_IP_CAP, WS_AUTH_WINDOW, WS_CLIENT_COMMAND_WINDOW,
    WS_CLIENT_MAX_COMMANDS_PER_WINDOW, WS_CLIENT_MAX_POINTER_EVENTS_PER_WINDOW,
    WS_CLIENT_POINTER_WINDOW,
};
use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Per-IP sliding-window brute-force rate limiter for failed WebSocket token attempts.
/// Blocks offending IPs with HTTP `429 Too Many Requests` once `max_failures` is reached within `window`.
pub struct AuthRateLimiter {
    max_failures: usize,
    window: Duration,
    entries: Mutex<HashMap<IpAddr, VecDeque<Instant>>>,
}

impl Default for AuthRateLimiter {
    fn default() -> Self {
        Self::new(WS_AUTH_MAX_FAILURES, WS_AUTH_WINDOW)
    }
}

impl AuthRateLimiter {
    pub fn new(max_failures: usize, window: Duration) -> Self {
        Self {
            max_failures: max_failures.max(1),
            window,
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `true` if `ip` has reached or exceeded the allowed failed attempts within the active window.
    pub fn is_blocked(&self, ip: IpAddr) -> bool {
        self.is_blocked_at(ip, Instant::now())
    }

    /// Records a failed authentication attempt for `ip` and returns `true` if `ip` is now rate-limited.
    pub fn record_failure(&self, ip: IpAddr) -> bool {
        self.record_failure_at(ip, Instant::now())
    }

    /// Clears failure history for `ip` after a successful authentication.
    pub fn record_success(&self, ip: IpAddr) {
        let mut map = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        map.remove(&ip);
    }

    fn is_blocked_at(&self, ip: IpAddr, now: Instant) -> bool {
        let mut map = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        let Some(timestamps) = map.get_mut(&ip) else {
            return false;
        };
        prune_deque(timestamps, now, self.window);
        if timestamps.is_empty() {
            map.remove(&ip);
            return false;
        }
        timestamps.len() >= self.max_failures
    }

    fn record_failure_at(&self, ip: IpAddr, now: Instant) -> bool {
        let mut map = self.entries.lock().unwrap_or_else(|p| p.into_inner());

        // Prevent unbounded memory growth if bombarded from many distinct spoofed IPs.
        if map.len() >= WS_AUTH_TRACKED_IP_CAP && !map.contains_key(&ip) {
            map.retain(|_, q| {
                prune_deque(q, now, self.window);
                !q.is_empty()
            });
            if map.len() >= WS_AUTH_TRACKED_IP_CAP {
                map.clear();
            }
        }

        let timestamps = map.entry(ip).or_default();
        prune_deque(timestamps, now, self.window);
        timestamps.push_back(now);
        timestamps.len() >= self.max_failures
    }
}

/// Per-client sliding-window command throttle to protect OS audio/input subprocesses from message floods.
pub struct CommandRateLimiter {
    max_commands: usize,
    window: Duration,
    timestamps: VecDeque<Instant>,
}

impl Default for CommandRateLimiter {
    fn default() -> Self {
        Self::new(WS_CLIENT_MAX_COMMANDS_PER_WINDOW, WS_CLIENT_COMMAND_WINDOW)
    }
}

impl CommandRateLimiter {
    pub fn new(max_commands: usize, window: Duration) -> Self {
        Self {
            max_commands: max_commands.max(1),
            window,
            timestamps: VecDeque::with_capacity(max_commands.min(64)),
        }
    }

    /// Returns `true` if a new command is allowed now; `false` if throttled.
    pub fn allow(&mut self) -> bool {
        self.allow_at(Instant::now())
    }

    fn allow_at(&mut self, now: Instant) -> bool {
        prune_deque(&mut self.timestamps, now, self.window);
        if self.timestamps.len() >= self.max_commands {
            return false;
        }
        self.timestamps.push_back(now);
        true
    }
}

/// Distinguishes discrete key/volume/click commands from high-frequency pointer streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandCategory {
    Discrete,
    Pointer,
}

/// Independent per-client rate limiter buckets so 60Hz trackpad drags never starve or
/// get blocked by the discrete key-press throttle (and vice versa), while still capping floods.
pub struct ClientRateLimiters {
    discrete: CommandRateLimiter,
    pointer: CommandRateLimiter,
}

impl Default for ClientRateLimiters {
    fn default() -> Self {
        Self {
            discrete: CommandRateLimiter::new(
                WS_CLIENT_MAX_COMMANDS_PER_WINDOW,
                WS_CLIENT_COMMAND_WINDOW,
            ),
            pointer: CommandRateLimiter::new(
                WS_CLIENT_MAX_POINTER_EVENTS_PER_WINDOW,
                WS_CLIENT_POINTER_WINDOW,
            ),
        }
    }
}

impl ClientRateLimiters {
    #[cfg(test)]
    pub fn new(
        discrete_max: usize,
        discrete_window: Duration,
        pointer_max: usize,
        pointer_window: Duration,
    ) -> Self {
        Self {
            discrete: CommandRateLimiter::new(discrete_max, discrete_window),
            pointer: CommandRateLimiter::new(pointer_max, pointer_window),
        }
    }

    pub fn allow(&mut self, category: CommandCategory) -> bool {
        match category {
            CommandCategory::Discrete => self.discrete.allow(),
            CommandCategory::Pointer => self.pointer.allow(),
        }
    }

    #[cfg(test)]
    fn allow_at(&mut self, category: CommandCategory, now: Instant) -> bool {
        match category {
            CommandCategory::Discrete => self.discrete.allow_at(now),
            CommandCategory::Pointer => self.pointer.allow_at(now),
        }
    }
}

fn prune_deque(q: &mut VecDeque<Instant>, now: Instant, window: Duration) {
    while let Some(&front) = q.front() {
        if now.saturating_duration_since(front) >= window {
            q.pop_front();
        } else {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn auth_rate_limiter_blocks_after_threshold_and_recovers_after_window() {
        let limiter = AuthRateLimiter::new(5, Duration::from_secs(60));
        let ip = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 99));
        let start = Instant::now();

        for i in 0..4 {
            assert!(!limiter.record_failure_at(ip, start + Duration::from_secs(i)));
            assert!(!limiter.is_blocked_at(ip, start + Duration::from_secs(i)));
        }

        // 5th failure hits the threshold -> blocked
        assert!(limiter.record_failure_at(ip, start + Duration::from_secs(4)));
        assert!(limiter.is_blocked_at(ip, start + Duration::from_secs(10)));

        // After the 60-second window expires, IP is unblocked
        assert!(!limiter.is_blocked_at(ip, start + Duration::from_secs(65)));
    }

    #[test]
    fn auth_rate_limiter_clears_failures_on_success() {
        let limiter = AuthRateLimiter::new(3, Duration::from_secs(60));
        let ip = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5));
        let now = Instant::now();

        limiter.record_failure_at(ip, now);
        limiter.record_failure_at(ip, now);
        limiter.record_success(ip);
        assert!(!limiter.is_blocked_at(ip, now));
        assert!(!limiter.record_failure_at(ip, now));
    }

    #[test]
    fn command_rate_limiter_throttles_excessive_bursts() {
        let mut throttle = CommandRateLimiter::new(3, Duration::from_secs(1));
        let t0 = Instant::now();

        assert!(throttle.allow_at(t0));
        assert!(throttle.allow_at(t0 + Duration::from_millis(50)));
        assert!(throttle.allow_at(t0 + Duration::from_millis(100)));
        // 4th command within 1s must be dropped
        assert!(!throttle.allow_at(t0 + Duration::from_millis(200)));
        // Once window rolls past t0 + 1s, commands are allowed again
        assert!(throttle.allow_at(t0 + Duration::from_millis(1050)));
    }

    #[test]
    fn client_rate_limiters_isolate_pointer_stream_from_discrete_commands() {
        let mut limiters = ClientRateLimiters::new(
            2,
            Duration::from_secs(1),
            60,
            Duration::from_secs(1),
        );
        let t0 = Instant::now();

        // Exhaust discrete bucket (2/sec)
        assert!(limiters.allow_at(CommandCategory::Discrete, t0));
        assert!(limiters.allow_at(CommandCategory::Discrete, t0 + Duration::from_millis(10)));
        assert!(!limiters.allow_at(CommandCategory::Discrete, t0 + Duration::from_millis(20)));

        // Pointer bucket remains completely unaffected and permits 60fps stream
        for i in 0..60 {
            assert!(
                limiters.allow_at(CommandCategory::Pointer, t0 + Duration::from_millis(i * 15)),
                "pointer event {i} should be allowed"
            );
        }
        // 61st pointer event within the 1s window is throttled
        assert!(!limiters.allow_at(CommandCategory::Pointer, t0 + Duration::from_millis(950)));

        // Window expiry resets both buckets
        assert!(limiters.allow_at(CommandCategory::Discrete, t0 + Duration::from_secs(2)));
        assert!(limiters.allow_at(CommandCategory::Pointer, t0 + Duration::from_secs(2)));
    }
}
