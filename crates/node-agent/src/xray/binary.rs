//! Helpers around the xray binary: version, config test, `current` symlink.

use super::paths::XrayPaths;
use anyhow::{anyhow, bail, Context, Result};
use std::path::Path;
use tokio::process::Command;

/// Runs `xray run -test -format json -c <config>`.
///
/// `-format json` is required: xray derives the format from the file extension, and the candidate
/// config is written as `config.json.new` (no usable extension), which it rejects with
/// "Failed to get format of ...".
pub async fn test_config(bin: &Path, config: &Path, asset_dir: &Path) -> Result<()> {
    let out = Command::new(bin)
        .args(["run", "-test", "-format", "json", "-c"])
        .arg(config)
        .env("XRAY_LOCATION_ASSET", asset_dir)
        .output()
        .await
        .with_context(|| format!("run {}", bin.display()))?;
    if out.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    let tail: String = text
        .chars()
        .rev()
        .take(1500)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Err(anyhow!(
        "xray config test failed ({}): {}",
        out.status,
        tail.trim()
    ))
}

/// `xray version` -> e.g. "25.1.1".
pub async fn binary_version(bin: &Path) -> Result<String> {
    let out = Command::new(bin)
        .arg("version")
        .output()
        .await
        .with_context(|| format!("run {} version", bin.display()))?;
    if !out.status.success() {
        bail!("`xray version` exited with {}", out.status);
    }
    parse_version(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| anyhow!("cannot parse `xray version` output"))
}

pub fn parse_version(output: &str) -> Option<String> {
    let first = output.lines().next()?;
    let mut parts = first.split_whitespace();
    if !parts.next()?.eq_ignore_ascii_case("xray") {
        return None;
    }
    parts.next().map(str::to_owned)
}

/// Versions become file names, so only a conservative character set is allowed.
pub fn validate_version_tag(v: &str) -> Result<()> {
    let ok = !v.is_empty()
        && v.len() <= 32
        && !v.starts_with('.')
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if ok {
        Ok(())
    } else {
        bail!("invalid xray version tag {v:?}")
    }
}

/// Name `current` points to (e.g. "xray-25.1.1"), if any.
pub async fn current_target(paths: &XrayPaths) -> Option<String> {
    tokio::fs::read_link(paths.current_link())
        .await
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

/// Atomically repoints `current` at `target_name` (a file name inside `bin_dir`).
pub async fn point_current_to(paths: &XrayPaths, target_name: &str) -> Result<()> {
    let tmp = paths.bin_dir.join("current.new");
    let _ = tokio::fs::remove_file(&tmp).await;
    tokio::fs::symlink(target_name, &tmp).await?;
    tokio::fs::rename(&tmp, paths.current_link()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn config_test_does_not_depend_on_the_file_extension() {
        use std::os::unix::fs::PermissionsExt;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("xna-cfgtest-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Behaves like the real xray: without `-format` it only accepts a known extension.
        let bin = dir.join("xray-fake");
        std::fs::write(
            &bin,
            "#!/bin/sh\ncase \"$*\" in *\"-format json\"*) exit 0 ;; esac\ncase \"$*\" in *.json) exit 0 ;; esac\n\
             echo \"Failed to get format of $*\" >&2\nexit 23\n",
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let cfg = dir.join("config.json.new");
        std::fs::write(&cfg, "{}").unwrap();

        test_config(&bin, &cfg, &dir)
            .await
            .expect("candidate configs are tested with an explicit format");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn version_parsing() {
        let out = "Xray 25.1.1 (Xray, Penetrates Everything.) Custom (go1.23 linux/amd64)\nA unified platform";
        assert_eq!(parse_version(out).as_deref(), Some("25.1.1"));
        assert_eq!(parse_version("nginx 1.0"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn version_tags() {
        assert!(validate_version_tag("25.1.1").is_ok());
        assert!(validate_version_tag("v1.8.4-rc1").is_ok());
        assert!(validate_version_tag("../evil").is_err());
        assert!(validate_version_tag("a/b").is_err());
        assert!(validate_version_tag(".hidden").is_err());
        assert!(validate_version_tag("").is_err());
    }
}
