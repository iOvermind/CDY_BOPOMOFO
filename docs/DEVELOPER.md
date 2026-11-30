# 《注音輸入法》(CDY_BOPOMOFO) 開發者文件

> 這份文件給**要修改這個專案的人與 agent**。使用說明請看 [README.md](../README.md)。

---

## 1. 技術棧與系統需求

| 項目 | 版本 | 用途 |
| :--- | :--- | :--- |
| Rust（`stable-x86_64-pc-windows-gnu`） | 1.100 以上 | 全部程式碼：注音引擎、TSF 輸入法 DLL、字表產生器 |
| windows-rs（`windows`、`windows-core`） | 0.58 | 呼叫 Windows API（TSF、COM、Direct2D、DirectWrite、DWM、登錄檔） |
| PowerShell | Windows PowerShell 5.1 以上 | 建置與安裝腳本 |

**作業系統限制**：建置與執行都只支援 64 位元 Windows 10 以上；介面依 Windows 11 設計。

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

**看候選字選單與提示的畫面**（把截圖存成 BMP，不需要安裝）：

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
├─ engine/              注音引擎：大千鍵盤、音節組字、候選字選單的狀態；不碰 Windows
├─ tsf/                 Windows 輸入法 DLL（cdy_bopomofo.dll）
│  ├─ src/              TSF text service、介面繪製、設定視窗、安裝登錄
│  └─ tests/dll.rs      像 COM 與 TSF 一樣載入建好的 DLL 來測
├─ dict-builder/        從小麥注音資料產生字表的指令
├─ data/
│  ├─ cdy_bopomofo.cin  產生好的字表，隨輸入法安裝
│  ├─ order-overrides.txt  內建的字序修正
│  └─ source/mcbopomofo/   小麥注音的原始資料與授權
├─ install/             build.ps1、install.ps1、uninstall.ps1
├─ docs/
│  ├─ PRODUCT.md        為誰做、為什麼做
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
| `engine` | 按鍵 → 組字 → 候選字選單 → 送出的狀態機 | `engine/src/engine.rs`：`Engine::process_key` 回傳要對文件與畫面做的事；`dict.rs` 的 `CandidateSource` | `CandidateSource`：正式用 `CinDict`，測試用小字表字串 | 無 |
| `tsf` 的 `service` | 把 TSF 的按鍵與文件呼叫轉給引擎，再把結果套到文件與畫面 | `tsf/src/service.rs` | 無 | `engine`、介面各模組 |
| `tsf` 的介面（`candidate_window`、`toast`、`langbar`、`popup`、`theme`、`layout`） | 候選字選單、中/英提示、工作列圖示的繪製與版面 | `layout.rs` 的純函式算版面；`popup.rs` 的 `Graphics` 畫 | 版面是純函式，可直接測；繪製用 `preview` 測試截圖 | Direct2D、DirectWrite |
| `tsf` 的設定（`settings`、`order`、`settings_window`） | 設定視窗與它讀寫的設定 | `settings.rs` 的 `Settings::load/save`；`order.rs` 的 `OrderModel`；`settings_window.rs` 的 `launch` 與 `OpenSettings` | `OrderModel` 是純資料模型，測試不碰檔案；`State::with_model` 讓視窗狀態不寫入檔案 | `dictionary` |
| `tsf` 的 `dictionary` | 載入字表與使用者的字序修正，檔案改了就重載 | `dictionary.rs` 的 `shared()` | 無 | `engine` |
| `tsf` 的 `com`、`register` | DLL 匯出、class factory、安裝登錄 | `com.rs`、`register.rs` | `tests/dll.rs` 從外面載入 DLL 測 | Windows COM |
| `dict-builder` | 產生字表 | `dict-builder/src/main.rs` | 無 | `engine` |

依賴方向：`engine` 不依賴 Windows 也不依賴其他模組；`tsf` 只透過 `Engine` 與 `CandidateSource` 使用引擎。

### 模組介面

