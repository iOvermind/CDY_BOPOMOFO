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
    let dict = Arc::new(load(table_path().as_deref(), overrides.as_deref()));
    *slot = (Arc::downgrade(&dict), stamp);
    dict
}

/// `data\cdy_bopomofo.cin` next to the DLL.
pub fn table_path() -> Option<PathBuf> {
    com::module_dir().map(|dir| dir.join("data").join("cdy_bopomofo.cin"))
}

/// The table alone (the 預設 order the settings window restores to).
pub fn load_table() -> CinDict {
    load(table_path().as_deref(), None)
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
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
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

fn load(table: Option<&Path>, overrides: Option<&Path>) -> CinDict {
    let mut dict = match table.map(|p| (p, CinDict::load_files(&[p]))) {
        Some((_, Ok(dict))) => dict,
        Some((path, Err(e))) => {
            com::log(&format!("cannot load {}: {e}", path.display()));
            CinDict::default()
        }
        None => {
            com::log("cannot find the DLL's folder");
            CinDict::default()
        }
    };
    if let Some(path) = overrides {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                if let Err(e) = dict.apply_overrides(&text) {
                    com::log(&format!("{} ignored: {e}", path.display()));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => com::log(&format!("cannot read {}: {e}", path.display())),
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

    #[test]
    fn missing_table_gives_an_empty_dictionary() {
        let dir = temp_dir("none");
        let d = load(Some(&dir.join("missing.cin")), None);
        assert!(d.is_empty());
    }
}
