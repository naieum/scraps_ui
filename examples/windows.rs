//! Run with `cargo run --example windows`. See docs/windows.md.
use scraps_ui::prelude::*;
#[path = "window_demo/check.rs"]
mod check;
#[path = "window_demo/mod.rs"]
mod demo;

fn main() -> scraps_ui::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if let Some(mode) = args.next() {
        if mode == "--help" || mode == "-h" {
            println!("windows [--verify DIRECTORY]");
            return Ok(());
        }
        scraps_ui::anyhow::ensure!(mode == "--verify", "expected --verify DIRECTORY");
        let directory = args
            .next()
            .ok_or_else(|| scraps_ui::anyhow::anyhow!("missing directory"))?;
        scraps_ui::anyhow::ensure!(args.next().is_none(), "too many arguments");
        return check::run(directory.into());
    }
    App::run_windows(demo::start)
}
