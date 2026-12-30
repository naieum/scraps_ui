//! Run with `cargo run --example windows`. See docs/windows.md.
use bamboui::prelude::*;
#[path = "window_demo/check.rs"]
mod check;
#[path = "window_demo/mod.rs"]
mod demo;

fn main() -> bamboui::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if let Some(mode) = args.next() {
        if mode == "--help" || mode == "-h" {
            println!("windows [--verify DIRECTORY]");
            return Ok(());
        }
        bamboui::anyhow::ensure!(mode == "--verify", "expected --verify DIRECTORY");
        let directory = args
            .next()
            .ok_or_else(|| bamboui::anyhow::anyhow!("missing directory"))?;
        bamboui::anyhow::ensure!(args.next().is_none(), "too many arguments");
        return check::run(directory.into());
    }
    App::run_windows(demo::start)
}
