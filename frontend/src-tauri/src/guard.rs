//! Nothing of a meeting should outlive the app: no crash dump with its memory, and no answering
//! engine left running with a transcript in it.

/// Call first thing. A crash dump would hold transcripts and the database key.
pub fn no_crash_dumps() {
    #[cfg(unix)]
    // SAFETY: plain calls with a valid pointer.
    unsafe {
        let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        libc::setrlimit(libc::RLIMIT_CORE, &none);
        #[cfg(target_os = "linux")]
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
    }
    #[cfg(windows)]
    // SAFETY: a plain call. Error reports are sent without the app's memory.
    unsafe {
        use windows_sys::Win32::System::ErrorReporting::{WerSetFlags, WER_FAULT_REPORTING_FLAG_NOHEAP};
        WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP);
    }
}

#[cfg(target_os = "linux")]
fn die_with_app(command: &mut tokio::process::Command) {
    let app = std::process::id();
    // SAFETY: only calls that are allowed between fork and exec.
    unsafe {
        command.pre_exec(move || {
            // Linux watches the thread that started it, so `spawn` below uses one that never ends.
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            if libc::getppid() as u32 != app {
                return Err(std::io::Error::other("the app has stopped"));
            }
            Ok(())
        });
    }
}

#[cfg(windows)]
fn die_with_app(child: &tokio::process::Child) {
    use std::sync::LazyLock;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    // Windows closes this handle when the app ends for any reason, and that ends the engine.
    static JOB: LazyLock<isize> = LazyLock::new(|| {
        // SAFETY: the struct is plain data and its size is passed along.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits as *const _ as _, std::mem::size_of_val(&limits) as u32);
            job as isize
        }
    });
    let Some(process) = child.raw_handle() else { return };
    // SAFETY: both handles are open.
    if unsafe { AssignProcessToJobObject(*JOB as _, process as _) } == 0 {
        log::warn!("The answering engine is not tied to the app: {}", std::io::Error::last_os_error());
    }
}

/// macOS has no such link, so a small shell waits for the app to end.
#[cfg(target_os = "macos")]
fn die_with_app(child: &tokio::process::Child) {
    let Some(engine) = child.id() else { return };
    let script = "while kill -0 \"$1\" 2>/dev/null && kill -0 \"$2\" 2>/dev/null; do sleep 2; done; kill -0 \"$1\" 2>/dev/null || kill -9 \"$2\" 2>/dev/null";
    let started = std::process::Command::new("/bin/sh")
        .args(["-c", script, "sh", &std::process::id().to_string(), &engine.to_string()])
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .spawn();
    match started {
        // Waiting for it keeps it from staying in the process list.
        Ok(mut watcher) => drop(std::thread::spawn(move || watcher.wait())),
        Err(e) => log::warn!("The answering engine is not tied to the app: {e}"),
    }
}

/// Start the engine so that it ends with the app, also when the app crashes.
pub async fn spawn(mut command: tokio::process::Command) -> std::io::Result<tokio::process::Child> {
    #[cfg(target_os = "linux")]
    {
        use std::sync::{mpsc, LazyLock, Mutex};
        type Job = (tokio::process::Command, tokio::runtime::Handle, tokio::sync::oneshot::Sender<std::io::Result<tokio::process::Child>>);
        static STARTER: LazyLock<Mutex<mpsc::Sender<Job>>> = LazyLock::new(|| {
            let (send, jobs) = mpsc::channel::<Job>();
            std::thread::spawn(move || {
                for (mut command, runtime, reply) in jobs {
                    let _inside = runtime.enter();
                    let _ = reply.send(command.spawn());
                }
            });
            Mutex::new(send)
        });
        die_with_app(&mut command);
        let (reply, started) = tokio::sync::oneshot::channel();
        let job = (command, tokio::runtime::Handle::current(), reply);
        let sent = STARTER.lock().unwrap_or_else(|e| e.into_inner()).send(job);
        sent.map_err(|_| std::io::Error::other("the starter stopped"))?;
        started.await.map_err(|_| std::io::Error::other("the starter stopped"))?
    }
    #[cfg(not(target_os = "linux"))]
    {
        let child = command.spawn()?;
        die_with_app(&child);
        Ok(child)
    }
}

#[cfg(test)]
mod tests {
    fn alive(id: &str) -> bool {
        let list = if cfg!(windows) {
            std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {id}"), "/NH"]).output()
        } else {
            std::process::Command::new("ps").args(["-o", "stat=", "-p", id]).output()
        };
        let text = String::from_utf8_lossy(&list.unwrap().stdout).into_owned();
        if cfg!(windows) { text.contains(id) } else { !text.trim().is_empty() && !text.trim().starts_with('Z') }
    }

    /// Starts this test again as another process, which starts an "engine" and then crashes.
    #[tokio::test]
    async fn the_engine_ends_when_the_app_crashes() {
        const INSIDE: &str = "ENGINE_TEST_FILE";
        if let Some(file) = std::env::var_os(INSIDE) {
            let mut engine = tokio::process::Command::new(if cfg!(windows) { "ping" } else { "sleep" });
            if cfg!(windows) { engine.args(["-n", "90", "127.0.0.1"]); } else { engine.arg("90"); }
            engine.stdout(std::process::Stdio::null());
            let child = super::spawn(engine).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let id = child.id().unwrap().to_string();
            assert!(alive(&id));
            std::fs::write(file, id).unwrap();
            std::process::abort();
        }
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("id");
        let app = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "guard::tests::the_engine_ends_when_the_app_crashes"])
            .env(INSIDE, &file)
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
            .status().await.unwrap();
        assert!(!app.success());
        let id = std::fs::read_to_string(&file).unwrap();
        for _ in 0..50 {
            if !alive(&id) { return; }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        panic!("the engine was left running");
    }
}
