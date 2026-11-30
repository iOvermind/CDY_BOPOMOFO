# 第三方授權聲明 / Third-Party Notices

CDY_BOPOMOFO 本身採用 PolyForm Noncommercial License 1.0.0（見 [LICENSE](../LICENSE)）。
設定視窗的「版權聲明」頁也列出本專案、小麥注音資料與 windows-rs 的版權與完整條文（`tsf/src/credits.rs`）；字序參考沒有收錄任何內容，不在該頁列出。

以下第三方資料依其原授權條款提供，不受 PolyForm 條款限制：

## 小麥注音輸入法 (McBopomofo) 資料

- 來源：<https://github.com/openvanilla/McBopomofo>（`Source/Data/BPMFBase.txt`、`Source/Data/phrase.occ`、`Source/Data/BPMFPunctuations.txt`）
- 版本：見 [data/source/mcbopomofo/SOURCE.txt](../data/source/mcbopomofo/SOURCE.txt)
- 授權：MIT License，Copyright (c) 2011-2026 Mengjuei Hsieh et al.
- 完整條文：[data/source/mcbopomofo/LICENSE.txt](../data/source/mcbopomofo/LICENSE.txt)
- 用途：`data/cdy_bopomofo.cin` 的讀音與字序由此資料產生（再套用 `data/order-overrides.txt`）。
- 符號表：`engine/src/symbols.rs` 收錄 `Source/Data/BPMFPunctuations.txt` 中 `_punctuation_list` 的 217 個符號（commit `83bef8397287639eb321f25fe420a95f42303c72`，2026-11-30 取得，與字表資料同一版）；分類是本專案自己分的。本儲存庫不附這份檔案。

## 字序參考：傳統注音（OpenVanilla `bpmf.cin`）

- 來源：<https://github.com/openvanilla/openvanilla>（`DataTables/bpmf.cin`）
- 用途：產生字表時只借用它的字序，讓兩邊都有的字照它的先後排列；不收錄它的任何字或讀音，本儲存庫也不附這份檔案。

## windows-rs（Rust for Windows）

- 來源：<https://github.com/microsoft/windows-rs>
- 版本：`windows` / `windows-core` / `windows-implement` / `windows-interface` 0.58.0、`windows-result` 0.2.0、`windows-strings` 0.1.0、`windows-targets` / `windows_x86_64_gnu` 0.52.6（以 Cargo.lock 為準）
- 授權：MIT License 或 Apache License 2.0 擇一（`MIT OR Apache-2.0`），Copyright (c) Microsoft Corporation。本專案依 MIT 條款使用。
- 用途：`tsf/`（`cdy_bopomofo.dll`）呼叫 Windows API（TSF、COM、Direct2D、DirectWrite、DWM、登錄檔）所用的繫結，編譯進 DLL。

MIT 條文：

```text
MIT License

Copyright (c) Microsoft Corporation.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE
```
