use super::*;
use anyhow::{Context, ensure};
use portable_pty::{Child, MasterPty, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    sync::mpsc::{SyncSender, sync_channel},
};
fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols,
        rows,
        pixel_width: 0,
        pixel_height: 0,
    }
}
pub(super) struct Session {
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    sender: SyncSender<Vec<u8>>,
}
impl Session {
    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        self.master.resize(size(cols, rows))
    }
    pub fn write(&self, data: &[u8]) -> Result<()> {
        self.sender
            .try_send(data.to_owned())
            .map_err(|e| anyhow::anyhow!("terminal input: {e}"))
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
impl Terminal {
    /// Explicitly run a trusted terminal configuration. `command` is passed
    /// to the configured shell as a script. Leave it empty for an interactive
    /// shell. Never pass properties from an untrusted UI document here.
    pub fn spawn_from_props(props: &Props) -> Result<Self> {
        let p = Registry::builtins().resolve("terminal", props.clone())?;
        let shell = if !p.string("shell").is_empty() {
            p.string("shell").into()
        } else {
            #[cfg(windows)]
            let default_shell = std::env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into());
            #[cfg(not(windows))]
            let default_shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
            default_shell
        };
        let mut command = CommandBuilder::new(&shell);
        if !p.string("cwd").is_empty() {
            command.cwd(p.string("cwd"));
        }
        if !p.string("command").is_empty() {
            let flag = if cfg!(windows)
                && std::path::Path::new(&shell)
                    .file_stem()
                    .is_some_and(|s| s.eq_ignore_ascii_case("cmd"))
            {
                "/C"
            } else {
                "-c"
            };
            command.args([flag, p.string("command")]);
        }
        Self::spawn(
            command,
            p.positive("cols", 80.) as u16,
            p.positive("rows", 24.) as u16,
            p.number("scrollback") as usize,
        )
    }
    pub fn spawn(command: CommandBuilder, cols: u16, rows: u16, scrollback: usize) -> Result<Self> {
        let model = Self::new(cols, rows, scrollback);
        model.attach(command)?;
        Ok(model)
    }
    pub fn attach(&self, mut command: CommandBuilder) -> Result<()> {
        ensure!(self.session.borrow().is_none(), "already attached");
        let (cols, rows) = self.size();
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        let pair = native_pty_system().openpty(size(cols, rows))?;
        let mut reader = pair.master.try_clone_reader()?;
        let mut writer = pair.master.take_writer()?;
        let child = pair
            .slave
            .spawn_command(command)
            .context("spawning PTY child")?;
        drop(pair.slave);
        let (sender, rx) = sync_channel::<Vec<u8>>(128);
        let session = Session {
            child,
            master: pair.master,
            sender,
        };
        let weak = Arc::downgrade(&self.shared);
        std::thread::Builder::new()
            .name("scraps_ui-pty-output".into())
            .spawn(move || {
                let mut bytes = [0u8; 16384];
                loop {
                    match reader.read(&mut bytes) {
                        Ok(0) => break,
                        Ok(n) => {
                            let Some(shared) = weak.upgrade() else {
                                break;
                            };
                            shared.push(&bytes[..n]);
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                if let Some(shared) = weak.upgrade() {
                    shared.changed();
                }
            })?;
        std::thread::Builder::new()
            .name("scraps_ui-pty-input".into())
            .spawn(move || {
                while let Ok(data) = rx.recv() {
                    if writer
                        .write_all(&data)
                        .and_then(|_| writer.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        self.session.replace(Some(session));
        Ok(())
    }
    pub fn try_wait(&self) -> Result<Option<ExitStatus>> {
        Ok(self
            .session
            .borrow_mut()
            .as_mut()
            .context("no PTY attached")?
            .child
            .try_wait()?)
    }
    pub fn detach(&self) {
        self.session.take();
    }
}
