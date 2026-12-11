//! Streams a model into `<file>.part`; it only gets its real name once verified.

use super::catalog::ModelSpec;
use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const BUFFER_BYTES: usize = 64 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
// The blocking client applies this to each read, so a stalled link cannot hang.
const STALL_TIMEOUT: Duration = Duration::from_secs(30);

pub fn verify(path: &Path, spec: &ModelSpec) -> Result<()> {
    let mut file = File::open(path).with_context(|| format!("missing {}", spec.file))?;
    ensure!(
        file.metadata()?.len() == spec.bytes,
        "{} has the wrong size",
        spec.file
    );
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; BUFFER_BYTES];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    ensure!(
        hex(&hasher.finalize()) == spec.sha256,
        "{} failed verification",
        spec.file
    );
    Ok(())
}

/// A file that fails the check is renamed, so the app stops counting it as
/// downloaded and the settings window offers to fetch it again.
pub fn verify_or_set_aside(path: &Path, spec: &ModelSpec) -> Result<()> {
    verify(path, spec).inspect_err(|_| {
        // Best effort: the load fails either way.
        let _ = std::fs::rename(path, path.with_extension("bin.bad"));
    })
}

pub fn download(
    spec: &ModelSpec,
    dir: &Path,
    cancel: &AtomicBool,
    on_progress: impl Fn(u64, u64),
) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let target = dir.join(spec.file);
    let part = dir.join(format!("{}.part", spec.file));
    let result = fetch_into(spec, &part, cancel, on_progress)
        .and_then(|()| std::fs::rename(&part, &target).context("could not save the model"));
    if result.is_err() {
        // Best effort: a leftover .part is overwritten by the next attempt.
        let _ = std::fs::remove_file(&part);
    }
    result.map(|()| target)
}

fn fetch_into(
    spec: &ModelSpec,
    part: &Path,
    cancel: &AtomicBool,
    on_progress: impl Fn(u64, u64),
) -> Result<()> {
    let client = reqwest::blocking::Client::builder()
        // Also refuses a redirect from the pinned HTTPS URL to plain HTTP.
        .https_only(spec.url.starts_with("https://"))
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(STALL_TIMEOUT)
        .build()?;
    let mut response = client.get(spec.url).send()?.error_for_status()?;
    let mut file = File::create(part)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; BUFFER_BYTES];
    let mut written = 0u64;
    loop {
        if cancel.load(Ordering::SeqCst) {
            bail!("download cancelled");
        }
        let read = response.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        written += read as u64;
        ensure!(written <= spec.bytes, "server sent more data than expected");
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])?;
        on_progress(written, spec.bytes);
    }
    ensure!(written == spec.bytes, "download is incomplete");
    ensure!(
        hex(&hasher.finalize()) == spec.sha256,
        "download failed verification"
    );
    file.sync_all()?;
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &[u8] = b"hello";
    const BODY_SHA: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    fn serve(body: &'static [u8], sha256: &'static str, bytes: u64) -> ModelSpec {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m.bin", server.server_addr().to_ip().unwrap());
        std::thread::spawn(move || {
            if let Ok(request) = server.recv() {
                let _ = request.respond(tiny_http::Response::from_data(body));
            }
        });
        ModelSpec {
            file: "m.bin",
            url: Box::leak(url.into_boxed_str()),
            sha256,
            bytes,
        }
    }

    fn fetch(spec: &ModelSpec, cancel: bool) -> (tempfile::TempDir, Result<PathBuf>) {
        let dir = tempfile::tempdir().unwrap();
        let result = download(spec, dir.path(), &AtomicBool::new(cancel), |_, _| {});
        (dir, result)
    }

    fn is_empty(dir: &Path) -> bool {
        std::fs::read_dir(dir).unwrap().next().is_none()
    }

    #[test]
    fn valid_file_is_renamed_into_place() {
        let (dir, result) = fetch(&serve(BODY, BODY_SHA, 5), false);
        assert_eq!(result.unwrap(), dir.path().join("m.bin"));
        assert_eq!(std::fs::read(dir.path().join("m.bin")).unwrap(), BODY);
        assert!(!dir.path().join("m.bin.part").exists());
    }

    #[test]
    fn hash_mismatch_deletes_part_and_errors() {
        let (dir, result) = fetch(&serve(b"evil!", BODY_SHA, 5), false);
        assert!(result.is_err());
        assert!(is_empty(dir.path()));
    }

    #[test]
    fn oversized_body_is_aborted() {
        let (dir, result) = fetch(&serve(BODY, BODY_SHA, 3), false);
        assert!(result.is_err());
        assert!(is_empty(dir.path()));
    }

    #[test]
    fn cancel_removes_part() {
        let (dir, result) = fetch(&serve(BODY, BODY_SHA, 5), true);
        assert!(result.is_err());
        assert!(is_empty(dir.path()));
    }

    #[test]
    fn verify_rejects_truncated_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.bin");
        std::fs::write(&path, b"hell").unwrap();
        let spec = serve(BODY, BODY_SHA, 5);
        assert!(verify(&path, &spec).is_err());
    }

    #[test]
    fn a_damaged_model_is_set_aside_so_it_can_be_downloaded_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.bin");
        std::fs::write(&path, b"broken").unwrap();
        let spec = ModelSpec {
            file: "model.bin",
            url: "",
            bytes: 6,
            sha256: "0000",
        };
        assert!(verify_or_set_aside(&path, &spec).is_err());
        assert!(!path.exists());
        assert!(dir.path().join("model.bin.bad").exists());
    }
}
