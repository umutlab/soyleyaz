//! Asks GitHub whether a newer release exists. Nothing is downloaded or run.

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::time::Duration;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// `owner/name` on GitHub, fixed at build time. Empty switches checking off.
pub const REPOSITORY: &str = match option_env!("DIKTE_REPO") {
    Some(repository) => repository,
    None => "",
};

const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_RESPONSE_BYTES: u64 = 512 * 1024;
const MAX_NOTES_CHARS: usize = 4_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Release {
    pub version: String,
    pub tag: String,
    pub notes: String,
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

pub fn valid_repository(repository: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    matches!(repository.split_once('/'), Some((owner, name)) if plain(owner) && plain(name))
}

/// Exactly `1.2.3`, optionally with a leading `v`.
fn version(tag: &str) -> Option<[u32; 3]> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut next = || {
        let part = parts.next()?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let found = [next()?, next()?, next()?];
    parts.next().is_none().then_some(found)
}

fn parse(json: &[u8], current: &str) -> Result<Option<Release>> {
    let answer: Answer = serde_json::from_slice(json).context("unreadable release")?;
    if answer.draft || answer.prerelease {
        return Ok(None);
    }
    let latest = version(&answer.tag_name).context("release tag is not a version")?;
    if latest <= version(current).context("own version is not a version")? {
        return Ok(None);
    }
    let notes = answer
        .body
        .unwrap_or_default()
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(MAX_NOTES_CHARS)
        .collect();
    Ok(Some(Release {
        version: latest.map(|n| n.to_string()).join("."),
        tag: answer.tag_name,
        notes,
    }))
}

fn fetch(url: &str, current: &str) -> Result<Option<Release>> {
    let response = reqwest::blocking::Client::builder()
        .https_only(url.starts_with("https://"))
        .timeout(TIMEOUT)
        // GitHub rejects requests without one. It says nothing about the user.
        .user_agent("Dikte")
        .build()?
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()?;
    // A repository without any release yet.
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let mut body = Vec::new();
    response
        .error_for_status()?
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut body)?;
    ensure!(
        body.len() as u64 <= MAX_RESPONSE_BYTES,
        "answer is too large"
    );
    parse(&body, current)
}

/// The newer release, if there is one.
pub fn check() -> Result<Option<Release>> {
    ensure!(valid_repository(REPOSITORY), "no repository configured");
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    fetch(&url, env!("CARGO_PKG_VERSION"))
}

/// Opens the release page in the browser. The address is built here from the
/// configured repository and a validated tag, never taken from the answer.
pub fn open_page(release: &Release) -> Result<()> {
    ensure!(
        valid_repository(REPOSITORY) && version(&release.tag).is_some(),
        "not a release address"
    );
    let url = HSTRING::from(format!(
        "https://github.com/{REPOSITORY}/releases/tag/{}",
        release.tag
    ));
    // SAFETY: both strings are NUL terminated and outlive the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &url,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Values up to 32 are error codes.
    ensure!(result.0 as usize > 32, "could not open the browser");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(tag: &str, extra: &str) -> Vec<u8> {
        format!(r#"{{"tag_name":"{tag}","body":"- Yeni özellik"{extra}}}"#).into_bytes()
    }

    #[test]
    fn a_newer_release_is_reported_with_its_notes() {
        let release = parse(&body("v0.2.0", ""), "0.1.0").unwrap().unwrap();
        assert_eq!(release.version, "0.2.0");
        assert_eq!(release.tag, "v0.2.0");
        assert_eq!(release.notes, "- Yeni özellik");
    }

    #[test]
    fn same_older_draft_and_prerelease_are_ignored() {
        for (tag, extra) in [
            ("v0.1.0", ""),
            ("v0.0.9", ""),
            ("v9.0.0", r#","draft":true"#),
            ("v9.0.0", r#","prerelease":true"#),
        ] {
            assert_eq!(
                parse(&body(tag, extra), "0.1.0").unwrap(),
                None,
                "{tag}{extra}"
            );
        }
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(parse(&body("0.10.0", ""), "0.9.0").unwrap().is_some());
    }

    #[test]
    fn a_tag_that_is_not_a_version_is_refused() {
        // The tag becomes part of the address that gets opened.
        for tag in [
            "v1.0.0/../../evil",
            "latest",
            "1.0",
            "v1.0.0 & calc",
            "v+1.0.0",
        ] {
            assert!(parse(&body(tag, ""), "0.1.0").is_err(), "{tag}");
        }
    }

    #[test]
    fn long_notes_are_cut_and_control_characters_removed() {
        let notes = format!("a\\u0000b\\r\\n{}", "ş".repeat(MAX_NOTES_CHARS));
        let json = format!(r#"{{"tag_name":"v2.0.0","body":"{notes}"}}"#);
        let release = parse(json.as_bytes(), "0.1.0").unwrap().unwrap();
        assert!(release.notes.starts_with("ab\n"));
        assert_eq!(release.notes.chars().count(), MAX_NOTES_CHARS);
    }

    #[test]
    fn only_a_plain_owner_and_name_make_a_repository() {
        assert!(valid_repository("kisi/proje-adi_1.0"));
        for bad in [
            "",
            "yalniz",
            "a/b/c",
            "a/..",
            "a /b",
            "a/b?x=1",
            "https://x/y",
        ] {
            assert!(!valid_repository(bad), "{bad}");
        }
    }

    fn serve(status: u16, body: Vec<u8>) -> String {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/latest", server.server_addr().to_ip().unwrap());
        std::thread::spawn(move || {
            if let Ok(request) = server.recv() {
                let response = tiny_http::Response::from_data(body).with_status_code(status);
                let _ = request.respond(response);
            }
        });
        url
    }

    #[test]
    fn fetches_and_parses() {
        let found = fetch(&serve(200, body("v1.0.0", "")), "0.1.0").unwrap();
        assert_eq!(found.unwrap().version, "1.0.0");
    }

    #[test]
    fn no_release_yet_is_not_an_error() {
        assert_eq!(fetch(&serve(404, Vec::new()), "0.1.0").unwrap(), None);
    }

    #[test]
    fn server_errors_and_oversized_answers_fail() {
        assert!(fetch(&serve(500, Vec::new()), "0.1.0").is_err());
        let huge = vec![b' '; MAX_RESPONSE_BYTES as usize + 1];
        assert!(fetch(&serve(200, huge), "0.1.0").is_err());
    }
}
