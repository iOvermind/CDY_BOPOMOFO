// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! The 版權聲明 page's content: this project's license and the third-party material the DLL
//! carries, each with its full license text (MIT asks for it with every copy). Mirrors the
//! licensed entries of docs/THIRD_PARTY_NOTICES.md (the 字序 reference there includes
//! nothing and carries no license); the texts come from the repository's own files.

/// One entry on the 版權聲明 page.
pub struct Credit {
    pub name: &'static str,
    pub holder: &'static str,
    pub license: &'static str,
    pub purpose: &'static str,
    /// The full license text.
    pub text: &'static str,
}

pub const CREDITS: [Credit; 3] = [
    Credit {
        name: "《注音輸入法》(CDY_BOPOMOFO)",
        holder: "Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project",
        license: "PolyForm Noncommercial License 1.0.0",
        purpose: "可以自由使用、修改與分享，不能用於商業用途",
        text: include_str!("../../LICENSE"),
    },
    Credit {
        name: "小麥注音輸入法 (McBopomofo) 資料",
        holder: "Copyright (c) 2011-2026 Mengjuei Hsieh et al.",
        license: "MIT License",
        purpose: "字表的讀音與字序、符號表的符號",
        text: include_str!("../../data/source/mcbopomofo/LICENSE.txt"),
    },
    Credit {
        name: "windows-rs（Rust for Windows）",
        holder: "Copyright (c) Microsoft Corporation",
        license: "MIT License（依 MIT 或 Apache 2.0 擇一，本專案採 MIT）",
        purpose: "呼叫 Windows 輸入法、繪圖與登錄檔 API",
        text: WINDOWS_RS_MIT,
    },
];

const WINDOWS_RS_MIT: &str = "MIT License

Copyright (c) Microsoft Corporation.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the \"Software\"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mit_text_carries_its_holder() {
        for c in CREDITS.iter().filter(|c| c.license.starts_with("MIT")) {
            let holder = c.holder.trim_start_matches("Copyright (c) ");
            assert!(c.text.contains(holder), "{}", c.name);
            assert!(
                c.text.contains("Permission is hereby granted"),
                "{}",
                c.name
            );
        }
    }

    #[test]
    fn the_project_license_is_the_full_polyform_text() {
        let own = &CREDITS[0];
        assert!(own
            .text
            .starts_with("# PolyForm Noncommercial License 1.0.0"));
        assert!(own.text.contains("## Definitions"));
    }
}
