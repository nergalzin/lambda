//! New versions of Lambda, published in GitHub. Asked only when the user wants it.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use gtk::glib;
use serde::Deserialize;

use super::{Failure, Services, agent, get_json};

/// A version of Proton has about 600 MB
const LARGEST: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// Where a person can read about it
    pub page: String,
    pub files: Vec<File>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct File {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub url: String,
    pub size: u64,
    /// "sha256:..."
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<File>,
}

/// The last version. `NotFound` when there is none yet. Blocks.
pub fn latest(services: &Services) -> Result<Release, Failure> {
    let answer: Answer = get_json(&services.releases, None)?;
    Ok(Release {
        version: answer.tag_name.trim_start_matches('v').to_owned(),
        notes: answer.body.unwrap_or_default().replace('\r', ""),
        page: answer.html_url,
        files: answer.assets,
    })
}

/// Whether a version like "1.10.0" is newer than another.
pub fn is_newer(version: &str, than: &str) -> bool {
    let numbers = |version: &str| -> Option<Vec<u32>> {
        version.split('.').map(|part| part.parse().ok()).collect()
    };
    matches!((numbers(version), numbers(than)), (Some(new), Some(old)) if new > old)
}

/// Download a file, whose address has to start with `from`, and check that it is the one that was
/// published. `progress` gets a number from
/// 0 to 1, and stops the download by returning `false`. Blocks.
pub fn download(
    from: &str,
    file: &File,
    path: &Path,
    progress: impl Fn(f64) -> bool,
) -> Result<(), Failure> {
    let fail = |text: &str| Err(Failure::Later(text.to_owned()));
    let Some(expected) = file
        .digest
        .as_deref()
        .and_then(|text| text.strip_prefix("sha256:"))
    else {
        return fail("the file cannot be checked");
    };
    if !file.url.starts_with(from) || file.size > LARGEST {
        return fail("the file is not where it should be");
    }
    let mut response = agent(!file.url.starts_with("http://127.0.0.1:"))
        .get(&file.url)
        .config()
        .timeout_global(Some(Duration::from_secs(3 * 60 * 60)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .call()
        .map_err(Failure::later)?;
    if response.status().as_u16() != 200 {
        return fail(&format!("HTTP {}", response.status().as_u16()));
    }
    let mut reader = response.body_mut().with_config().limit(LARGEST).reader();
    let mut output = std::fs::File::create(path).map_err(Failure::later)?;
    let mut sum = glib::Checksum::new(glib::ChecksumType::Sha256).expect("GLib has it");
    let mut buffer = vec![0; 128 * 1024];
    let mut done = 0;
    loop {
        let count = reader.read(&mut buffer).map_err(Failure::later)?;
        if count == 0 {
            break;
        }
        output.write_all(&buffer[..count]).map_err(Failure::later)?;
        sum.update(&buffer[..count]);
        done += count as u64;
        if !progress((done as f64 / file.size.max(1) as f64).min(1.0)) {
            return fail("canceled");
        }
    }
    output.sync_all().map_err(Failure::later)?;
    if sum.string().as_deref() != Some(expected) {
        return fail("the file did not arrive as it was published");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(is_newer("0.10.0", "0.9.9") && is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.2.0", "0.2.0") && !is_newer("0.1.9", "0.2.0"));
        assert!(!is_newer("nightly", "0.2.0") && !is_newer("0.3.0-beta", "0.2.0"));
    }
}
