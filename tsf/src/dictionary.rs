// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The character table: `data\cdy_bopomofo.cin` next to the DLL, with the user's
//! `%APPDATA%\CDY_BOPOMOFO\order-overrides.txt` applied on top. Problems are logged and
//! never stop typing.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::SystemTime;

use cdy_bopomofo_engine::dict::CinDict;

use crate::com;

/// Shared by every text service in the process, with the overrides file's modification
/// time it was loaded with; reloaded when the file changes (the settings window saves it).
static SHARED: Mutex<(Weak<CinDict>, Option<SystemTime>)> = Mutex::new((Weak::new(), None));

fn overrides_stamp() -> Option<SystemTime> {
    let path = user_overrides_path()?;
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The current dictionary (one stat of the overrides file when already loaded).
pub fn shared() -> Arc<CinDict> {
    let stamp = overrides_stamp();
    let mut slot = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dict) = slot.0.upgrade() {
        if slot.1 == stamp {
            return dict;
        }
    }
    let overrides = user_overrides_path();
    let dict = Arc::new(with_overrides(table(), overrides.as_deref()));
    *slot = (Arc::downgrade(&dict), stamp);
    dict
}

/// `data\cdy_bopomofo.cin` next to the DLL.
pub fn table_path() -> Option<PathBuf> {
    com::module_dir().map(|dir| dir.join("data").join("cdy_bopomofo.cin"))
}

/// The table alone (the 預設 order the settings window restores to).
pub fn load_table() -> CinDict {
    table()
}

/// The table as first read in this process. It is kept for the life of the process: an
/// upgrade removes the old version's folder while running applications still use the old
/// DLL, and reading the table again from there would leave them with nothing to type.
static TABLE: Mutex<Option<CinDict>> = Mutex::new(None);

fn table() -> CinDict {
    let mut slot = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(table) = slot.as_ref() {
        return table.clone();
    }
    let Some(path) = table_path() else {
        com::error("cannot find the DLL's folder");
        return CinDict::default();
    };
    let found = if path.exists() {
        Some(path.clone())
    } else {
        newest_sibling_table(&path)
    };
    let Some(found) = found else {
        com::error(&format!(
            "cannot load {}: no .cin table found",
            path.display()
        ));
        return CinDict::default();
    };
    match CinDict::load_files(&[found.as_path()]) {
        Ok(table) => {
            if found != path {
                com::warn(&format!(
                    "{} is gone (removed by an upgrade); using {}",
                    path.display(),
                    found.display()
                ));
            }
            *slot = Some(table.clone());
            table
        }
        Err(e) => {
            com::error(&format!("cannot load {}: {e}", found.display()));
            CinDict::default()
        }
    }
}

/// For `…\CDY_BOPOMOFO\<version>\data\cdy_bopomofo.cin` whose version folder is gone: the
/// same file in the highest version folder beside it.
fn newest_sibling_table(path: &Path) -> Option<PathBuf> {
    let version_dir = path.parent()?.parent()?;
    let root = version_dir.parent()?;
    let tail = path.strip_prefix(version_dir).ok()?;
    std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let version: Vec<u32> = name
                .split('.')
                .map(|p| p.parse().ok())
                .collect::<Option<_>>()?;
            let candidate = e.path().join(tail);
            candidate.exists().then_some((version, candidate))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, p)| p)
}

/// The user's overrides file, or the guide text when there is none yet.
pub fn read_overrides() -> String {
    user_overrides_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| t.trim_start_matches('\u{feff}').to_string())
        .unwrap_or_else(|| OVERRIDES_TEMPLATE.to_string())
}

/// Saves the user's overrides file (creating its folder).
pub fn write_overrides(text: &str) -> io::Result<()> {
    let path = user_overrides_path()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA is not set"))?;
    write_replacing(&path, text)
}

/// Writes `text` to a temporary file beside `path`, then renames it over `path`, so every
/// input method reloading the file sees either the old text or the new, never half of it.
fn write_replacing(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut f = std::fs::File::create(&tmp)?;
        io::Write::write_all(&mut f, text.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// `%APPDATA%\CDY_BOPOMOFO\order-overrides.txt`, the user's own character order.
pub fn user_overrides_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| {
        PathBuf::from(dir)
            .join("CDY_BOPOMOFO")
            .join("order-overrides.txt")
    })
}

