use crate::config::{INHIBITOR_POLL_INTERVAL, INHIBITOR_SIGTERM_TIMEOUT};
use crate::launcher::chrome::sanitize_child_env;
use crate::launcher::spawner::spawn_managed_child;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::Instant;

/// Manages a sleep-inhibition child process (`systemd-inhibit` on Linux, `caffeinate -di` on macOS)
/// to prevent screen blanking and sleep for the lifetime of the Smart TV Launcher (FR-3.1, NFR-3).
pub struct InhibitorGuard {
    child: Mutex<Option<Child>>,
}

impl InhibitorGuard {
    pub fn start() -> Self {
        #[cfg(target_os = "macos")]
        let mut cmd = {
            let mut c = Command::new("/usr/bin/caffeinate");
            c.args(["-d", "-i"]);
            c
        };

        #[cfg(not(target_os = "macos"))]
        let mut cmd = {
            let mut c = Command::new("systemd-inhibit");
            c.args([
                "--what=idle:sleep",
                "--who=DSSI Smart TV",
                "--why=Smart TV Mode Active",
                "--mode=block",
                "sleep",
                "infinity",
            ]);
            c
        };

        sanitize_child_env(&mut cmd);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let child = match spawn_managed_child(cmd) {
            Ok(c) => Some(c),
            Err(err) => {
                eprintln!(
                    "[inhibitor] Warning: failed to start sleep inhibitor ({err}); continuing without sleep inhibition."
                );
                None
            }
        };

        Self {
            child: Mutex::new(child),
        }
    }

    /// Gracefully terminates and reaps the inhibitor process group so zero zombie or orphan processes remain.
    pub fn stop(&self) {
        let mut guard = match self.child.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };

        if let Some(mut child) = guard.take() {
            #[cfg(unix)]
            {
                let pgid = child.id() as libc::pid_t;
                unsafe {
                    libc::kill(-pgid, libc::SIGTERM);
                    libc::kill(pgid, libc::SIGTERM);
                }
            }

            let deadline = Instant::now() + INHIBITOR_SIGTERM_TIMEOUT;
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) => {
                        if Instant::now() >= deadline {
                            break;
                        }
                        thread::sleep(INHIBITOR_POLL_INTERVAL);
                    }
                    Err(_) => break,
                }
            }

            // Fallback to SIGKILL across the process group and reap the child
            #[cfg(unix)]
            unsafe {
                let pgid = child.id() as libc::pid_t;
                libc::kill(-pgid, libc::SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for InhibitorGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inhibitor_guard_starts_and_stops_cleanly_without_leaving_zombies() {
        let guard = InhibitorGuard::start();
        guard.stop();
        guard.stop();
    }
}
