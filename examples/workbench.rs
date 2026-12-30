//! Run with cargo run --example workbench --features services,pdf
#[path = "desk/mod.rs"]
mod desk;
fn main() -> anyhow::Result<()> {
    desk::run(std::env::args().skip(1))
}
