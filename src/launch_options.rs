//! The launch options of the games of Steam, which it keeps in `localconfig.vdf`.
//!
//! Steam reads that file when it opens and writes it when it closes, so it can only be changed
//! while Steam is closed. Everything else in the file stays as it was, byte by byte.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use gtk::glib;

use crate::host;

const APPS: [&str; 5] = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"];
const KEY: &str = "LaunchOptions";
/// What the number of an account in `userdata` has to add to be its Steam ID
const FIRST_ID: u64 = 76_561_197_960_265_728;

/// When it can't be known, it may be: writing then would lose the change. Blocks a little.
pub fn is_steam_running() -> bool {
    let status = host::command("pgrep", &glib::home_dir())
        .args(["-x", "steam"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    // 1 is "nothing was found"
    !status.is_ok_and(|status| status.code() == Some(1))
}

/// `folder` is the one of Steam.
pub fn read(folder: &Path, app: &str) -> io::Result<Option<String>> {
    Ok(Config::parse(&fs::read(file(folder)?)?, app)?.value)
}

/// Returns what there was. The file as it was stays beside it, in `localconfig.vdf.lambda-backup`.
pub fn write(folder: &Path, app: &str, options: Option<&str>) -> io::Result<Option<String>> {
    let path = fs::canonicalize(file(folder)?)?;
    let bytes = fs::read(&path)?;
    let config = Config::parse(&bytes, app)?;
    let new = config.with(app, options)?;
    // What Steam is going to read has to be exactly this
    if Config::parse(&new, app)?.value.as_deref() != options {
        return Err(unknown());
    }
    let mut backup = path.clone().into_os_string();
    backup.push(".lambda-backup");
    fs::copy(&path, backup)?;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or_else(unknown)?)?;
    file.write_all(&new)?;
    file.as_file()
        .set_permissions(fs::metadata(&path)?.permissions())?;
    file.as_file().sync_all()?;
    file.persist(&path)?;
    Ok(config.value)
}

fn unknown() -> io::Error {
    io::Error::other("the settings of Steam are not as expected")
}

/// The settings of the account that is used. With many and no way to know, none: the others may
/// be of other people.
fn file(folder: &Path) -> io::Result<PathBuf> {
    let mut accounts: Vec<_> = fs::read_dir(folder.join("userdata"))?
        .flatten()
        .filter_map(|entry| {
            let id: u64 = entry.file_name().to_str()?.parse().ok()?;
            let file = entry.path().join("config/localconfig.vdf");
            (id != 0 && file.is_file()).then_some((id, file))
        })
        .collect();
    if accounts.len() > 1 {
        let last = last_account(&fs::read(folder.join("config/loginusers.vdf"))?);
        accounts.retain(|(id, _)| Some(id + FIRST_ID) == last);
    }
    match accounts.pop() {
        Some((_, file)) => Ok(file),
        None => Err(io::Error::other("the account of Steam was not found")),
    }
}

fn last_account(bytes: &[u8]) -> Option<u64> {
    let mut last = None;
    walk(bytes, |section, _, line| {
        if let ([_, id], Line::Value(key, value)) = (section, line)
            && key.eq_ignore_ascii_case("MostRecent")
            && value == "1"
        {
            last = id.parse().ok();
        }
    })
    .ok()?;
    last
}

enum Line {
    Value(String, String),
    End,
}

/// Goes over the values and the ends of the sections, with the names of the sections they are in
/// and the number of the line.
fn walk(bytes: &[u8], mut found: impl FnMut(&[String], usize, Line)) -> io::Result<()> {
    let mut sections = Vec::new();
    let mut name = None;
    for (number, line) in bytes.split(|byte| *byte == b'\n').enumerate() {
        let line = String::from_utf8_lossy(line);
        match line.trim() {
            "" => {}
            "{" => sections.push(name.take().ok_or_else(unknown)?),
            "}" => {
                found(&sections, number, Line::End);
                sections.pop().ok_or_else(unknown)?;
            }
            line => {
                let (key, rest) = quoted(line).ok_or_else(unknown)?;
                if rest.trim().is_empty() {
                    name = Some(key);
                } else {
                    let (value, _) = quoted(rest).ok_or_else(unknown)?;
                    found(&sections, number, Line::Value(key, value));
                }
            }
        }
    }
    if sections.is_empty() {
        Ok(())
    } else {
        Err(unknown())
    }
}

/// The text between the first quotes, and what is after it.
fn quoted(line: &str) -> Option<(String, &str)> {
    let line = line.trim_start().strip_prefix('"')?;
    let mut text = String::new();
    let mut characters = line.char_indices();
    while let Some((position, character)) = characters.next() {
        match character {
            '"' => return Some((text, &line[position + 1..])),
            '\\' => text.push(match characters.next()?.1 {
                'n' => '\n',
                't' => '\t',
                other => other,
            }),
            other => text.push(other),
        }
    }
    None
}

fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

struct Config<'a> {
    lines: Vec<&'a [u8]>,
    value: Option<String>,
    /// The line of the value, of the end of the app, and of the end of all of them
    value_line: Option<usize>,
    app_end: Option<usize>,
    apps_end: Option<usize>,
}

