use super::{Command, Snapshot};
use crate::{Runtime, state::Wake};
use anyhow::{Context, Result};
use std::{
    env,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command as Process, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, SyncSender, channel, sync_channel},
    },
    thread,
    time::Duration,
};
/// One inspector attached to one host. Only the latest pending frame is stored.
pub struct Inspector {
    latest: Arc<Mutex<Option<Snapshot>>>,
    notify: SyncSender<()>,
    commands: Receiver<Command>,
}
impl Inspector {
    pub fn executable() -> Result<PathBuf> {
        if let Some(bin) = env::var_os("SCRAPS_UI_DEVTOOLS_BIN") {
            return Ok(bin.into());
        }
        let exe = env::current_exe()?;
        let name = if cfg!(windows) {
            "scraps_ui.exe"
        } else {
            "scraps_ui"
        };
        let dir = exe.parent().context("no executable parent")?;
        let mut candidate = dir.join(name);
        if !candidate.is_file() && dir.ends_with("examples") {
            candidate = dir.parent().unwrap().join(name);
        }
        anyhow::ensure!(
            candidate.is_file(),
            "build scraps_ui with cargo build -p scraps_ui_cli or set SCRAPS_UI_DEVTOOLS_BIN"
        );
        Ok(candidate)
    }
    pub fn launch(exe: PathBuf, wake: Wake) -> Result<Self> {
        let mut child = Process::new(&exe)
            .args(["inspector", "--pipe"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .env_remove("SCRAPS_UI_BENCH")
            .env_remove("SCRAPS_UI_INSPECT")
            .env_remove("SCRAPS_UI_DEVTOOLS")
            .env_remove("SCRAPS_UI_DEVTOOLS_LAYOUT_OVERLAY")
            .spawn()
            .with_context(|| format!("starting inspector {}", exe.display()))?;
        let mut output = child.stdin.take().context("inspector input")?;
        let input = child.stdout.take().context("inspector output")?;
        let latest: Arc<Mutex<Option<Snapshot>>> = Arc::default();
        let slot = latest.clone();
        let (notify, rx) = sync_channel(1);
        thread::Builder::new()
            .name("scraps_ui-inspector-send".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    let Some(frame) = slot.lock().unwrap().take() else {
                        continue;
                    };
                    let Ok(mut line) = serde_json::to_vec(&frame) else {
                        continue;
                    };
                    line.push(b'\n');
                    if output.write_all(&line).is_err() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(40));
                }
            })?;
        let (tx, commands) = channel();
        thread::Builder::new()
            .name("scraps_ui-inspector-receive".into())
            .spawn(move || {
                for line in BufReader::new(input).lines().map_while(Result::ok) {
                    if let Ok(cmd) = serde_json::from_str::<Command>(&line) {
                        if tx.send(cmd).is_err() {
                            break;
                        }
                        wake();
                    }
                }
                let _ = tx.send(Command::Close);
                wake();
                let _ = child.wait();
            })?;
        Ok(Self {
            latest,
            notify,
            commands,
        })
    }
    /// Non-blocking, including when the inspector is minimized.
    pub fn publish(&self, snapshot: Snapshot) {
        *self.latest.lock().unwrap() = Some(snapshot);
        let _ = self.notify.try_send(());
    }
    /// Process pending commands on the UI thread. Returns false on disconnect.
    pub fn poll(&self, rt: &mut Runtime) -> bool {
        while let Ok(cmd) = self.commands.try_recv() {
            let close = matches!(cmd, Command::Close);
            rt.inspect_command(cmd);
            if close {
                return false;
            }
        }
        true
    }
}