const OVERRIDES_TEMPLATE: &str = "\
# CDY_BOPOMOFO 字序修正
#
# 兩種寫法：
#   注音 字 字 字 …      列出的字依序排在選單最前面，其餘的字照詞頻接在後面。
#   注音 = 字 字 字 …    整組取代：選單只有這些字，照這個順序（可刪除或新增字）。
# 設定視窗的「候選清單」會改寫這個檔案；存檔後下一個音就會套用。

";

/// The user's overrides applied on `dict` (problems are logged; the table stays usable).
fn with_overrides(mut dict: CinDict, overrides: Option<&Path>) -> CinDict {
    if let Some(path) = overrides {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                if let Err(e) = dict.apply_overrides(&text) {
                    com::warn(&format!("{} ignored: {e}", path.display()));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => com::warn(&format!("cannot read {}: {e}", path.display())),
        }
    }
    dict
}

#[cfg(test)]
mod tests {
    use super::*;
    use cdy_bopomofo_engine::dict::CandidateSource;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cdy-dict-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn saving_replaces_the_whole_file_and_leaves_no_temporary() {
        let dir = temp_dir("save");
        let path = dir.join("sub").join("o.txt");
        write_replacing(&path, "ㄊㄞˊ 抬 台\n").unwrap();
        write_replacing(&path, "ㄊㄞˊ 台\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "ㄊㄞˊ 台\n");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    const TABLE: &str = "%chardef begin\nw96 台\nw96 臺\nw96 抬\n%chardef end\n";

    #[test]
    fn user_overrides_apply_on_top() {
        let dir = temp_dir("ok");
        fs::write(dir.join("t.cin"), TABLE).unwrap();
        fs::write(dir.join("o.txt"), "ㄊㄞˊ 抬\n").unwrap();
        let d = load(Some(&dir.join("t.cin")), Some(&dir.join("o.txt")));
        assert_eq!(d.lookup("w96"), vec!["抬", "台", "臺"]);
    }

    #[test]
    fn bad_or_missing_overrides_keep_the_table() {
        let dir = temp_dir("bad");
        fs::write(dir.join("t.cin"), TABLE).unwrap();
        fs::write(dir.join("o.txt"), "ㄊㄞˊ 抬\nnot-bopomofo 字\n").unwrap();
        let d = load(Some(&dir.join("t.cin")), Some(&dir.join("o.txt")));
        assert_eq!(d.lookup("w96"), vec!["台", "臺", "抬"]);
        let d = load(Some(&dir.join("t.cin")), Some(&dir.join("missing.txt")));
        assert_eq!(d.lookup("w96").len(), 3);
    }

    /// The table at `table` with the overrides at `overrides`, read now.
    fn load(table: Option<&Path>, overrides: Option<&Path>) -> CinDict {
        let dict = table
            .and_then(|p| CinDict::load_files(&[p]).ok())
            .unwrap_or_default();
        with_overrides(dict, overrides)
    }

    #[test]
    fn a_removed_version_folder_falls_back_to_the_newest_one() {
        let root = temp_dir("versions");
        for v in ["0.1.0", "0.2.0", "0.10.0"] {
            fs::create_dir_all(root.join(v).join("data")).unwrap();
            fs::write(root.join(v).join("data").join("cdy_bopomofo.cin"), TABLE).unwrap();
        }
        fs::create_dir_all(root.join("logs")).unwrap();
        let gone = root.join("0.0.9").join("data").join("cdy_bopomofo.cin");
        assert_eq!(
            newest_sibling_table(&gone),
            Some(root.join("0.10.0").join("data").join("cdy_bopomofo.cin")),
            "0.10.0 is newer than 0.2.0"
        );
        assert_eq!(
            newest_sibling_table(&temp_dir("empty").join("x").join("data").join("t.cin")),
            None
        );
    }
}
