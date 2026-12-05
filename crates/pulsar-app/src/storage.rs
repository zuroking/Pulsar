//! Atomic JSON persistence for settings and profiles.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::AppError;

/// Makes temp file names unique between concurrent writers.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Directory where Pulsar keeps its data: `%APPDATA%\Pulsar`.
pub fn data_dir() -> Result<PathBuf, AppError> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| AppError::Storage("APPDATA is not set".to_owned()))?;
    Ok(base.join("Pulsar"))
}

/// Write `value` as JSON to `path` atomically (temp file, fsync, rename).
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io_error)?;
    }
    let json =
        serde_json::to_vec_pretty(value).map_err(|error| AppError::Storage(error.to_string()))?;
    // A unique temp name per write: two concurrent saves of the same file
    // must not interleave in one temp file.
    let temp = path.with_extension(format!(
        "json.{}.tmp",
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    {
        let mut file = fs::File::create(&temp).map_err(io_error)?;
        file.write_all(&json).map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
    }
    fs::rename(&temp, path).map_err(io_error)
}

/// Read JSON from `path`; `None` when the file does not exist.
pub fn load_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, AppError> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| AppError::Storage(format!("{}: {error}", path.display()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(error)),
    }
}

fn io_error(error: std::io::Error) -> AppError {
    AppError::Storage(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trips_atomically() {
        let dir = std::env::temp_dir().join(format!("pulsar-storage-test-{}", std::process::id()));
        let path = dir.join("data.json");
        let value = vec!["a".to_owned(), "b".to_owned()];

        save_json(&path, &value).expect("save works");
        let loaded: Option<Vec<String>> = load_json(&path).expect("load works");
        assert_eq!(loaded, Some(value));

        let missing: Option<Vec<String>> =
            load_json(&dir.join("missing.json")).expect("missing file loads");
        assert_eq!(missing, None);

        std::fs::write(&path, b"{not json").expect("write works");
        let corrupted: Result<Option<Vec<String>>, AppError> = load_json(&path);
        assert!(corrupted.is_err());

        std::fs::remove_dir_all(&dir).expect("cleanup works");
    }
}
