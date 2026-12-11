//! Where settings, models and logs live; portable vs installed.

use std::path::{Path, PathBuf};

pub const PORTABLE_FLAG: &str = "portable.flag";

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
