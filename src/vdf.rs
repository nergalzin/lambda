//! The settings files of Steam: a `"key"  "value"`, or the name of a section or a brace, per line.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

pub enum Line {
    /// With the number of the line of its name
    Start(usize),
    Value(String, String),
    End,
}

/// Goes over the sections and their values, with the names of the sections they are in and the
/// number of the line.
pub fn walk(bytes: &[u8], mut found: impl FnMut(&[String], usize, Line)) -> io::Result<()> {
    let mut sections = Vec::new();
    let mut name = None;
    // A value with many lines, like the controllers in `config.vdf`: where it starts, and its text
    let mut open: Option<(usize, String, String)> = None;
    for (number, line) in bytes.split(|byte| *byte == b'\n').enumerate() {
        let line = String::from_utf8_lossy(line);
        if let Some((start, key, mut text)) = open.take() {
            text.push('\n');
            text.push_str(&line);
            match quoted(&text) {
                Some((value, _)) => found(&sections, start, Line::Value(key, value)),
                None => open = Some((start, key, text)),
            }
            continue;
        }
        match line.trim() {
            "" => {}
            "{" => {
                let (section, start) = name.take().ok_or_else(unknown)?;
                sections.push(section);
                found(&sections, number, Line::Start(start));
            }
            "}" => {
                found(&sections, number, Line::End);
                sections.pop().ok_or_else(unknown)?;
            }
            line => {
                let (key, rest) = quoted(line).ok_or_else(unknown)?;
                if rest.trim().is_empty() {
                    name = Some((key, number));
                } else if let Some((value, _)) = quoted(rest) {
                    found(&sections, number, Line::Value(key, value));
                } else if rest.trim_start().starts_with('"') {
                    open = Some((number, key, rest.to_owned()));
                } else {
                    return Err(unknown());
                }
            }
        }
    }
    if sections.is_empty() && open.is_none() {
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

pub fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

pub fn unknown() -> io::Error {
    io::Error::other("the settings of Steam are not as expected")
}

/// Writes the whole file or nothing. As it was, it stays beside it, in `NAME.lambda-backup`.
pub fn replace(path: &Path, new: &[u8]) -> io::Result<()> {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".lambda-backup");
    fs::copy(path, backup)?;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or_else(unknown)?)?;
    file.write_all(new)?;
    file.as_file()
        .set_permissions(fs::metadata(path)?.permissions())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
