//! `UpdateXrayCore`: download, verify, test, atomically switch `current`, restart, roll back.
//!
//! `sha256_sum` is the SHA-256 of the *downloaded file* (the release zip, or a raw binary).

use crate::{
    context::AgentContext,
    xray::{binary, XrayPaths},
};
use anyhow::{anyhow, bail, Context, Result};
use std::{io::Read, os::unix::fs::PermissionsExt, sync::Arc, time::Duration};
use tracing::{info, warn};
use xray_common::{
    hashing::verify_sha256,
    proto::xrayctl::v1::{UpdateXrayCore, XrayCoreUpdateResult},
};

const MAX_DOWNLOAD_BYTES: u64 = 200 * 1024 * 1024;
const READY_TIMEOUT: Duration = Duration::from_secs(20);

struct UpdateFailure {
    error: anyhow::Error,
    rolled_back: bool,
}

impl From<anyhow::Error> for UpdateFailure {
    fn from(error: anyhow::Error) -> Self {
        Self {
            error,
            rolled_back: false,
        }
    }
}

pub async fn update_xray_core(
    ctx: &Arc<AgentContext>,
    req: UpdateXrayCore,
) -> XrayCoreUpdateResult {
    let _guard = ctx.apply_lock.lock().await;
    let mut result = XrayCoreUpdateResult {
        request_id: req.request_id.clone(),
        success: false,
        version_now: ctx.xray_version(),
        rolled_back: false,
        error: String::new(),
    };
    match do_update(ctx, &req).await {
        Ok(version) => {
            info!(%version, "xray core updated");
            ctx.set_xray_version(version.clone());
            ctx.health.clear();
            result.success = true;
            result.version_now = version;
        }
        Err(f) => {
            warn!(
                rolled_back = f.rolled_back,
                "xray core update failed: {:#}", f.error
            );
            result.rolled_back = f.rolled_back;
            result.error = format!("{:#}", f.error);
        }
    }
    result
}

async fn do_update(ctx: &Arc<AgentContext>, req: &UpdateXrayCore) -> Result<String, UpdateFailure> {
    binary::validate_version_tag(&req.version)?;
    if !req.download_url.starts_with("https://") {
        return Err(anyhow!("download_url must be https").into());
    }
    let paths = &ctx.xray_paths;

    // 1. Download and verify the checksum *before* touching anything on disk.
    let data = download(&req.download_url).await?;
    if !verify_sha256(&data, &req.sha256_sum) {
        return Err(anyhow!("sha256 mismatch for downloaded file").into());
    }

    // 2. Unpack into a temporary file next to the final location.
    let (binary_bytes, geo_files) = tokio::task::spawn_blocking(move || unpack(data))
        .await
        .map_err(|e| anyhow!("unpack task: {e}"))??;
    let final_path = paths.versioned(&req.version);
    let tmp_path = paths
        .bin_dir
        .join(format!("{}.tmp", XrayPaths::versioned_name(&req.version)));
    tokio::fs::write(&tmp_path, &binary_bytes)
        .await
        .context("write new binary")?;
    tokio::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o755))
        .await
        .context("chmod new binary")?;

    // 3. The new binary must accept the live config before we switch to it.
    let live_config = paths.config_path();
    let have_config = live_config.exists();
    let check = if have_config {
        binary::test_config(&tmp_path, &live_config, &paths.bin_dir).await
    } else {
        binary::binary_version(&tmp_path).await.map(|_| ())
    };
    if let Err(e) = check {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(e.context("new xray binary rejected").into());
    }
    tokio::fs::rename(&tmp_path, &final_path)
        .await
        .context("install new binary")?;
    for (name, bytes) in geo_files {
        let tmp = paths.bin_dir.join(format!("{name}.tmp"));
        tokio::fs::write(&tmp, bytes)
            .await
            .context("write geo file")?;
        tokio::fs::rename(&tmp, paths.bin_dir.join(&name))
            .await
            .context("install geo file")?;
    }

    // 4. Switch the symlink atomically and restart (only if Xray is supposed to be running).
    let previous = binary::current_target(paths).await;
    binary::point_current_to(paths, &XrayPaths::versioned_name(&req.version)).await?;
    if have_config {
        let started = async {
            ctx.xray.restart().await?;
            ctx.xray.wait_ready(READY_TIMEOUT).await
        }
        .await;
        if let Err(e) = started {
            let restored = restore_previous(ctx, previous.as_deref()).await;
            return Err(UpdateFailure {
                error: e.context(match &restored {
                    Ok(()) => "new core failed to start; rolled back".to_owned(),
                    Err(r) => format!("new core failed to start; rollback failed: {r:#}"),
                }),
                rolled_back: restored.is_ok(),
            });
        }
    }
    Ok(binary::binary_version(&paths.current_binary()).await?)
}

async fn restore_previous(ctx: &Arc<AgentContext>, previous: Option<&str>) -> Result<()> {
    let Some(prev) = previous else {
        bail!("no previous binary to roll back to");
    };
    binary::point_current_to(&ctx.xray_paths, prev).await?;
    ctx.xray.restart().await?;
    ctx.xray.wait_ready(READY_TIMEOUT).await
}

async fn download(url: &str) -> Result<Vec<u8>> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(300))
        .user_agent(concat!("xray-node-agent/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let resp = client.get(url).send().await?.error_for_status()?;
    if resp
        .content_length()
        .is_some_and(|l| l > MAX_DOWNLOAD_BYTES)
    {
        bail!("download larger than {MAX_DOWNLOAD_BYTES} bytes");
    }
    let bytes = resp.bytes().await?;
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        bail!("download larger than {MAX_DOWNLOAD_BYTES} bytes");
    }
    Ok(bytes.to_vec())
}

type GeoFiles = Vec<(String, Vec<u8>)>;

/// Release zip -> (`xray` binary, geo data files); anything else is treated as the raw binary.
fn unpack(data: Vec<u8>) -> Result<(Vec<u8>, GeoFiles)> {
    if !data.starts_with(b"PK\x03\x04") {
        return Ok((data, Vec::new()));
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data))?;
    let mut binary = Vec::new();
    archive
        .by_name("xray")
        .context("zip has no `xray` entry")?
        .read_to_end(&mut binary)?;
    let mut geo = Vec::new();
    for name in ["geoip.dat", "geosite.dat"] {
        if let Ok(mut f) = archive.by_name(name) {
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes)?;
            geo.push((name.to_owned(), bytes));
        }
    }
    Ok((binary, geo))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn raw_binary_passes_through() {
        let (bin, geo) = unpack(b"\x7fELFdata".to_vec()).unwrap();
        assert_eq!(bin, b"\x7fELFdata");
        assert!(geo.is_empty());
    }

    #[test]
    fn zip_is_unpacked() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("xray", opts).unwrap();
            zw.write_all(b"BINARY").unwrap();
            zw.start_file("geoip.dat", opts).unwrap();
            zw.write_all(b"GEO").unwrap();
            zw.finish().unwrap();
        }
        let (bin, geo) = unpack(buf.into_inner()).unwrap();
        assert_eq!(bin, b"BINARY");
        assert_eq!(geo, vec![("geoip.dat".to_owned(), b"GEO".to_vec())]);
    }
}
