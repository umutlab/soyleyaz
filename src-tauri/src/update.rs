//! Asks GitHub whether a newer release exists. Nothing is downloaded or run.

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// `owner/name` on GitHub, fixed at build time. Empty switches checking off.
pub const REPOSITORY: &str = match option_env!("DIKTE_REPO") {
    Some(repository) => repository,
    None => "",
};

/// The repository's permanent number. A name can be given up and taken by
/// somebody else; the number cannot.
const REPOSITORY_ID: Option<&str> = option_env!("DIKTE_REPO_ID");

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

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

fn repository_id() -> Option<u64> {
    REPOSITORY_ID?.parse().ok()
}

/// Whether this build knows where, and from whom, to take releases.
pub fn configured() -> bool {
    valid_repository(REPOSITORY) && repository_id().is_some()
}

fn same_repository(json: &[u8], id: u64) -> bool {
    #[derive(Deserialize)]
    struct Repository {
        id: u64,
    }
    serde_json::from_slice::<Repository>(json).is_ok_and(|r| r.id == id)
}

/// Daily after a success; after failures (say, no network yet at login) again
/// in 5, 15 and then every 60 minutes.
pub fn due(since_last_attempt: Option<Duration>, failures: u32) -> bool {
    let wait = match failures {
        0 => DAY,
        1 => Duration::from_secs(5 * 60),
        2 => Duration::from_secs(15 * 60),
        _ => Duration::from_secs(60 * 60),
    };
    since_last_attempt.is_none_or(|elapsed| elapsed >= wait)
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
        // Direction marks could make the notes read differently than written.
        .filter(|c| {
            *c == '\n'
                || !(c.is_control()
                    || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        })
        .take(MAX_NOTES_CHARS)
        .collect();
    Ok(Some(Release {
        version: latest.map(|n| n.to_string()).join("."),
        tag: answer.tag_name,
        notes,
    }))
}

/// `None` for a 404. Bounded in size and in total time.
fn get(url: &str) -> Result<Option<Vec<u8>>> {
    let started = Instant::now();
    let mut response = reqwest::blocking::Client::builder()
        .https_only(url.starts_with("https://"))
        // Answers must come from the API host itself, so the repository id check holds.
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < 3 && attempt.url().host_str() == Some("api.github.com") {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .timeout(TIMEOUT)
        // GitHub rejects requests without one. It says nothing about the user.
        .user_agent("Soyleyaz")
        .build()?
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    response.error_for_status_ref()?;
    let mut body = Vec::new();
    let mut chunk = [0u8; 8 * 1024];
    loop {
        let read = response.read(&mut chunk)?;
        if read == 0 {
            return Ok(Some(body));
        }
        body.extend_from_slice(&chunk[..read]);
        ensure!(
            body.len() as u64 <= MAX_RESPONSE_BYTES,
            "answer is too large"
        );
        // The client's timeout restarts with every read.
        ensure!(started.elapsed() < TIMEOUT, "the answer is too slow");
    }
}

fn fetch(url: &str, current: &str) -> Result<Option<Release>> {
    match get(url)? {
        Some(body) => parse(&body, current),
        // A repository without any release yet.
        None => Ok(None),
    }
}

/// The newer release, if there is one.
pub fn check() -> Result<Option<Release>> {
    let id = repository_id().context("no repository configured")?;
    ensure!(valid_repository(REPOSITORY), "no repository configured");
    let repository = format!("https://api.github.com/repos/{REPOSITORY}");
    let found = get(&repository)?.context("the repository is gone")?;
    ensure!(
        same_repository(&found, id),
        "the name now belongs to someone else"
    );
    fetch(
        &format!("{repository}/releases/latest"),
        env!("CARGO_PKG_VERSION"),
    )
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

    #[test]
    fn a_reclaimed_repository_name_is_not_trusted() {
        assert!(same_repository(br#"{"id":42}"#, 42));
        assert!(!same_repository(br#"{"id":43}"#, 42));
        assert!(!same_repository(b"{}", 42));
    }

    #[test]
    fn invisible_direction_marks_are_removed_from_notes() {
        let json = r#"{"tag_name":"v2.0.0","body":"a\u202eb\u2066c\u200fd"}"#;
        let release = parse(json.as_bytes(), "0.1.0").unwrap().unwrap();
        assert_eq!(release.notes, "abcd");
    }

    #[test]
    fn checks_daily_and_retries_sooner_after_failures() {
        let minutes = |m: u64| Some(Duration::from_secs(m * 60));
        assert!(due(None, 0), "never tried");
        assert!(!due(minutes(23 * 60), 0));
        assert!(due(minutes(24 * 60), 0));
        assert!(!due(minutes(4), 1));
        assert!(due(minutes(5), 1));
        assert!(!due(minutes(14), 2));
        assert!(due(minutes(15), 2));
        assert!(!due(minutes(59), 9));
        assert!(due(minutes(60), 9));
    }

    #[test]
    fn the_installer_and_the_comparison_use_the_same_version() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["version"], env!("CARGO_PKG_VERSION"));
    }
}
