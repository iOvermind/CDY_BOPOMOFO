# 《注音輸入法》(CDY_BOPOMOFO)

完全手動選字的 Windows 注音輸入法：Rust 寫的 TSF 輸入法 DLL，介面用 Direct2D 原生繪製。

- 改任何東西前讀 `docs/DEVELOPER.md`：建置、測試、目錄、模組與接縫、已知陷阱都在那裡。
- 動到產品行為前讀 `docs/PRODUCT.md`；改介面前讀 `docs/DESIGN.md`（色彩、字級、間距、元件的正本），改完介面要同步更新它並重跑 `/impeccable document` 產生 `.impeccable/design.json`（不手改）。
- 寫程式碼、issue 或文件時，名詞照 `docs/GLOSSARY.md`。
- 文件與發佈規範在 `docs/rules/`（從 DEV_TEMPLATE 原樣複製，不在這裡改）；變更紀錄寫在 `docs/CHANGELOG.md` 的 `[Unreleased]`。
- 第三方資料的授權寫在 `docs/THIRD_PARTY_NOTICES.md`；加入任何外部資料前先確認授權，沒有明確授權的碼表不收錄。
- 根目錄只放 `README.md`、`CLAUDE.md`、`LICENSE`，其餘文件一律放 `docs/`。
- 文件一律繁體中文；UTF-8 無 BOM、LF、檔尾一個換行。
- `data/cdy_bopomofo.cin` 由 `dict-builder` 產生，不手改；改字序改 `data/order-overrides.txt` 再重新產生。
- `PIME/` 是本機參考用的另一個專案，不進版控，也不複製它的程式碼或碼表。

## Agent skills

### Issue tracker

待辦放在 GitHub Issues（iOvermind/CDY_BOPOMOFO，用 `gh`）。See `docs/agents/issue-tracker.md`.

### Triage labels

使用預設的五個標籤（needs-triage、needs-info、ready-for-agent、ready-for-human、wontfix）。See `docs/agents/triage-labels.md`.

### Domain docs

Single-context：名詞表在 `docs/GLOSSARY.md`，決議在 `docs/adr/`。See `docs/agents/domain.md`.

## 向使用者提問

- 需要使用者做決定時，一律用可點選的選項提問（AskUserQuestion 工具），把推薦的選項放第一個並標「（推薦）」。一次最多四題，題目多就分輪問。
