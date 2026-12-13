//! Where settings, models and logs live; portable vs installed.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub const PORTABLE_FLAG: &str = "portable.flag";

/// Reads a file of at most `max` bytes, so a planted huge file cannot exhaust memory.
pub fn read_capped(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    std::fs::File::open(path)?
        .take(max + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file too large"));
    }
    Ok(data)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub portable: bool,
    pub config_file: PathBuf,
    pub models_dir: PathBuf,
    pub log_dir: PathBuf,
}

/// Portable mode keeps everything in `data/` next to the executable.
pub fn resolve_paths(exe_dir: &Path, appdata_dir: &Path) -> AppPaths {
    let portable = exe_dir.join(PORTABLE_FLAG).is_file();
    let root = if portable {
        exe_dir.join("data")
    } else {
        appdata_dir.to_path_buf()
    };
    AppPaths {
        portable,
        config_file: root.join("settings.json"),
        models_dir: root.join("models"),
        log_dir: root.join("logs"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_capped_rejects_oversized_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        std::fs::write(&path, [1u8; 8]).unwrap();
        assert_eq!(read_capped(&path, 8).unwrap().len(), 8);
        let err = read_capped(&path, 7).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn portable_flag_selects_data_dir() {
        let exe = tempfile::tempdir().unwrap();
        std::fs::write(exe.path().join(PORTABLE_FLAG), "").unwrap();
        let p = resolve_paths(exe.path(), Path::new("C:/appdata/Dikte"));
        assert!(p.portable);
        assert_eq!(p.config_file, exe.path().join("data").join("settings.json"));
        assert_eq!(p.models_dir, exe.path().join("data").join("models"));
    }

    #[test]
    fn no_flag_uses_appdata() {
        let exe = tempfile::tempdir().unwrap();
        let appdata = Path::new("C:/appdata/Dikte");
        let p = resolve_paths(exe.path(), appdata);
        assert!(!p.portable);
        assert_eq!(p.config_file, appdata.join("settings.json"));
        assert_eq!(p.log_dir, appdata.join("logs"));
    }
}
