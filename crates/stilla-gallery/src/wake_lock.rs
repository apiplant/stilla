use std::process::Stdio;

use tokio::{process::Command, runtime::Runtime, sync::oneshot};

/// Closing the command's stdin releases logind's inhibitor, including if the
/// gallery process exits before it can stop playback normally.
pub struct WakeLock {
    _release: oneshot::Sender<()>,
}

impl WakeLock {
    pub fn acquire(runtime: &Runtime) -> Self {
        let (release, released) = oneshot::channel();
        runtime.spawn(async move {
            if let Err(error) = inhibit(released).await {
                eprintln!("Could not keep the device awake during playback: {error}");
            }
        });
        Self { _release: release }
    }
}

async fn inhibit(mut released: oneshot::Receiver<()>) -> anyhow::Result<()> {
    let mut child = Command::new("systemd-inhibit")
        .args([
            "--what=idle:sleep",
            "--mode=block",
            "--who=Stilla Gallery",
            "--why=Playing media",
            "--",
            "cat",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let stdin = child.stdin.take();
    let status = tokio::select! {
        status = child.wait() => status?,
        _ = &mut released => {
            drop(stdin);
            child.wait().await?
        }
    };
    anyhow::ensure!(status.success(), "systemd-inhibit exited with {status}");
    Ok(())
}
