use std::path::PathBuf;

/// Layout:
/// ```text
/// <bin_dir>/xray-<version>   versioned binaries (+ geoip.dat / geosite.dat)
/// <bin_dir>/current          symlink -> xray-<version>
/// <config_dir>/config.json   applied base config (+ .new / .prev while swapping)
/// ```
#[derive(Debug, Clone)]
pub struct XrayPaths {
    pub bin_dir: PathBuf,
    pub config_dir: PathBuf,
}

impl XrayPaths {
    pub fn new(bin_dir: PathBuf, config_dir: PathBuf) -> Self {
        Self {
            bin_dir,
            config_dir,
        }
    }

    pub fn current_link(&self) -> PathBuf {
        self.bin_dir.join("current")
    }
    /// Path executed by the supervisor (follows the symlink).
    pub fn current_binary(&self) -> PathBuf {
        self.current_link()
    }
    pub fn versioned_name(version: &str) -> String {
        format!("xray-{version}")
    }
    pub fn versioned(&self, version: &str) -> PathBuf {
        self.bin_dir.join(Self::versioned_name(version))
    }
    pub fn config_path(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }
    pub fn config_new(&self) -> PathBuf {
        self.config_dir.join("config.json.new")
    }
    pub fn config_prev(&self) -> PathBuf {
        self.config_dir.join("config.json.prev")
    }
}
