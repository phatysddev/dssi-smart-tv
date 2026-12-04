use std::io;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::sync::{mpsc, Mutex, OnceLock};
    use std::thread;

    struct SpawnRequest {
        cmd: Command,
        reply: mpsc::SyncSender<io::Result<Child>>,
    }

    // `mpsc::Sender` is `Send` but `!Sync`, so wrap it in `Mutex` inside `OnceLock`.
    static LINUX_SPAWNER: OnceLock<Result<Mutex<mpsc::Sender<SpawnRequest>>, String>> =
        OnceLock::new();

    fn linux_spawner() -> io::Result<&'static Mutex<mpsc::Sender<SpawnRequest>>> {
        let state = LINUX_SPAWNER.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<SpawnRequest>();
            thread::Builder::new()
                .name("dssi-proc-spawner".to_string())
                .spawn(move || {
                    let parent_pid = unsafe { libc::getpid() };
                    let spawner_tid = unsafe { libc::syscall(libc::SYS_gettid) as libc::pid_t };

                    while let Ok(SpawnRequest { mut cmd, reply }) = rx.recv() {
                        // Isolate child in its own process group so fallback SIGKILL (-pgid)
                        // cleans up helper subprocesses without touching the launcher.
                        cmd.process_group(0);

                        // Ask the Linux kernel to send SIGTERM if the spawner parent dies
                        // unexpectedly (NFR-3). Because `PR_SET_PDEATHSIG` binds to the
                        // calling OS thread (`TID`), spawning from this process-lifetime
                        // thread prevents ephemeral Tokio blocking threads from killing
                        // Chrome or uvicorn after idle keep-alive expiry.
                        unsafe {
                            cmd.pre_exec(move || {
                                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                                    return Err(io::Error::last_os_error());
                                }
                                if libc::getppid() != parent_pid {
                                    libc::_exit(1);
                                }
                                let sig: libc::c_int = 0;
                                if libc::syscall(libc::SYS_tgkill, parent_pid, spawner_tid, sig)
                                    != 0
                                    && io::Error::last_os_error().raw_os_error()
                                        == Some(libc::ESRCH)
                                {
                                    libc::_exit(1);
                                }
                                Ok(())
                            });
                        }

                        let result = cmd.spawn();
                        let _ = reply.send(result);
                    }
                })
                .map(|_| Mutex::new(tx))
                .map_err(|err| format!("failed to start dssi-proc-spawner thread: {err}"))
        });

        match state {
            Ok(sender) => Ok(sender),
            Err(msg) => Err(io::Error::other(msg.clone())),
        }
    }

    pub fn spawn_child(cmd: Command) -> io::Result<Child> {
        let sender = linux_spawner()?;
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        {
            let guard = sender.lock().unwrap_or_else(|p| p.into_inner());
            guard
                .send(SpawnRequest {
                    cmd,
                    reply: reply_tx,
                })
                .map_err(|_| io::Error::other("dssi-proc-spawner channel closed"))?;
        }
        reply_rx
            .recv()
            .map_err(|_| io::Error::other("dssi-proc-spawner failed to deliver spawn result"))?
    }
}

/// Spawns a managed child process with process-group isolation (`process_group(0)` on Unix)
/// and, on Linux, `PR_SET_PDEATHSIG(SIGTERM)` bound to a dedicated process-lifetime OS thread.
///
/// Routing Linux spawns through a single long-lived OS thread prevents kernel `SIGTERM`
/// delivery when short-lived caller threads (such as Tokio `spawn_blocking` workers) exit.
pub fn spawn_managed_child(mut cmd: Command) -> io::Result<Child> {
    #[cfg(target_os = "linux")]
    {
        let _ = &mut cmd;
        linux::spawn_child(cmd)
    }

    #[cfg(all(unix, not(target_os = "linux")))]
    {
        cmd.process_group(0);
        cmd.spawn()
    }

    #[cfg(not(unix))]
    {
        cmd.spawn()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;
    #[cfg(target_os = "linux")]
    use std::{fs, thread, time::Duration};

    #[cfg(target_os = "linux")]
    fn read_proc_ppid(pid: u32) -> Option<u32> {
        let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("PPid:") {
                return rest.trim().parse::<u32>().ok();
            }
        }
        None
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn child_survives_after_short_lived_caller_thread_exits() {
        let caller = thread::spawn(|| {
            let mut cmd = Command::new("/bin/sleep");
            cmd.arg("30")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            spawn_managed_child(cmd)
        });

        let mut child = caller.join().unwrap().unwrap();
        let pid = child.id();

        // Give the kernel time to deliver any spurious PDEATHSIG if the child were
        // mistakenly bound to the short-lived caller thread instead of dssi-proc-spawner.
        thread::sleep(Duration::from_millis(300));

        assert!(
            matches!(child.try_wait(), Ok(None)),
            "child process was killed after caller thread exited"
        );
        let pgid = unsafe { libc::getpgid(pid as libc::pid_t) };
        assert_eq!(pgid, pid as libc::pid_t);
        assert_eq!(read_proc_ppid(pid), Some(std::process::id()));

        let _ = child.kill();
        let _ = child.wait();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn spawner_handles_concurrent_short_lived_threads_and_spawn_errors() {
        let handles: Vec<_> = (0..4)
            .map(|_| {
                thread::spawn(|| {
                    let mut cmd = Command::new("/bin/sleep");
                    cmd.arg("30")
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null());
                    spawn_managed_child(cmd)
                })
            })
            .collect();

        let mut children: Vec<Child> = handles
            .into_iter()
            .map(|h| h.join().unwrap().unwrap())
            .collect();

        thread::sleep(Duration::from_millis(200));

        for child in &mut children {
            assert!(
                matches!(child.try_wait(), Ok(None)),
                "concurrent child exited unexpectedly"
            );
        }

        for child in &mut children {
            let _ = child.kill();
            let _ = child.wait();
        }

        let mut bad_cmd = Command::new("/nonexistent/dssi-missing-binary-for-test");
        bad_cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        assert!(spawn_managed_child(bad_cmd).is_err());

        let mut ok_cmd = Command::new("/bin/true");
        ok_cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut ok_child = spawn_managed_child(ok_cmd).unwrap();
        let status = ok_child.wait().unwrap();
        assert!(status.success());
    }

    #[cfg(unix)]
    #[test]
    fn spawn_managed_child_isolates_process_group() {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("30")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = spawn_managed_child(cmd).unwrap();
        let pid = child.id() as libc::pid_t;
        let pgid = unsafe { libc::getpgid(pid) };
        assert_eq!(pgid, pid);

        let _ = child.kill();
        let _ = child.wait();
    }
}
