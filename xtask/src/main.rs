mod app;
mod core;

fn main() -> anyhow::Result<()> {
    if let Some(status) = core::service::coverage::run_compiler()? {
        std::process::exit(status.code().unwrap_or(1));
    }
    app::run()
}
