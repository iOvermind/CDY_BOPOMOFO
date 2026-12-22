# 《注音輸入法》(CDY_BOPOMOFO) 開發者文件

> 這份文件給**要修改這個專案的人與 agent**。使用說明請看 [README.md](../README.md)。

---

## 1. 技術棧與系統需求

| 項目 | 版本 | 用途 |
| :--- | :--- | :--- |
| Rust（`stable-x86_64-pc-windows-gnu`，加 `i686-pc-windows-gnu` target） | 1.100 以上 | 全部程式碼：注音引擎、TSF 輸入法 DLL、字表產生器 |
| llvm-mingw | 20261202（`build.ps1` 自動下載並比對 SHA-256） | 32 位元 DLL 的連結器 |
| windows-rs（`windows`、`windows-core`） | 0.58 | 呼叫 Windows API（TSF、COM、Direct2D、DirectWrite、DWM、登錄檔） |
| PowerShell | Windows PowerShell 5.1 以上 | 建置與安裝腳本 |

**作業系統限制**：建置只支援 64 位元 Windows 10 以上；執行同上，64 位元與 32 位元程式都能用；介面依 Windows 11 設計。

---

## 2. 環境建置

1. 安裝 Rust（[rustup](https://rustup.rs/)），預設工具鏈選 `x86_64-pc-windows-gnu`：
   ```powershell
   rustup default stable-x86_64-pc-windows-gnu
   ```
   完成後 `rustup show active-toolchain` 應顯示 `stable-x86_64-pc-windows-gnu`。

2. 取得原始碼：
   ```powershell
   git clone https://github.com/iOvermind/CDY_BOPOMOFO.git
   ```
   完成後應看到 `Cargo.toml`、`engine/`、`tsf/`、`data/`。

3. 原始碼放在網路磁碟時，把 cargo 的輸出資料夾指到本機（見 §10）：
   ```powershell
   $env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\CDY_BOPOMOFO\target"
   ```

4. 跑一次測試確認環境：
   ```powershell
   cargo test --workspace
   ```
   完成後每個 crate 都應顯示 `test result: ok`。

---

## 3. 日常開發

**建置並打包**（release DLL、字表與安裝腳本放到 `%LOCALAPPDATA%\CDY_BOPOMOFO\stage`，並載入打包好的 DLL 測一次）：

```powershell
powershell -ExecutionPolicy Bypass -File install\build.ps1
```

**安裝到這台電腦**（會要求系統管理員權限）：

```powershell
powershell -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\CDY_BOPOMOFO\stage\install.ps1"
```

**修改後如何反映**：每次都要重新建置與安裝。DLL 載入在每個打字的程式裡，已經開著的程式要關掉重開才會用新版；安裝腳本會把還在使用中的舊 DLL 改名成 `*.old`，下次安裝時清掉。

**不安裝直接開設定視窗**（用 debug 版 DLL；字表要放在 DLL 旁的 `data\`）：

```powershell
cargo build -p cdy-bopomofo-tsf
Copy-Item data\cdy_bopomofo.cin "$env:CARGO_TARGET_DIR\debug\data\" -Force
rundll32.exe "$env:CARGO_TARGET_DIR\debug\cdy_bopomofo.dll",OpenSettings
```

**看候選清單與提示的畫面**（把截圖存成 BMP，不需要安裝）：

```powershell
$env:CDY_PREVIEW_DIR = "$env:TEMP\cdy-preview"
cargo test -p cdy-bopomofo-tsf preview -- --ignored
```

**除錯**：DLL 把事件與錯誤寫到 `%LOCALAPPDATA%\CDY_BOPOMOFO\debug.log`，每行開頭是時間戳記、程式名稱與行程編號。COM 與視窗的每個進入點都包了 `com::guard`，panic 會記進這個檔，而不會讓打字的程式當掉。

**重新產生字表**：見 §5 的「字表怎麼產生」。

---

## 4. 目錄結構

```text
CDY_BOPOMOFO/
├─ engine/              注音引擎：大千鍵盤、音節組字、候選清單與符號表的狀態；不碰 Windows
├─ tsf/                 Windows 輸入法 DLL（cdy_bopomofo.dll）
│  ├─ src/              TSF text service、介面繪製、設定視窗、安裝登錄
│  └─ tests/dll.rs      像 COM 與 TSF 一樣載入建好的 DLL 來測
├─ dict-builder/        從小麥注音資料產生字表的指令
├─ data/
│  ├─ cdy_bopomofo.cin  產生好的字表，隨輸入法安裝
│  ├─ order-overrides.txt  內建的字序修正
│  └─ source/mcbopomofo/   小麥注音的原始資料與授權
├─ install/             build.ps1、install.ps1、uninstall.ps1（開發用）；package.ps1、cdy_bopomofo.wxs（MSI）；gcc_stub.c（32 位元版的連結用）
├─ release/             package.ps1 產出的發佈產物（不進版控）
├─ .impeccable/design.json  DESIGN.md 的 sidecar（色階、陰影、元件預覽），由 impeccable 產生
├─ docs/
│  ├─ PRODUCT.md        為誰做、為什麼做
│  ├─ DESIGN.md         介面長什麼樣：色彩、字級、間距、元件
│  ├─ DEVELOPER.md      怎麼改它（本文件）
│  ├─ GLOSSARY.md       名詞表
│  ├─ CHANGELOG.md      每一版變了什麼
│  ├─ THIRD_PARTY_NOTICES.md  第三方資料與程式庫的授權聲明
│  ├─ agents/           agent 的工作設定（issue tracker、triage 標籤、領域文件位置）
│  └─ rules/            文件與發佈規範的副本
├─ github.bat、github.sh  用 SSH 推送與拉取的小工具
├─ README.md            怎麼用它
├─ CLAUDE.md            agent 的入口
└─ LICENSE              授權全文
```

---

## 5. 架構與關鍵設計決策

### 模組職責

| 模組 | 職責 | 介面（入口檔） | 接縫／轉接器 | 依賴 |
| :--- | :--- | :--- | :--- | :--- |
| `engine` | 按鍵 → 組字 → 候選清單 → 送出的狀態機 | `engine/src/engine.rs`：`Engine::process_key` 回傳要對文件與畫面做的事；`dict.rs` 的 `CandidateSource` | `CandidateSource`：正式用 `CinDict`，測試用小字表字串 | 無 |
| `tsf` 的 `service` | 把 TSF 的按鍵與文件呼叫轉給引擎，再把結果套到文件與畫面 | `tsf/src/service.rs` | 無 | `engine`、介面各模組 |
| `tsf` 的介面（`candidate_window`、`toast`、`langbar`、`popup`、`theme`、`layout`） | 候選清單、中/英提示、工作列圖示的繪製與版面；「注」圖示（`langbar.rs` 畫方塊，`WriteIcon` 存成 `.ico`） | `layout.rs` 的純函式算版面；`popup.rs` 的 `Graphics` 畫 | 版面是純函式，可直接測；繪製用 `preview` 測試截圖 | Direct2D、DirectWrite |
| `tsf` 的設定（`settings`、`order`、`settings_window`、`backup`、`credits`） | 設定視窗與它讀寫的設定；設定檔的匯出／匯入（`backup.rs`）；「版權聲明」頁的內容 | `settings.rs` 的 `Settings::load/save`；`order.rs` 的 `OrderModel`；`settings_window.rs` 的 `launch` 與 `OpenSettings`；`credits.rs` 的 `CREDITS`（新增第三方資料時與 `THIRD_PARTY_NOTICES.md` 一起改，條文用 `include_str!` 讀儲存庫裡的授權檔） | `OrderModel` 是純資料模型，測試不碰檔案；`State::with_model` 讓視窗狀態不寫入檔案 | `dictionary` |
| `tsf` 的 `dictionary` | 載入字表與使用者的字序修正，檔案改了就重載 | `dictionary.rs` 的 `shared()` | 無 | `engine` |
| `tsf` 的 `com`、`register` | DLL 匯出、class factory、安裝登錄 | `com.rs`、`register.rs` | `tests/dll.rs` 從外面載入 DLL 測 | Windows COM |
| `tsf` 的 `setup_ui` | MSI 的安裝視窗（EmbeddedUI） | `setup_ui.rs` 的 `InitializeEmbeddedUI`／`EmbeddedUIHandler`／`ShutdownEmbeddedUI` | 畫面由純函式 `view()` 決定，可直接測；`PreviewSetup` 不安裝就能看畫面 | Windows Installer、`popup` |
| `dict-builder` | 產生字表 | `dict-builder/src/main.rs` | 無 | `engine` |

依賴方向：`engine` 不依賴 Windows 也不依賴其他模組；`tsf` 只透過 `Engine` 與 `CandidateSource` 使用引擎。

### 模組介面

| 介面 | 提供者 | 使用者 | 說明 |
| :--- | :--- | :--- | :--- |
| 字表 `.cin` | `dict-builder` | `tsf` 的 `dictionary` | `%chardef begin` 到 `%chardef end` 之間每行「大千碼 字」，同一讀音的字依字序排列 |
| `order-overrides.txt` | 開發者（`data/`）、設定視窗（`%APPDATA%\CDY_BOPOMOFO\`） | `dict-builder`、`dictionary` | 每行「讀音 字 字 …」把列出的字排最前面；「讀音 = 字 字 …」整組取代 |
| `HKCU\Software\CDY_BOPOMOFO` | 設定視窗 | 每個載入 DLL 的程式 | DWORD `ColorMode`（0 跟隨系統、1 淺色、2 深色）、`CandidateSize`（0–2）、`ShiftToggle`（0/1）、`AccentColor`（0 跟隨 Windows、`0x01RRGGBB` 自訂色）、`SelectionKeys`（每頁幾個：9 或 10）、`PopupOpacity`／`WindowOpacity`（50–90），每次用到時讀取；選字鍵在下一個音開始前才套用。設定視窗自己的位置另存在 `SettingsLeft`／`SettingsTop`／`SettingsRight`／`SettingsBottom`／`SettingsMaximized`，不進設定檔 |
| `rundll32 cdy_bopomofo.dll,OpenSettings` | `settings_window` | 工作列右鍵選單、開始功能表的「注音輸入法設定」、`ITfFnConfigure::Show` | 開設定視窗；已經開著就把它帶到前面 |
| `rundll32 cdy_bopomofo.dll,WriteIcon <資料夾>` | `langbar` | `build.ps1` | 把「注」圖示（預設輔色，16–256px）寫成 `<資料夾>\cdy_bopomofo.ico` |

### 字表怎麼產生

字表是產生出來的，**禁止**手改 `data/cdy_bopomofo.cin`。步驟：

1. 小麥注音的單字讀音表排出初始順序，依單字詞頻由高到低排。
2. 給了參考字序（傳統注音 `bpmf.cin`）時，兩邊都有的字照它的先後排，只有我們有的字留在原位，它多出來的字不加。
3. 套用 `data/order-overrides.txt`。

```powershell
cargo run -p cdy-bopomofo-dict-builder -- data\source\mcbopomofo\BPMFBase.txt data\source\mcbopomofo\phrase.occ data\order-overrides.txt data\cdy_bopomofo.cin <bpmf.cin 的路徑>
```

`bpmf.cin` 不放在本儲存庫。目前的字表是用 [PIME](https://github.com/EasyIME/PIME) 的 `python/cinbase/cin/bpmf.cin` 產生的；省略這個參數就不套用參考字序。

### 關鍵決策

#### 自己寫 TSF 輸入法，介面原生繪製

- **決定**：用 Rust 直接實作 TSF text service，候選清單、提示與設定視窗都用 Direct2D／DirectWrite 自己畫。
- **理由**：DLL 會載入每一個打字的程式，介面必須輕、快、不搶焦點；使用者也明確選擇不用 WebView。
- **代價**：沒有現成的控制項。文字框、捲動、拖曳、游標都要自己做（見 `settings_window.rs`）。

#### 設定視窗在獨立的行程裡跑

- **決定**：設定視窗由 `rundll32` 執行 DLL 的 `OpenSettings` 開啟，不在打字的程式裡開視窗。
- **理由**：打字的程式可能是任何程式，包括沙箱裡的 Store 程式；在裡面開一個大視窗會拖慢它，視窗也會跟著它關掉。
- **代價**：設定要靠登錄檔與 `order-overrides.txt` 傳給各個程式。各程式在下一次用到時重讀，不是即時推送。

#### windows-rs 停在 0.58

- **決定**：`windows` 與 `windows-core` 固定在 0.58。
- **理由**：0.58 是最後一版在 gnu 工具鏈上用內附 import library 連結的版本；0.61 起改用 raw-dylib，需要 rustup 不提供的 `dlltool` 與 `as`。
- **代價**：用不到之後版本的 API 與修正。

#### 32 位元版用 llvm-mingw 連結

- **決定**：32 位元 DLL 用 `i686-pc-windows-gnu` target 編譯，連結器用 llvm-mingw（`build.ps1` 下載固定版本並比對 SHA-256），它的 libunwind 改名成 `libgcc_eh.a`，`install/gcc_stub.c` 編成 `libgcc.a`。
- **理由**：Windows 只把和程式同位元的輸入法載進程式，32 位元程式（老遊戲）需要 32 位元 DLL。Rust 不再提供 32 位元的 GNU 主機工具鏈；i686 target 需要 DWARF 例外處理的連結器（`panic = "unwind"` 要靠它），常見的 mingw-w64 i686 多是 SJLJ，連結不起來。llvm-mingw 是 DWARF 加 libunwind。Rust 的 i686 啟動物件會呼叫 libgcc 的 `__register_frame_info`／`__deregister_frame_info`，libunwind 自己掃描模組找 `.eh_frame`，所以這兩個函式什麼都不做。
- **代價**：多一個外部工具；`tests/dll.rs` 是 64 位元測試程式，載入不了 32 位元 DLL，`build.ps1` 只檢查它是 32 位元檔案且有登錄用的匯出。32 位元 DLL 只登錄 COM 類別（Windows 存在登錄檔的 32 位元區），鍵盤設定檔是兩份共用的一份，由 64 位元版登錄與移除，免得先移除 32 位元版時把輸入法整個從鍵盤清單拿掉。

#### panic 一律在進入點攔下

- **決定**：release 設定 `panic = "unwind"`，每個 COM 與視窗進入點都包 `com::guard`。
- **理由**：DLL 在別人的程式裡跑，panic 不能讓那個程式當掉。
- **代價**：不能用 `panic = "abort"` 縮小 DLL。

---

## 6. 測試

```powershell
cargo test --workspace
```

| 分類 | 涵蓋範圍 | 備註 |
| :--- | :--- | :--- |
| 單元 | 引擎的按鍵與組字、字表解析與字序修正、版面計算、選單、設定、`OrderModel`、設定視窗的文字框與狀態、字表產生 | 各檔案底部的 `mod tests` |
| 整合 | `tsf/tests/dll.rs`：載入 DLL、檢查匯出、class factory、text service 介面、在真的 TSF thread manager 上啟用 | 設 `CDY_DLL` 可測指定的 DLL，`build.ps1` 用它測打包好的檔案 |
| 畫面 | `tsf/src/preview.rs`：把候選清單與提示截成 BMP | 預設略過，見 §3 |

**已約定的接縫**

| 接縫 | 抓得到 | 抓不到 |
| :--- | :--- | :--- |
| `engine` 的 `Engine::process_key` | 按鍵行為、選單內容、翻頁、送出的字 | TSF 文件實際被怎麼改 |
| `layout` 的純函式 | 選單大小、位置、超出螢幕時的處理 | 實際畫出來的樣子 |
| `order` 的 `OrderModel` | 字序的移動、新增、刪除、還原，以及寫出的檔案內容 | 視窗上的拖曳與點擊 |
| `tests/dll.rs` | DLL 能不能被 COM 與 TSF 載入與啟用 | 在真實程式裡打字 |

修 bug 先寫一個重現它的失敗測試；純邏輯模組測試先行（見 rules/DEVELOPER_RULES.md §4.11）。

**會被略過的測試**

- `installed_profile_activates_through_tsf`：這台電腦沒有安裝 CDY_BOPOMOFO 時略過，輸出顯示 `skipped: CDY_BOPOMOFO is not installed on this PC`；裝了但目前使用者的鍵盤清單裡沒有它（在 Windows 設定按過「移除」）時也略過，輸出 `skipped: CDY_BOPOMOFO is not in this user's keyboard list`。兩者測試本身仍算通過。
- `preview`：標了 `#[ignore]`，輸出顯示 `ignored`；要跑時加 `--ignored` 並設 `CDY_PREVIEW_DIR`。

---

## 7. 建置與產物

**開發用的建置與安裝**

```powershell
powershell -ExecutionPolicy Bypass -File install\build.ps1
powershell -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\CDY_BOPOMOFO\stage\install.ps1"
```

`build.ps1` 把下列檔案放在 `%LOCALAPPDATA%\CDY_BOPOMOFO\stage`，並載入打包好的 DLL 跑 `tsf/tests/dll.rs`：

| 檔案 | 用途 |
| :--- | :--- |
| `cdy_bopomofo.dll` | 輸入法本體（64 位元） |
| `x86\cdy_bopomofo.dll`、`x86\data\cdy_bopomofo.cin` | 給 32 位元程式的輸入法本體與它旁邊的字表；只登錄自己的 COM 類別，鍵盤設定檔與分類由 64 位元版負責 |
| `cdy_bopomofo.ico` | 「注」圖示，由 DLL 的 `WriteIcon` 產生 |
| `data\cdy_bopomofo.cin` | 字表 |
| `install.ps1` | 安裝到 `%ProgramFiles%\CDY_BOPOMOFO` 並登錄 |
| `uninstall.ps1` | 取消登錄並移除 |

`install.ps1` 與 MSI 裝在同一個資料夾但版面不同，**不要混用**：從 `install.ps1` 換到 MSI 前先跑 `uninstall.ps1`，反之先從 Windows 設定解除安裝 MSI。

**發佈產物**

```powershell
powershell -ExecutionPolicy Bypass -File install\package.ps1
```

它先跑 `build.ps1`，再用 WiX 5 依 `install\cdy_bopomofo.wxs` 打包，產物放在 `release\`（不進版控）：

| 產物 | 形式 | 用途 |
| :--- | :--- | :--- |
| `cdy_bopomofo_v<版本號>.msi` | 安裝程式（只有這一種產物，檔名省略形式標記） | 安裝、升級、從 Windows 設定解除安裝 |
| `cdy_bopomofo_v<版本號>_sha256sums.txt` | 校驗碼 | 對照下載的 MSI |

- **沒有 portable**：輸入法必須在 `HKLM` 登錄 COM 與 TSF 才會被 Windows 載入，無法免安裝執行。
- **WiX**：第一次執行時從 nuget.org 下載 `wix` 5.0.2 套件到 `%LOCALAPPDATA%\CDY_BOPOMOFO\tools`，比對寫在 `package.ps1` 的 SHA-256 後才解開；用任何 .NET 6 以上的執行階段執行（不需要 .NET SDK）。刻意停在 WiX 5：6 以後的版本要另外同意維護費條款。
- **MSI 做的事**：檔案裝到 `%ProgramFiles%\CDY_BOPOMOFO\<版本號>\`（文件放在上一層），裝完以 `regsvr32` 登錄（登錄時把同資料夾的 `cdy_bopomofo.ico` 設成鍵盤清單的圖示），`x86\` 的 32 位元 DLL 再用 SysWOW64 的 `regsvr32` 登錄；移除前兩份都取消登錄；在開始功能表建立「注音輸入法設定」捷徑；替安裝者的 `%APPDATA%\CDY_BOPOMOFO` 開放 `ALL APPLICATION PACKAGES` 讀取。不開 Restart Manager、不要求重開機。解除安裝清單的發行者是 `Overmind`，圖示是 `ARPPRODUCTICON`（同一個 `.ico`）。固定電腦層級安裝（見已知陷阱「只裝給目前使用者」）。
- **安裝視窗**：MSI 的 EmbeddedUI 就是 `cdy_bopomofo.dll` 本身（`tsf/src/setup_ui.rs` 匯出 `InitializeEmbeddedUI`／`EmbeddedUIHandler`／`ShutdownEmbeddedUI`），完整介面（直接點兩下）先顯示歡迎頁；基本介面（`msiexec /x`、從 Windows 設定解除安裝，Windows 已經先問過「確定嗎」）直接從進度頁開始（`SupportBasicUI="yes"`，少了它這兩條路會跳出 Windows 自己的「檔案使用中」對話框，要使用者關掉一堆程式）；`/qn`（winget 的靜默安裝）不顯示任何視窗。要看畫面不用真的安裝：`rundll32 <dll>,PreviewSetup welcome`（另有 `upgrade`、`installed`、`working`、`done`、`failed`、`remove`）。視窗的訊息處理不可在按鈕處理中途直接取用自己的狀態以外的東西：`DestroyWindow` 會同步送回 `WM_DESTROY`，所以 `WM_DESTROY` 在借用視窗狀態之前就處理。
- **UpgradeCode** `16394E83-8F52-46C5-881E-121702B13B39` 永遠不改，升級靠它找到舊版。
- **未簽章**：README「常見問題」已說明 SmartScreen 警告與如何對照校驗碼。

**發佈步驟**（依 `rules/RELEASE_RULES.md` §3.2）：轉換 `CHANGELOG.md` → `package.ps1` → 實機安裝 MSI 試打 → `git tag -a v<版本號>` 並推送 → `gh release create` 附上兩個產物（1.0.0 前加 `--prerelease`，標題 `CDY_BOPOMOFO v<版本號> Pre-release`）→ 下載附件複驗校驗碼。

### 版本號

**單一來源**：`Cargo.toml` 的 `workspace.package.version`

| 位置 | 欄位 | 方式 |
| :--- | :--- | :--- |
| `Cargo.toml` | `workspace.package.version` | 手動（單一來源） |
| `engine/Cargo.toml`、`tsf/Cargo.toml`、`dict-builder/Cargo.toml` | `version.workspace = true` | 自動 |
| `Cargo.lock` | 各 crate 的 `version` | 自動 |
| MSI 的 `ProductVersion`、安裝子資料夾、產物檔名 | `package.ps1` 從 `Cargo.toml` 讀 | 自動 |

標為「自動」的位置不得手動修改。發佈前依 `rules/VERSION_RULES.md` §7 逐項核對。

---

## 8. 分支、commit 與 PR 慣例

- **主分支**：`main`
- **開分支**：功能或修正從 `main` 開，命名 `feature/<描述>`、`fix/<描述>`；只有一個人開發時可以直接在 `main` 上 commit。
- **commit 訊息**：第一行用繁體中文寫做了什麼，例如「設定視窗：新增候選清單頁」。

### 舊實作的保留

目前無。

---

## 9. 安全與敏感資料

### 9.1 機密不進版控

目前沒有任何金鑰、憑證或密碼；MSI 未簽章。`PIME/`（本機參考用的另一個專案）與 `target/` 由 `.gitignore` 排除。

### 9.2 權限最小化

| 要求的權限 | 為什麼需要 |
| :--- | :--- |
| 安裝與移除時要系統管理員權限 | 寫入 `%ProgramFiles%` 並在 `HKLM` 登錄 COM 與 TSF |
| 讀寫 `HKCU\Software\CDY_BOPOMOFO` | 存設定視窗的設定 |
| 讀寫 `%APPDATA%\CDY_BOPOMOFO\order-overrides.txt` | 使用者的字序修正；安裝時讓 Store 程式（`ALL APPLICATION PACKAGES`）也能讀 |

**刻意不要的權限**：DLL 不連網、不讀取打字內容以外的資料，也不記錄打了什麼字。

### 9.3 依賴來源與鎖檔

- 鎖檔：`Cargo.lock`，進版控。
- 安裝指令：`cargo build` 依 `Cargo.lock` 的版本建置；升級依賴時才改鎖檔。

### 9.4 破壞性操作的保護

| 操作 | 影響的資料 | 可回復機制 |
| :--- | :--- | :--- |
| 設定視窗改字序 | `%APPDATA%\CDY_BOPOMOFO\order-overrides.txt` | 只改被編輯的那個讀音的行，其他行原樣保留；每個讀音都可按「還原預設」 |
| 安裝新版 | `%ProgramFiles%\CDY_BOPOMOFO` 的 DLL 與字表 | 不動使用者的字序修正與設定；MSI 把每版裝在自己的子資料夾，使用中的舊版下次開機才刪；`install.ps1` 把使用中的舊 DLL 改名保留到下次安裝 |

---

## 10. 已知陷阱

#### 在網路磁碟上建置後執行失敗

- **症狀**：測試或 `rundll32` 載入 DLL 失敗，或 cargo 執行建好的程式時被拒絕。
- **原因**：Windows 不讓網路磁碟上的程式直接執行。
- **處置**：設 `CARGO_TARGET_DIR` 到本機資料夾（`build.ps1` 預設 `%LOCALAPPDATA%\CDY_BOPOMOFO\target`）。

#### git 在網路磁碟上拒絕操作

- **症狀**：`fatal: detected dubious ownership in repository at '//<主機>/<路徑>'`
- **原因**：網路共用資料夾的擁有者不是目前的使用者。
- **處置**：單次指令加 `-c safe.directory=<路徑>`，或照錯誤訊息把該路徑加進全域的 `safe.directory`。

#### 裝了新版，打字的程式還是舊的行為

- **症狀**：安裝成功，但某些程式的選單或設定沒有變。
- **原因**：已經開著的程式還載著舊的 DLL。
- **處置**：把那個程式關掉重開。

#### Windows 設定的鍵盤選項只有「移除」

- **症狀**：設定 > 時間與語言 > 語言與地區 > 語言選項 > 鍵盤，CDY_BOPOMOFO 旁的「…」只有「移除」，沒有選項。
- **原因**：Windows 11 的設定不載入第三方輸入法。哪些輸入法有「鍵盤選項」，是寫死在 `SettingsHandlers_Keyboard.dll` 裡的一張清單，只有微軟自己的輸入法（字串如 `0404:{B115690A-…}{B2F9C502-…}`，可用字串搜尋該檔確認），選項再開到各自的 `ms-settings:` 頁面。第三方輸入法怎麼登錄都不會出現。
- **處置**：無法從我們這邊解決。設定視窗的入口是工作列圖示的右鍵選單，和開始功能表的「注音輸入法設定」捷徑（MSI 安裝）。同一個檔案會讀輸入法登錄的圖示（`RegisterProfile` 的圖示檔），所以鍵盤清單裡的「注」圖示有效。

#### 只裝給目前使用者

- **症狀**：想讓安裝不需要系統管理員權限（不跳 UAC）。
- **原因**：TSF 只認 `HKLM\SOFTWARE\Microsoft\CTF\TIP` 底下登錄的輸入法；`HKCU` 的同名機碼只存每位使用者的啟用狀態。實測把輸入法整份登錄在 `HKCU`（含 `HKCU\Software\Classes\CLSID`），`ITfInputProcessorProfiles::EnumLanguageProfiles` 列不出它。另外，沙箱裡的程式（市集 App）讀不到使用者資料夾裡的 DLL。
- **處置**：MSI 固定是電腦層級安裝（`Scope="perMachine"`），需要一次 UAC；之後每位使用者自己在語言設定加入鍵盤。

#### 浮動視窗的 Acrylic 變成一片純色

- **症狀**：候選清單或中/英提示改用 `DWMWA_SYSTEMBACKDROP_TYPE`（`DWMSBT_TRANSIENTWINDOW`）後，背景是一片平的灰色，沒有模糊。
- **原因**：DWM 只在「作用中」的視窗畫系統材質，其他視窗一律畫替代的純色；浮動視窗刻意不取得焦點（`WS_EX_NOACTIVATE`），回應 `WM_NCACTIVATE` 假裝作用中也沒用。
- **處置**：浮動視窗改用 user32 未公開的 `SetWindowCompositionAttribute`（accent policy 4，Acrylic blur behind），見 `popup::enable_acrylic_blur`；執行時才用 `GetProcAddress` 找，找不到就維持不透明。設定視窗是一般視窗，用公開的 Acrylic（`popup::enable_backdrop`），所以它不在前景時也會變成純色，這是系統行為。兩者的染色底都要用 premultiplied alpha 的 render target 畫，文字改用灰階反鋸齒（ClearType 需要不透明的底）。

#### 安裝腳本的中文變成亂碼

- **症狀**：執行 `install.ps1` 後，「中文(台灣)」「注音輸入法」等字印成亂碼。
- **原因**：Windows PowerShell 5.1 讀沒有 BOM 的 `.ps1` 時用系統的 ANSI 字碼頁（cp950），不是 UTF-8。
- **處置**：含非 ASCII 字元的 `.ps1` 存成 **UTF-8 有 BOM**（文件「UTF-8 無 BOM」規定的例外）；`build.ps1` 一開始就檢查，沒有 BOM 就停止建置。

#### 在設定視窗打注音，選單跑到螢幕左上角

- **症狀**：在設定視窗的文字框打注音，螢幕左上角出現系統的組字小框，候選清單也跟著貼在那裡。
- **原因**：設定視窗是自己畫的視窗，不是 TSF 文字框，Windows 透過 IMM32 相容層（CUAS）轉接輸入法。這時輸入法問到的文字位置（`GetTextExt`）來自 IMM 的組字視窗位置；沒設定就是視窗左上角，而組字字串由系統預設的組字視窗畫。光放系統插入點（`SetCaretPos`）不夠。
- **處置**：`settings_window` 每次放插入點時，也用 `ImmSetCompositionWindow`／`ImmSetCandidateWindow` 設定組字位置。`WM_IME_STARTCOMPOSITION` 不交給 `DefWindowProc`，`WM_IME_COMPOSITION` 自己讀 `GCS_COMPSTR` 畫在文字框裡，`GCS_RESULTSTR` 照一般打字插入。

#### 升級或重裝後，開著的程式打不出字

- **症狀**：裝新版（或移除後再裝）後，已經開著的程式打注音沒有候選字；debug.log 有 `cannot load …\data\cdy_bopomofo.cin`，路徑是舊版的資料夾。
- **原因**：取消登錄時各程式裡的輸入法停用，碼表跟著釋放；重新登錄後，開著的程式沿用記憶體裡的舊 DLL，又到舊 DLL 旁邊讀碼表，但那個資料夾已經被升級或移除刪掉了。
- **處置**：`dictionary::table` 把第一次讀到的碼表留到程式結束，之後只重讀字序修正；第一次讀時若舊版資料夾已經不在，改讀同層版本號最大的資料夾（`newest_sibling_table`），並記一行 WARN。修正前的舊 DLL 沒有這個保護，只能重開那些程式或登出再登入。

#### 升級後，開著的程式開設定視窗出現「找不到指定的模組」

- **症狀**：升級後，從更新前就開著的程式的「中／英」圖示右鍵開設定，跳出 RunDLL 的「啟動 …\CDY_BOPOMOFO\<舊版本號>\cdy_bopomofo.dll 時發生問題，找不到指定的模組」。
- **原因**：設定視窗在自己的行程裡跑（`rundll32 <dll>,OpenSettings`）。開著的程式沿用記憶體裡的舊 DLL，若拿自己的路徑去啟動，指到的是已經被升級刪掉的舊版資料夾。
- **處置**：`settings_window::launch` 先用 `register::registered_dll` 讀登錄檔裡目前登錄的 DLL（32 位元 DLL 讀到的是登錄檔的 32 位元區，也就是 32 位元那份），檔案不在才退回自己的路徑。0.2.0 以前的舊 DLL 沒有這個保護，只能重開那些程式，或者登出再登入。

#### 打字快時少了注音（吃字）

- **症狀**：選完字後，下一個字的第一個注音不見；或畫面上留下 ㄅㄢ 這樣的注音文字，後面的聲調沒了。
- **原因**：應用程式自己結束組字時會呼叫 `OnCompositionTerminated`，而且可能比較晚才報「舊的那段」（我們送出字時自己結束的）。原本不論是哪一段都把引擎清空，連剛開始打的下一個音也一起丟掉，已經顯示的注音則變成普通文字留在文件裡。
- **處置**：`Service::composition_terminated` 只在被結束的正好是目前這段組字時才清空（用 IUnknown 比對是不是同一個物件）。debug.log 會記 `composition ended by the application: current=… typing=…`；按鍵被收下卻什麼都沒改變時記 `a key was ignored with …`（只記當時狀態，不記是哪個鍵）。

---

## 相關文件

- 使用說明：[README.md](../README.md)
- 產品事實：[PRODUCT.md](PRODUCT.md)
- 使用者介面規格：[DESIGN.md](DESIGN.md)
- 名詞表：[GLOSSARY.md](GLOSSARY.md)
- 變更紀錄：[CHANGELOG.md](CHANGELOG.md)
- 第三方授權聲明：[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
- 文件與發佈規範：[rules/](rules/)