| 介面 | 提供者 | 使用者 | 說明 |
| :--- | :--- | :--- | :--- |
| 字表 `.cin` | `dict-builder` | `tsf` 的 `dictionary` | `%chardef begin` 到 `%chardef end` 之間每行「大千碼 字」，同一讀音的字依字序排列 |
| `order-overrides.txt` | 開發者（`data/`）、設定視窗（`%APPDATA%\CDY_BOPOMOFO\`） | `dict-builder`、`dictionary` | 每行「讀音 字 字 …」把列出的字排最前面；「讀音 = 字 字 …」整組取代 |
| `HKCU\Software\CDY_BOPOMOFO` | 設定視窗 | 每個載入 DLL 的程式 | DWORD `ColorMode`（0 跟隨系統、1 淺色、2 深色）、`CandidateSize`（0–2）、`ShiftToggle`（0/1），每次用到時讀取 |
| `rundll32 cdy_bopomofo.dll,OpenSettings` | `settings_window` | 工作列右鍵選單、`ITfFnConfigure::Show` | 開設定視窗；已經開著就把它帶到前面 |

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

- **決定**：用 Rust 直接實作 TSF text service，候選字選單、提示與設定視窗都用 Direct2D／DirectWrite 自己畫。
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
| 畫面 | `tsf/src/preview.rs`：把候選字選單與提示截成 BMP | 預設略過，見 §3 |

**已約定的接縫**

| 接縫 | 抓得到 | 抓不到 |
| :--- | :--- | :--- |
| `engine` 的 `Engine::process_key` | 按鍵行為、選單內容、翻頁、送出的字 | TSF 文件實際被怎麼改 |
| `layout` 的純函式 | 選單大小、位置、超出螢幕時的處理 | 實際畫出來的樣子 |
| `order` 的 `OrderModel` | 字序的移動、新增、刪除、還原，以及寫出的檔案內容 | 視窗上的拖曳與點擊 |
| `tests/dll.rs` | DLL 能不能被 COM 與 TSF 載入與啟用 | 在真實程式裡打字 |

修 bug 先寫一個重現它的失敗測試；純邏輯模組測試先行（見 rules/DEVELOPER_RULES.md §4.11）。

**會被略過的測試**

- `installed_profile_activates_through_tsf`：這台電腦沒有安裝 CDY_BOPOMOFO 時略過，輸出顯示 `skipped: CDY_BOPOMOFO is not installed on this PC`，測試本身仍算通過。
- `preview`：標了 `#[ignore]`，輸出顯示 `ignored`；要跑時加 `--ignored` 並設 `CDY_PREVIEW_DIR`。

---

## 7. 建置與產物

**建置**

```powershell
powershell -ExecutionPolicy Bypass -File install\build.ps1
```

**產物**（放在 `%LOCALAPPDATA%\CDY_BOPOMOFO\stage`）

| 產物 | 用途 |
| :--- | :--- |
| `cdy_bopomofo.dll` | 輸入法本體（64 位元） |
| `data\cdy_bopomofo.cin` | 字表 |
| `install.ps1` | 安裝到 `%ProgramFiles%\CDY_BOPOMOFO` 並登錄 |
| `uninstall.ps1` | 取消登錄並移除 |

目前還沒有發佈版本，也還沒有依 rules/RELEASE_RULES.md 命名的發佈產物。

### 版本號

**單一來源**：`Cargo.toml` 的 `workspace.package.version`

| 位置 | 欄位 | 方式 |
| :--- | :--- | :--- |
| `Cargo.toml` | `workspace.package.version` | 手動（單一來源） |
| `engine/Cargo.toml`、`tsf/Cargo.toml`、`dict-builder/Cargo.toml` | `version.workspace = true` | 自動 |
| `Cargo.lock` | 各 crate 的 `version` | 自動 |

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

目前沒有任何金鑰、憑證或密碼。`PIME/`（本機參考用的另一個專案）與 `target/` 由 `.gitignore` 排除。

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
| 安裝新版 | `%ProgramFiles%\CDY_BOPOMOFO` 的 DLL 與字表 | 不動使用者的字序修正與設定；使用中的舊 DLL 改名保留到下次安裝 |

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
- **原因**：Windows 設定沒有載入我們的 DLL，是依登錄檔決定要不要顯示選項入口；它檢查的是什麼，微軟沒有公開。
- **處置**：尚未解決。設定視窗請從工作列圖示的右鍵選單開啟；`debug.log` 會記下 Windows 設定是否曾向 DLL 要求設定介面（`CreateInstance` 或 `configure requested`）。

---

## 相關文件

- 使用說明：[README.md](../README.md)
- 產品事實：[PRODUCT.md](PRODUCT.md)
- 名詞表：[GLOSSARY.md](GLOSSARY.md)
- 變更紀錄：[CHANGELOG.md](CHANGELOG.md)
- 第三方授權聲明：[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
- 文件與發佈規範：[rules/](rules/)
