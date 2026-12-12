//! "A newer version exists" check against the app store on the publisher's website.
//!
//! The app asks the store which version of itself is the latest and, if that is newer, offers
//! a link to the download page. It never downloads or installs anything.
use anyhow::{Context, Result, bail};
use std::{io::Read, time::Duration};

/// How the store identifies this app. It stays the same when a new version is uploaded.
const PACKAGE: &str = "VT-Audio-Check-020-Setup.Win";
/// The store's public "which version is latest" request.
pub const ADDRESS: &str = "https://file.vppdangngoan.shop/api_app.php?action=check_updates&package_name=VT-Audio-Check-020-Setup.Win&version_code=0";
/// Where the user is sent to download. Fixed here, never taken from the answer.
const PAGE: &str = "https://file.vppdangngoan.shop/ung-dung?id=19";

/// A larger answer is not a version answer; the real one is about 2 KB plus release notes.
const MAX_BYTES: u64 = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Download page.
    pub url: String,
}

/// `"1.2.3"` as numbers.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().ok());
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

pub fn is_newer(current: &str, candidate: &str) -> bool {
    matches!((numbers(current), numbers(candidate)), (Some(a), Some(b)) if b > a)
}

pub fn parse(json: &str) -> Option<Release> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let app = value
        .get("all_checked")?
        .as_array()?
        .iter()
        .find(|app| app["package_name"] == PACKAGE)?;
    let version = app.get("latest_version_name")?.as_str()?;
    numbers(version)?;
    Some(Release {
        version: version.into(),
        url: PAGE.into(),
    })
}

fn read_release(body: impl Read) -> Result<Release> {
    let mut text = String::new();
    body.take(MAX_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_BYTES {
        bail!("version answer is too large");
    }
    parse(&text).context("version answer is not valid")
}

/// Asks the store. Blocks for up to five seconds, so call it off the UI thread.
pub fn fetch() -> Result<Release> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .https_only(true)
        .build()
        .into();
    let mut response = agent.get(ADDRESS).call()?;
    read_release(response.body_mut().as_reader())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(package: &str, version: &str) -> String {
        serde_json::json!({
            "success": true,
            "all_checked": [{"package_name": package, "latest_version_name": version}]
        })
        .to_string()
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert!(is_newer("0.4.0", "0.10.0"));
        assert!(is_newer("0.9.9", "1.0.0"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("1.0.1", "1.0.0"));
    }

    #[test]
    fn nonsense_versions_are_never_newer() {
        for bad in ["", "abc", "2", "2.0", "2.0.0.1", "2.x.0", "-1.0.0"] {
            assert!(!is_newer("1.0.0", bad), "{bad}");
        }
    }

    #[test]
    fn the_store_answer_gives_the_version_and_our_own_download_page() {
        let release = parse(&answer(PACKAGE, "1.2.0")).unwrap();
        assert_eq!(release.version, "1.2.0");
        assert_eq!(release.url, PAGE);
    }

    #[test]
    fn an_answer_without_a_usable_version_of_this_app_is_ignored() {
        for bad in [
            answer("Some-Other-App.Win", "9.0.0"),
            answer(PACKAGE, "soon"),
            r#"{"success":false}"#.into(),
            r#"{"success":true,"all_checked":[]}"#.into(),
            "not json".into(),
        ] {
            assert!(parse(&bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_request_asks_about_this_app_over_https() {
        assert!(ADDRESS.starts_with("https://file.vppdangngoan.shop/"));
        assert!(ADDRESS.contains(PACKAGE));
    }

    #[test]
    fn an_oversized_answer_is_not_read() {
        let mut body = answer(PACKAGE, "1.2.0");
        assert!(read_release(body.as_bytes()).is_ok());
        body.push_str(&" ".repeat(MAX_BYTES as usize));
        assert!(read_release(body.as_bytes()).is_err());
    }
}