impl<'a> Config<'a> {
    fn parse(bytes: &'a [u8], app: &str) -> io::Result<Self> {
        let mut config = Self {
            lines: bytes.split(|byte| *byte == b'\n').collect(),
            value: None,
            value_line: None,
            app_end: None,
            apps_end: None,
        };
        walk(bytes, |sections, number, line| {
            let Some((apps, rest)) = sections.split_at_checked(APPS.len()) else {
                return;
            };
            if !apps
                .iter()
                .zip(APPS)
                .all(|(name, expected)| name.eq_ignore_ascii_case(expected))
            {
                return;
            }
            match (rest, line) {
                ([], Line::End) => config.apps_end = Some(number),
                ([id], Line::End) if id == app => config.app_end = Some(number),
                ([id], Line::Value(key, value)) if id == app && key.eq_ignore_ascii_case(KEY) => {
                    config.value = Some(value);
                    config.value_line = Some(number);
                }
                _ => {}
            }
        })?;
        Ok(config)
    }

    fn with(&self, app: &str, options: Option<&str>) -> io::Result<Vec<u8>> {
        let mut lines = self.lines.clone();
        let line =
            options.map(|options| format!("\t\t\t\t\t\t\"{KEY}\"\t\t\"{}\"", escaped(options)));
        let section;
        match (&line, self.value_line, self.app_end) {
            (Some(line), Some(place), _) => lines[place] = line.as_bytes(),
            (Some(line), None, Some(end)) => lines.insert(end, line.as_bytes()),
            (Some(line), None, None) => {
                section = format!("\t\t\t\t\t\"{app}\"\n\t\t\t\t\t{{\n{line}\n\t\t\t\t\t}}");
                lines.insert(self.apps_end.ok_or_else(unknown)?, section.as_bytes());
            }
            (None, Some(place), _) => {
                lines.remove(place);
            }
            (None, None, _) => {}
        }
        Ok(lines.join(&b'\n'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a name that is not UTF-8, which Steam cuts anywhere.
    fn config() -> Vec<u8> {
        let mut bytes =
            b"\"UserLocalConfigStore\"\n{\n\t\"friends\"\n\t{\n\t\t\"name\"\t\t\"a\xc3\"\n\t}\n"
                .to_vec();
        bytes.extend_from_slice(
            br#"	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"apps"
				{
					"620"
					{
						"LaunchOptions"		"A=\"b;c\" %command% \\x"
						"Playtime"		"5"
						"cloud"
						{
							"LaunchOptions"		"not this one"
						}
					}
					"7"
					{
						"Playtime"		"6"
					}
				}
				"LaunchOptions"		"nor this one"
			}
		}
	}
}
"#,
        );
        bytes
    }

    fn steam(accounts: &[u64]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for id in accounts {
            let account = folder.path().join(format!("userdata/{id}/config"));
            fs::create_dir_all(&account).unwrap();
            fs::write(account.join("localconfig.vdf"), config()).unwrap();
        }
        folder
    }

    #[test]
    fn only_the_launch_options_change() {
        let steam = steam(&[5]);
        let (folder, file) = (steam.path(), file(steam.path()).unwrap());
        let old = "A=\"b;c\" %command% \\x";
        assert_eq!(read(folder, "620").unwrap().as_deref(), Some(old));
        let new = "WINEDLLOVERRIDES=\"d3d9=n,b\" %command% C:\\a\n-b";
        assert_eq!(
            write(folder, "620", Some(new)).unwrap().as_deref(),
            Some(old)
        );
        assert_eq!(read(folder, "620").unwrap().as_deref(), Some(new));
        let backup = file.with_file_name("localconfig.vdf.lambda-backup");
        assert_eq!(fs::read(backup).unwrap(), config());
        // And back, as it was
        write(folder, "620", Some(old)).unwrap();
        assert_eq!(fs::read(&file).unwrap(), config());
        // A game without them, and one Steam does not know
        for app in ["7", "99"] {
            assert_eq!(write(folder, app, Some("-dx11")).unwrap(), None);
            assert_eq!(read(folder, app).unwrap().as_deref(), Some("-dx11"));
            assert_eq!(read(folder, "620").unwrap().as_deref(), Some(old));
        }
        write(folder, "7", None).unwrap();
        assert_eq!(read(folder, "7").unwrap(), None);
    }

    #[test]
    fn a_file_that_is_not_understood_is_not_touched() {
        let steam = steam(&[5]);
        let file = file(steam.path()).unwrap();
        let whole = config();
        for bytes in [&b""[..], &whole[..whole.len() - 3], b"\"a\n{\n}\n", b"}\n"] {
            fs::write(&file, bytes).unwrap();
            assert!(write(steam.path(), "620", Some("-a")).is_err());
            assert_eq!(fs::read(&file).unwrap(), bytes);
        }
    }

    #[test]
    fn the_account_that_is_used() {
        let steam = steam(&[0, 5, 6]);
        assert!(read(steam.path(), "620").is_err(), "it can't be known");
        fs::create_dir(steam.path().join("config")).unwrap();
        let user = |id, recent| {
            format!(
                "\t\"{}\"\n\t{{\n\t\t\"MostRecent\"\t\t\"{recent}\"\n\t}}\n",
                FIRST_ID + id
            )
        };
        let users = format!("\"users\"\n{{\n{}{}}}\n", user(5, 0), user(6, 1));
        fs::write(steam.path().join("config/loginusers.vdf"), users).unwrap();
        assert!(
            file(steam.path())
                .unwrap()
                .ends_with("6/config/localconfig.vdf")
        );
    }
}
