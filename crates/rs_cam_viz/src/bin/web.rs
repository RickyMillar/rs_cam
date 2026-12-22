//! `rs_cam_web`: the application behind a local web page.
//!
//! ```text
//! rs_cam_web [PROJECT.toml] [--port 8770] [--page web/dist]
//! ```

use std::path::PathBuf;

use rs_cam_viz::io::app_settings;
use rs_cam_viz::web::{ServeOptions, serve};

const DEFAULT_PORT: u16 = 8770;

fn options() -> Result<ServeOptions, String> {
    let mut port = DEFAULT_PORT;
    let mut page = PathBuf::from("web/dist");
    let mut project = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--port") => {
                port = args
                    .next()
                    .and_then(|text| text.to_str()?.parse().ok())
                    .ok_or("--port needs a number")?;
            }
            Some("--page") => page = args.next().ok_or("--page needs a folder")?.into(),
            Some(flag) if flag.starts_with("--") => return Err(format!("No option {flag}")),
            Some(_) | None => project = Some(PathBuf::from(arg)),
        }
    }
    Ok(ServeOptions {
        port,
        page,
        project,
        settings: app_settings::load(),
    })
}

/// The log goes to stderr. The MCP library writes a line for each call at
/// INFO, so it starts at WARN. `RUST_LOG` replaces both levels.
fn init_tracing() {
    use tracing_subscriber::filter::{LevelFilter, Targets};
    use tracing_subscriber::layer::SubscriberExt as _;
    use tracing_subscriber::util::SubscriberInitExt as _;

    let filter = std::env::var("RUST_LOG")
        .ok()
        .and_then(|text| text.parse::<Targets>().ok())
        .unwrap_or_else(|| {
            Targets::new()
                .with_default(LevelFilter::INFO)
                .with_target("rmcp", LevelFilter::WARN)
                .with_target("serve_inner", LevelFilter::WARN)
        });
    let lines = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_ansi(false);
    tracing_subscriber::registry()
        .with(lines)
        .with(filter)
        .init();
}

fn main() -> std::process::ExitCode {
    init_tracing();
    let options = match options() {
        Ok(options) => options,
        Err(error) => {
            tracing::error!("{error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::error!("the runtime did not start: {error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let outcome = runtime.block_on(serve(options, |address| {
        tracing::info!("open http://{address}/ (agents: http://{address}/mcp)");
    }));
    match outcome {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
