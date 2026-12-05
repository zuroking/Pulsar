//! File logging under `%APPDATA%\Pulsar\logs`.

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

use crate::storage;

/// Initialize logging. The returned guard must live as long as the app.
pub fn init() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let dir = match storage::data_dir() {
        Ok(dir) => dir.join("logs"),
        Err(error) => {
            eprintln!("warning: logging disabled, no data directory: {error}");
            return None;
        }
    };
    if let Err(error) = std::fs::create_dir_all(&dir) {
        eprintln!(
            "warning: logging disabled, cannot create {}: {error}",
            dir.display()
        );
        return None;
    }
    let appender = tracing_appender::rolling::daily(&dir, "pulsar.log");
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let layer = fmt::layer()
        .with_writer(writer)
        .with_ansi(false)
        .with_target(false)
        .with_filter(filter);
    tracing_subscriber::registry().with(layer).init();
    Some(guard)
}
