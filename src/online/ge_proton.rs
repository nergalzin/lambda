//! The versions of GE-Proton, published in GitHub.

use std::env::consts::ARCH;

use gtk::glib;
use serde::Deserialize;

use super::releases::File;
use super::{Failure, Services, get_json};
use crate::proton::natural;

#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    /// Its folder, which is also how Steam calls it
    pub id: String,
    /// "GE-Proton11-20"
    pub tag: String,
    pub date: i64,
    pub file: File,
    /// Its author says in the title that it should not be used
    pub is_bad: bool,
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<File>,
}

/// The last ones that work in this computer, the newest first. Blocks.
pub fn versions(services: &Services) -> Result<Vec<Version>, Failure> {
    let answers: Vec<Answer> = get_json(&services.ge_proton, None)?;
    let mut versions: Vec<_> = answers.into_iter().filter_map(version).collect();
    versions.sort_by(|a, b| natural(&b.tag, &a.tag));
    Ok(versions)
}

fn version(answer: Answer) -> Option<Version> {
    if answer.draft || answer.prerelease {
        return None;
    }
    let tag = answer.tag_name;
    // The old ones have only one file, for x86_64
    let mut names = vec![format!("{tag}-{ARCH}")];
    if ARCH == "x86_64" {
        names.push(tag.clone());
    }
    let (id, file) = names.into_iter().find_map(|id| {
        let name = format!("{id}.tar.gz");
        let file = answer.assets.iter().find(|file| file.name == name)?;
        Some((id, file.clone()))
    })?;
    // It names a folder
    if id.starts_with('.') || id.contains('/') {
        return None;
    }
    let title = answer.name.unwrap_or_default().to_lowercase();
    let date = answer.published_at.and_then(|date| {
        let date = glib::DateTime::from_iso8601(&date, None).ok()?;
        Some(date.to_unix())
    });
    Some(Version {
        id,
        tag,
        date: date.unwrap_or(0),
        file,
        is_bad: ["do not use", "don't use", "bugged", "broken"]
            .iter()
            .any(|words| title.contains(words)),
    })
}

/// The version to offer: the newest good one, when it is newer than all of these ids.
pub fn newer<'a>(versions: &'a [Version], installed: &[&str]) -> Option<&'a Version> {
    let newest = versions.iter().find(|version| !version.is_bad)?;
    let is_older = |id: &&str| {
        let tag = id.strip_suffix(&format!("-{ARCH}")).unwrap_or(id);
        natural(tag, &newest.tag).is_lt()
    };
    let mut ours = installed.iter().filter(|id| id.starts_with("GE-Proton"));
    ours.all(is_older).then_some(newest)
}
