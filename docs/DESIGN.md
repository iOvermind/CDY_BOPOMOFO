---
name: 《注音輸入法》(CDY_BOPOMOFO)
description: 舊注音的一音一選手感，穿上 Windows 11 微軟注音的外觀。
colors:
  system-accent: "#0078d4"
  accent-ink-light: "#005ba2"
  accent-ink-dark: "#8dbaec"
  accent-wash: "rgba(0, 120, 212, 0.24)"
  accent-soft-light: "rgba(0, 120, 212, 0.14)"
  accent-soft-dark: "rgba(0, 120, 212, 0.26)"
  on-accent-light: "#ffffff"
  on-accent-dark: "#000000"
  popup-surface-light: "#d1e2f6"
  popup-surface-dark: "#2d435b"
  window-light: "#dae5f1"
  window-dark: "#232f3d"
  title-light: "#cedeef"
  title-dark: "#243547"
  layer-light: "#fbfbfb"
  layer-dark: "#282f37"
  card-light: "rgba(255, 255, 255, 0.72)"
  card-dark: "rgba(255, 255, 255, 0.0512)"
  control-light: "rgba(255, 255, 255, 0.7)"
  control-dark: "rgba(255, 255, 255, 0.0605)"
  control-hover-light: "rgba(249, 249, 249, 0.5)"
  control-hover-dark: "rgba(255, 255, 255, 0.0837)"
  hover-light: "rgba(0, 0, 0, 0.037)"
  hover-dark: "rgba(255, 255, 255, 0.0605)"
  stroke-light: "rgba(0, 0, 0, 0.0578)"
  stroke-dark: "rgba(255, 255, 255, 0.0698)"
  stroke-strong-light: "rgba(0, 0, 0, 0.16)"
  stroke-strong-dark: "rgba(255, 255, 255, 0.16)"
  ink-light: "#1b1b1b"
  ink-dark: "#ffffff"
  ink-secondary-light: "#5f5f5f"
  ink-secondary-dark: "rgba(255, 255, 255, 0.786)"
  ink-tertiary-light: "#8b8b8b"
  ink-tertiary-dark: "rgba(255, 255, 255, 0.5)"
  error-light: "#c42b1c"
  error-dark: "#ff99a4"
typography:
  candidate:
    fontFamily: "Microsoft JhengHei UI"
    fontSize: "20px"
    fontWeight: 400
  candidate-number:
    fontFamily: "Segoe UI, Microsoft JhengHei UI"
    fontSize: "12px"
    fontWeight: 400
  toast-mode:
    fontFamily: "Microsoft JhengHei UI"
    fontSize: "20px"
    fontWeight: 500
  toast-message:
    fontFamily: "Microsoft JhengHei UI"
    fontSize: "14px"
    fontWeight: 500
  page-title:
    fontFamily: "Segoe UI, Microsoft JhengHei UI"
    fontSize: "28px"
    fontWeight: 600
  reading:
    fontFamily: "Microsoft JhengHei UI"
    fontSize: "30px"
    fontWeight: 500
  row-char:
    fontFamily: "Microsoft JhengHei UI"
    fontSize: "22px"
    fontWeight: 400
  field-char:
    fontFamily: "Microsoft JhengHei UI"
    fontSize: "18px"
    fontWeight: 400
  body:
    fontFamily: "Segoe UI, Microsoft JhengHei UI"
    fontSize: "14px"
    fontWeight: 400
  body-strong:
    fontFamily: "Segoe UI, Microsoft JhengHei UI"
    fontSize: "14px"
    fontWeight: 600
  group-head:
    fontFamily: "Segoe UI, Microsoft JhengHei UI"
    fontSize: "13px"
    fontWeight: 600
  button-small:
    fontFamily: "Segoe UI, Microsoft JhengHei UI"
    fontSize: "13px"
    fontWeight: 400
  caption:
    fontFamily: "Segoe UI, Microsoft JhengHei UI"
    fontSize: "12px"
    fontWeight: 400
  mono:
    fontFamily: "Cascadia Mono"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: "21px"
  license:
    fontFamily: "Cascadia Mono"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: "18px"
  tile:
    fontFamily: "Microsoft JhengHei UI"
    fontSize: "30px"
    fontWeight: 700
rounded:
  popup: "8px"
  card: "6px"
  control: "4px"
  pill: "10px"
  indicator: "1.5px"
spacing:
  popup-padding: "4px"
  candidate-row-gap: "2px"
  candidate-row-inset-start: "10px"
  candidate-row-inset-end: "12px"
  candidate-caret-gap: "6px"
  toast-caret-gap: "8px"
  page-inset: "24px"
  card-inset: "16px"
  card-gap: "4px"
  section-gap: "18px"
  control-gap: "8px"
  chip-gap: "6px"
  order-row-gap: "2px"
  swatch-gap: "6px"
components:
  candidate-row-selected:
    backgroundColor: "{colors.accent-wash}"
    textColor: "{colors.ink-light}"
    typography: "{typography.candidate}"
    rounded: "{rounded.control}"
    height: "36px"
  button-primary:
    backgroundColor: "{colors.accent-ink-light}"
    textColor: "{colors.on-accent-light}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    padding: "0 14px"
    height: "32px"
  button-secondary:
    backgroundColor: "{colors.control-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    padding: "0 14px"
    height: "32px"
  text-field:
    backgroundColor: "{colors.control-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    padding: "0 11px"
    height: "32px"
  text-field-focus:
    backgroundColor: "{colors.layer-light}"
    textColor: "{colors.ink-light}"
    rounded: "{rounded.control}"
    height: "32px"
  segment-selected:
    backgroundColor: "{colors.accent-ink-light}"
    textColor: "{colors.on-accent-light}"
    typography: "{typography.button-small}"
    rounded: "{rounded.card}"
    height: "30px"
  reading-chip:
    backgroundColor: "{colors.card-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    padding: "0 10px"
    height: "30px"
  settings-card:
    backgroundColor: "{colors.card-light}"
    textColor: "{colors.ink-light}"
    rounded: "{rounded.card}"
    padding: "0 16px"
    height: "68px"
  nav-item-selected:
    backgroundColor: "{colors.hover-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "36px"
  order-row:
    textColor: "{colors.ink-light}"
    typography: "{typography.row-char}"
    rounded: "{rounded.control}"
    height: "44px"
  toggle-on:
    backgroundColor: "{colors.accent-ink-light}"
    rounded: "{rounded.pill}"
    width: "40px"
    height: "20px"
  accent-panel:
    backgroundColor: "{colors.card-light}"
    rounded: "{rounded.card}"
    padding: "16px"
  accent-swatch:
    rounded: "{rounded.control}"
    width: "36px"
    height: "36px"
  hex-field:
    backgroundColor: "{colors.control-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    padding: "0 11px"
    width: "120px"
    height: "32px"
  license-block:
    backgroundColor: "{colors.layer-light}"
    textColor: "{colors.ink-light}"
    typography: "{typography.license}"
    rounded: "{rounded.card}"
    padding: "12px 14px"
---

# Design System: 《注音輸入法》(CDY_BOPOMOFO)

## Overview

**Creative North Star: "老注音，新外衣"**

手感是舊注音的：一個音、一個字，同一個音的字永遠在同一個位置，打久了手指記得「台」是 1、「抬」是 2。外觀是 Windows 11 的：版面、字型、圓角與色彩照微軟注音，整個介面染上輔色（預設跟隨系統，也可以自選），跟著系統切換深色與淺色。兩者的界線很清楚——**節奏不讓步，外觀跟系統走**。任何新畫面先問兩件事：會不會打斷一音一選的節奏？微軟注音會怎麼畫？

介面分成兩種密度。打字時出現的候選清單與中/英提示是小而安靜的浮動視窗，貼在游標旁、不搶焦點、選完就消失。設定視窗是一般大小的 Windows 11 設定頁，左邊導覽、右邊卡片，讓使用者慢慢整理字序。

本專案是**獨立專案**，不屬於任何系列；token 由本文件完整記錄，沒有採用 `docs/rules/tokens.css`，因為外觀必須貼近 Windows 11 的 Fluent 色彩而不是系列的共用色票。

**畫面型態**

| 畫面 | 型態 | 預設尺寸 | 最小尺寸 | 可縮放 |
| :--- | :--- | :--- | :--- | :--- |
| 候選清單 | 不取得焦點的浮動視窗，貼在游標下方 | 依內容：寬至少 132px，每列高 = 候選字大小 + 16px | 132px 寬 | 否 |
| 中/英提示 | 不取得焦點的浮動視窗，顯示 1100ms | 依文字：寬 = 文字寬 + 24px（至少 44px），高 44px | 44px × 44px | 否 |
| 工作列圖示 | 系統工作列的輸入法圖示 | 16px（依系統 DPI 放大） | — | 否 |
| 設定視窗 | 一般視窗，Windows 原生標題列 | 980px × 700px | 860px × 520px | 是 |

所有尺寸都是 DIP（96 DPI 的 px），依螢幕 DPI 等比放大。

**Key Characteristics:**

- 打字時的介面只有一個動作：選字。沒有預選、沒有猜測，也沒有多餘的按鈕。
- 輔色染滿整個視窗底色，不只是反白標示；底色半透明，透出後面視窗的 Acrylic 模糊。
- 深色與淺色兩套色值成對存在，沒有只為一種模式設計的元件。
- 圓角、字型與控制項尺寸照 Windows 11 的 Fluent 慣例。

## Colors

色彩分成兩層：固定的 Fluent 中性色，以及在執行時由輔色混出來的染色層。輔色預設跟隨系統，使用者也可以在「輔色」設定卡自選。上方 frontmatter 的染色值以 Windows 預設輔色（`system-accent` 的預設值）計算，實際顏色隨使用中的輔色改變。

### Primary

- **輔色**（`system-accent`）：使用中的輔色本身——選「跟隨系統」時是從 Windows 讀取的輔色，選「自訂」時是使用者挑的顏色。只直接用在「輔色」設定卡的色塊，其餘地方都用混合過的版本。token 名稱沿用 `system-accent`。
- **輔色墨**（`accent-ink-light` 淺色：輔色 82% + 黑；`accent-ink-dark` 深色：輔色 52% + 白）：可點的強調——主要按鈕、選中的分段、開啟的開關、選中候選字左側的指示條、已修正讀音的外框、「新增」標記。
- **輔色薄塗**（`accent-wash`，輔色 24% 不透明度）：候選清單裡反白那一列的底。
- **輔色淡底**（`accent-soft-light` 14%、`accent-soft-dark` 26%）：「已修正」徽章的底，以及拖曳中那一列的底。
- **輔色上的字**（`on-accent-light`、`on-accent-dark`）：輔色墨上的文字；深色模式的輔色墨偏亮，所以字用黑。

### Neutral

- **浮動視窗底**（`popup-surface-light`：輔色 20% + #fcfcfc；`popup-surface-dark`：輔色 30% + #2c2c2c）：候選清單與中/英提示的整個底色，鋪在 Acrylic 上，不透明度照設定的「候選清單不透明度」（50%–90%，預設 70%）。
- **設定視窗底**（`window-light`：輔色 12% + Mica #f3f3f3；`window-dark`：輔色 18% + Mica #202020）：設定視窗與安裝視窗的頁面底，鋪在 Acrylic 上，不透明度照設定的「設定視窗不透明度」（50%–90%，預設 70%）。
- **標題列**（`title-light` 輔色 18%、`title-dark` 輔色 24%）：設定視窗的原生標題列，透過 DWM 上色，比頁面底多一點輔色。
- **層**（`layer-light`、`layer-dark`）：取得焦點的文字框，以及修正檔預覽框的底。
- **卡片**（`card-light`、`card-dark`）：設定卡、讀音晶片、字序清單的底。
- **控制項**（`control-light`、`control-dark`，hover 時 `control-hover-*`）：次要按鈕、文字框、未選的分段、位置數字框。
- **懸停**（`hover-light`、`hover-dark`）：滑鼠移到列、導覽項目、圖示按鈕上時疊加的底；也用作導覽的選中底。
- **線**（`stroke-*` 細線、`stroke-strong-*` 強線）：細線用在卡片外框與選單頁尾分隔線；強線用在浮動視窗外框、次要按鈕與分段的外框。
- **文字**（`ink-*` 主要、`ink-secondary-*` 次要、`ink-tertiary-*` 第三層）：次要用在說明文字與候選字編號；第三層用在文字框的提示字與拖曳把手。
- **錯誤**（`error-light`、`error-dark`）：新增字時的錯誤訊息（「請輸入一個字」「已經在第 N 個」），以及色碼格式不對時的訊息。

### Named Rules

**The Whole-Window Tint Rule.** 輔色必須染滿整個視窗的底色（浮動視窗 20%／30%，設定視窗 12%／18%），不能只出現在反白或按鈕上。染色層半透明地鋪在系統材質上，不透明度由使用者在 50%–90% 之間自己調（候選清單、設定視窗各一個），下限 50% 讓染色仍是主角。

**The Paired Modes Rule.** 每一個顏色都有淺色與深色兩個值，依「色彩模式」設定（跟隨系統、淺色、深色）切換；新增顏色時兩個值必須一起定義。

**The Mixed-Not-Raw Rule.** 介面上只用混合過的輔色（輔色墨、薄塗、淡底），原始的顏色只出現在顯示顏色本身的色塊上：「輔色」設定卡的色塊、自訂輔色的色票，以及「注」圖示的方塊（圖示代表輸入法本身，用純色才在工作列與清單裡認得出來）。

## Typography

**Display Font:** Microsoft JhengHei UI（候選字、讀音、字序清單裡的字等所有中文字主體）
**Body Font:** Segoe UI（介面文字；中文由系統退回 Microsoft JhengHei UI）
**Label/Mono Font:** Cascadia Mono（修正檔預覽與「版權聲明」頁的授權條文）

**Character:** 照 Windows 11 中文介面的預設搭配：Segoe UI 撐起介面的節奏，微軟正黑體負責每一個要被選的字。字是主角，所以候選字永遠比旁邊的介面文字大一級以上。

| 用途 | Token | 字級 | 字重 | 行距 | 字體 |
| :--- | :--- | ---: | ---: | ---: | :--- |
| 候選字（「中」設定） | `candidate` | 20px（小 18px、大 24px） | 400 | 系統預設 | Microsoft JhengHei UI |
| 候選字編號、頁碼 | `candidate-number` | 12px | 400 | 系統預設 | Segoe UI |
| 中/英提示（「中」「英」「全形」） | `toast-mode` | 20px | 500 | 系統預設 | Microsoft JhengHei UI |
| 較長的提示訊息 | `toast-message` | 14px | 500 | 系統預設 | Microsoft JhengHei UI |
| H1 設定頁標題（一般、候選清單、版權聲明） | `page-title` | 28px | 600 | 系統預設 | Segoe UI |
| 編輯中讀音的大字 | `reading` | 30px | 500 | 系統預設 | Microsoft JhengHei UI |
| 字序清單裡的字 | `row-char` | 22px | 400 | 系統預設 | Microsoft JhengHei UI |
| 新增字欄位 | `field-char` | 18px | 400 | 系統預設 | Microsoft JhengHei UI |
| 內文、按鈕、卡片標題、文字框 | `body` | 14px | 400 | 系統預設 | Segoe UI |
| H2 區塊標題（新增字、順序、修正檔內容） | `body-strong` | 14px | 600 | 系統預設 | Segoe UI |
| 聲母分組標題（ㄅ、ㄆ…） | `group-head` | 13px | 600 | 系統預設 | Segoe UI |
| 分段控制、「所有讀音」、位置數字 | `button-small` | 13px | 400 | 系統預設 | Segoe UI |
| 說明文字、讀音數、訊息 | `caption` | 12px | 400 | 系統預設 | Segoe UI |
| 修正檔預覽 | `mono` | 13px | 400 | 21px | Cascadia Mono |
| 授權條文（自動換行） | `license` | 12px | 400 | 18px | Cascadia Mono |
| 安裝視窗方塊裡的「注」 | `tile` | 30px | 700 | 系統預設 | Microsoft JhengHei UI |

### Named Rules

**The Character Leads Rule.** 要被選的字永遠用 Microsoft JhengHei UI，而且比同一畫面的介面文字大：候選字 18–24px 對編號 12px，字序清單的字 22px 對內文 14px。

**The Size Setting Rule.** 候選字大小只有三檔（小 18px、中 20px、大 24px），候選清單的列高跟著改（字級 + 16px）；其他文字不跟著縮放。

## Layout

**候選清單**

```text
┌──────────────────────┐  外框 1px，圓角 8px，內距 4px
│▌1  台                 │  反白列：輔色薄塗 + 左側 3×16px 指示條
│ 2  抬                 │  列高 = 候選字大小 + 16px，列距 2px
│ 3  檯                 │  編號欄 22px，起始內距 10px、結束內距 12px
│ …                     │  每頁 9 列（選字鍵 1–0 時 10 列，第 10 列編號 0）
├──────────────────────┤  頁尾分隔線（有多頁時才有）
│ 1/3            ‹  ›  │  頁碼 + 26×24px 翻頁按鈕
└──────────────────────┘
```

選單出現在游標下方 6px，碰到螢幕邊緣時翻到上方或往內推。要不要翻到上方，看的是一整頁（9 或 10 個字）的高度，不是當下的字數，所以字少的最後一頁、或只有幾個字的讀音，不會忽上忽下。中/英提示出現在游標下方 8px。

**設定視窗**

```text
┌─ 《注音輸入法》(CDY_BOPOMOFO) 設定 ─────────────────────┐
│ ┌──────────┐ │  一般                    （28px 標題）      │
│ │▌⚙ 一般    │ │  ┌──────────────────────────────────────┐ │
│ │ ▦ 候選清單│ │  │ 卡片標題          控制項（靠右）        │ │
│ │          │ │  │ 說明文字                                 │ │
│ │ ⓘ 版權聲明│ │  └──────────────────────────────────────┘ │
│ └──────────┘ │  （卡片高 68px，卡片間 4px）                │
│  導覽 220px  │                                             │
└──────────────┴────────────────────────────────────────────┘
```

導覽欄寬 220px，項目高 36px、與欄邊距 6px。頁面內容左右各距 24px，標題在頁面頂端下方 10px，內容從 64px 開始。「輔色」選「自訂」時，卡片下方多一塊色票面板（與卡片同寬，間距同卡片間距 4px），後面的卡片往下移。內容超過視窗高度時整頁捲動，導覽固定；右緣出現 Windows 11 式的捲軸（見「捲軸」）。

| 名稱 | Token | 值 | 用於 |
| :--- | :--- | ---: | :--- |
| 浮動視窗內距 | `popup-padding` | 4px | 候選清單外框與列之間 |
| 候選字列距 | `candidate-row-gap` | 2px | 候選字列之間 |
| 候選字列起始內距 | `candidate-row-inset-start` | 10px | 列左緣到編號 |
| 候選字列結束內距 | `candidate-row-inset-end` | 12px | 候選字到列右緣 |
| 選單與游標的距離 | `candidate-caret-gap` | 6px | 候選清單與游標 |
| 提示與游標的距離 | `toast-caret-gap` | 8px | 中/英提示與游標 |
| 頁面邊距 | `page-inset` | 24px | 導覽欄右緣到內容、內容到視窗右緣；用鍵盤移動焦點時，捲動後焦點控制項離視窗上下緣也至少這麼多 |
| 卡片內距 | `card-inset` | 16px | 卡片左右內距 |
| 卡片間距 | `card-gap` | 4px | 設定卡之間 |
| 區塊間距 | `section-gap` | 18px | 區塊標題（新增字、順序、修正檔內容）上方 |
| 控制項間距 | `control-gap` | 8px | 同一列的文字框與按鈕之間 |
| 晶片間距 | `chip-gap` | 6px | 讀音晶片之間（左右與上下） |
| 字序列距 | `order-row-gap` | 2px | 字序清單的列之間 |
| 色票間距 | `swatch-gap` | 6px | 自訂輔色的色票之間（左右與上下） |


沒有斷點：設定視窗只靠最小尺寸限制，讀音晶片依寬度自動換行。

## Elevation & Depth

層次主要靠**色調**：視窗底、卡片、控制項是同一個色系的不同亮度與不透明度，沒有漸層。視窗底下是系統畫的半透明材質：浮動視窗是 Acrylic（模糊後面的視窗），設定視窗也是 Acrylic。浮動視窗用系統提供的陰影與圓角，介面本身不畫陰影。

| 效果 | 用在哪 | 強度 |
| :--- | :--- | :--- |
| 視窗陰影 | 候選清單、中/英提示 | 系統投影（視窗類別 `CS_DROPSHADOW`）與 Windows 11 圓角（DWM `DWMWCP_ROUND`） |
| 拖曳中的列 | 字序清單被拖動的那一列 | 往下 2px、四周外擴 1px 的黑色填色（淺色 12%、深色 35% 不透明度），沒有模糊 |
| 光暈 | 未使用 | — |
| 背景材質（浮動視窗） | 候選清單、中/英提示 | Acrylic 模糊後面的視窗，上面鋪輔色染色底，不透明度照「候選清單不透明度」（50%–90%，預設 70%） |
| 背景材質（設定視窗） | 設定視窗、安裝視窗 | 系統的 Acrylic（`DWMSBT_TRANSIENTWINDOW`），上面鋪輔色染色底，不透明度照「設定視窗不透明度」（50%–90%，預設 70%）；視窗不在前景時系統改畫純色 |
| 不支援時 | 設定視窗的 Acrylic 要 Windows 11 22H2，浮動視窗的要 Windows 10 1803 | 染色底改為完全不透明，外觀與色票相同 |
| 漸層 | 未使用 | — |

**不透明度檔位**

| 檔位 | 值 | 用於 |
| :--- | ---: | :--- |
| 懸停（淺色） | 3.7% | `hover-light` |
| 細線（淺色） | 5.78% | `stroke-light` |
| 懸停、控制項（深色） | 6.05% | `hover-dark`、`control-dark` |
| 細線（深色） | 6.98% | `stroke-dark` |
| 控制項懸停（深色） | 8.37% | `control-hover-dark` |
| 輔色淡底（淺色） | 14% | `accent-soft-light` |
| 強線 | 16% | `stroke-strong-*` |
| 輔色薄塗 | 24% | `accent-wash` |
| 輔色淡底（深色） | 26% | `accent-soft-dark` |
| 第三層文字（深色） | 50% | `ink-tertiary-dark` |
| 控制項（淺色） | 70% | `control-light` |
| 卡片（淺色） | 72% | `card-light` |
| 次要文字（深色） | 78.6% | `ink-secondary-dark` |
| 浮動視窗、設定視窗的染色底 | 50%–90%，預設 70% | `popup-surface-*`、`window-*`（使用者用滑桿調） |

深色的卡片（5.12%）與淺色的控制項懸停（50%）也各自只用在一處，見 Colors。

### Named Rules

**The Tone-Not-Shadow Rule.** 層次用色調與不透明度表現；陰影與模糊只來自系統，介面自己不畫，唯一例外是拖曳中的那一列。

## Shapes

形狀語言照 Windows 11：小圓角、1px 細線、沒有粗框。

| 圓角 | Token | 值 | 用於 |
| :--- | :--- | ---: | :--- |
| 浮動視窗 | `popup` | 8px | 候選清單、中/英提示的外框 |
| 卡片 | `card` | 6px | 設定卡、色票面板、分段控制外框、字序清單框、修正檔預覽框 |
| 控制項 | `control` | 4px | 按鈕、文字框、候選字列、讀音晶片、導覽項目、圖示按鈕、字序列、色票 |
| 膠囊 | `pill` | 10px | 開關（40×20px，整個圓頭） |
| 指示條 | `indicator` | 1.5px | 候選清單反白列的 3px 寬指示條、導覽選中項目的指示條 |

所有外框都是 1px。文字框的下緣多一條線：未取得焦點時 1px 次要文字色，取得焦點時 2px 輔色墨。

工作列圖示與設定視窗圖示都用文字即時繪製：工作列是「中」或「英」，顏色配合工作列深淺；設定視窗圖示是輔色圓角方塊（圓角為邊長的 1/5）上的白色粗體「注」，字高為邊長的 5.5/8，工作列的 16px 也認得出來。同一個方塊以預設輔色 #0078D4 存成 `cdy_bopomofo.ico`（16、20、24、32、40、48、64、256px），用在解除安裝清單、Windows 設定的鍵盤清單與開始功能表的「注音輸入法設定」。

## Components

### 候選清單（招牌元件）

- **列：** 高 = 候選字大小 + 16px，圓角 4px。左邊是 12px 的編號，接著是候選字。每頁的列數跟著選字鍵：1–9 時 9 列，1–0 時 10 列，第 10 列的編號是 0。
- **反白：** 輔色薄塗的底，加上左緣垂直置中的 3×16px 輔色墨指示條。↑↓ 移動反白，滑鼠懸停時疊懸停色。
- **頁尾：** 只在超過一頁時出現。頁碼（「1/3」）靠左，兩個 26×24px 的翻頁按鈕靠右，中間以細線與列分隔。
- **選項：** 最後一個選項是讀音本身（例如 ㄟˋ）。只有一個選項時不跳選單，直接送出。
- **符號表：** 同一個選單也用來顯示符號表（按 `）。第一層每列是分類名稱（標點、括號…），列寬跟著最長的名稱變寬；第二層是符號。全形空白顯示成「（全形空白）」，免得看起來是空列。

### 中/英提示

- **樣式：** 浮動視窗底、強線外框、圓角 8px；文字置中，「中」「英」「全形」「半形」用 `toast-mode`，較長訊息用 `toast-message`。
- **行為：** 切換時出現在游標下方 8px，1100ms 後消失；沒有淡入淡出。

### Buttons

- **Shape:** 控制項圓角（4px），高 32px，左右內距 14px，文字 `body`。
- **Primary:** 輔色墨底、輔色上的字。每個畫面最多一個：候選清單編輯頁的「新增」。
- **Secondary:** 控制項底、強線外框、主要文字色。例如「還原預設」「複製」。
- **Hover:** 主要按鈕的底往文字色混 10%；次要按鈕換成控制項懸停色。
- **Active（按下）:** 沒有另外的樣式，沿用 hover。
- **Disabled:** 底、框、字都降到原本不透明度的 45%，而且不接受點擊。例如沒有修正時的「還原預設」。
- **進行中:** 不需要。所有動作都是即時完成；「複製」改成「已複製」顯示 1600ms 當作完成回饋。
- **圖示按鈕:** 26×24px，平常次要文字色，懸停時主要文字色加懸停底，停用時第三層文字色 60%（字序清單的 ↑ ↓ ×）。

### Inputs / Fields

- **Style:** 控制項底、細線外框、圓角 4px、高 32px；下緣 1px 次要文字色。提示字用第三層文字色。
- **Focus:** 底換成「層」，下緣改為 2px 輔色墨，文字插入點以 530ms 閃爍。同時把系統插入點與輸入法的組字位置放在相同位置，讓輸入法的選單貼在旁邊。
- **組字中:** 輸入法還沒送出的注音畫在插入點的位置（不算進欄位內容），下面一條 1px 主要文字色底線，插入點在注音後面；系統的組字小框不出現。
- **字元欄位:** 新增字的欄位寬 84px，字置中，用 `field-char`；位置欄位只接受數字。
- **色碼欄位:** 寬 120px，提示字「#RRGGBB」，只接受 # 與 0–9、A–F（大小寫皆可，`#` 可省略），套用後顯示成大寫的「#RRGGBB」。
- **Error:** 欄位本身不變色；錯誤寫在按鈕或欄位右邊的訊息，用錯誤色（例如「「抬」已經在第 2 個」「請輸入 #RRGGBB，例如 #0078D7」）。

### Chips（讀音晶片）

- **Style:** 卡片底、細線外框、圓角 4px、高 30px；讀音用 `body`，後面接前四個字與字數，用 `caption` 次要文字色（「ㄊㄞˊ 台抬檯臺… 30」）。
- **State:** 懸停時疊懸停色、外框換強線；已修正的讀音外框是輔色墨。點一下打開這個讀音的編輯頁。

### Cards / Containers

- **Corner Style:** 6px。
- **Background:** 卡片色。
- **Shadow Strategy:** 沒有陰影，見 Elevation & Depth。
- **Border:** 1px 細線。
- **Internal Padding:** 左右 16px；設定卡高 68px，標題在上（`body`）、說明在下（`caption`），控制項靠右垂直置中。
- **一般頁的卡片（由上而下）:** 色彩模式（分段：跟隨系統／淺色／深色）、輔色（分段：跟隨系統／自訂，左邊 28×28px、圓角 4px 的色塊顯示使用中的輔色，與分段相隔 12px）、候選字大小（分段：小／中／大）、按 Shift 切換中/英（開關）、選字鍵（分段：1 – 9／1 – 0；說明跟著選項改成「每頁 9 個候選字，數字鍵 1 到 9 選字」或「每頁 10 個候選字，數字鍵 1 到 9 和 0 選字」）。

### Navigation

- **Style:** 左側 220px 導覽欄，項目高 36px、圓角 4px，16px 圖示 + `body` 文字。「一般」「候選清單」從上往下排；「版權聲明」單獨貼在導覽欄底部（距下緣 6px），像 Windows 11 設定的「關於」；視窗太矮時不會蓋到上面兩項。
- **States:** 選中項目是懸停底，加左緣 3×16px 的輔色墨指示條；未選中的項目懸停時才出現懸停底。

### 分段控制與開關

- **分段控制:** 高 30px，每段寬 = 文字寬 + 28px，外框強線、圓角 6px；選中段為輔色墨底、輔色上的字，未選段懸停時換成控制項懸停色。用在色彩模式、輔色、候選字大小、選字鍵。
- **滑桿:** 右對齊，軌道 200×4px、圓角 2px，已填的一段是輔色墨、其餘第三層文字色；20px 圓形滑塊（圖層色底、1px 強線外框），中心是 12px 輔色墨圓點，懸停時 14px、拖曳中 10px。數值（`body`，例如「70%」）在滑塊左邊 12px。點軌道任一處就跳到那裡並可繼續拖；每 1% 一格。用在候選清單不透明度、設定視窗不透明度（50%–90%）。
- **開關:** 40×20px 膠囊，左邊標示「開啟／關閉」。開啟時輔色墨底，6px 圓點用「輔色上的字」色、在右；關閉時控制項底、次要文字色的外框與圓點，圓點在左。

### 自訂輔色面板

- **出現時機:** 「輔色」選「自訂」時，緊接在輔色卡下方（間距 4px），與卡片同寬；選回「跟隨系統」就收起。
- **Style:** 卡片底、1px 細線外框、圓角 6px，四邊內距 16px。
- **色票:** Windows 的 48 個輔色預設色，照 Windows 設定的順序每列 8 個（視窗太窄時每列放得下幾個就幾個）；每個 36×36px、圓角 4px，間距 6px，直接用原色填滿。
- **選中:** 使用中的顏色若是其中一個色票，外面隔 2px 畫一圈 2px 主要文字色的環（外緣圓角 8px）。
- **Hover:** 未選中的色票在同樣的位置畫 1px 次要文字色的環。
- **色碼列:** 色票下方 16px。「色碼」（`body`）、8px 後接色碼欄位（120×32px），欄位右邊 10px 是訊息（`caption`）：取得焦點時是次要文字色的「按 Enter 套用」，格式不對時是錯誤色的「請輸入 #RRGGBB，例如 #0078D7」。
- **行為:** 點色票立即套用；色碼按 Enter 或點別處時套用，格式不對就保留輸入的文字並顯示錯誤；Esc 還原成使用中的顏色。第一次選「自訂」時從目前的 Windows 輔色開始；同一次開著設定視窗時，切回「跟隨系統」再選「自訂」會回到上次的自訂色。

### 安裝視窗

- **外觀:** 與設定視窗同一套：Acrylic 背景、輔色染色底（照「設定視窗不透明度」）、標題列跟著深淺色。內容區 560×340px，置中，不能調整大小。
- **版面:** 左上 44px 輔色圓角方塊（圓角 8px）裡的「注」（`tile`），右邊「注音輸入法」（`title`）與「CDY_BOPOMOFO · 版本 X」（`caption`）；下面一張卡片放這一頁的標題（`body-strong`）與說明（`body`、次要文字色，太長會換行）；右下角按鈕，主要按鈕在左。
- **頁面:** 安裝（安裝／取消）、更新（「從 A 更新到 B」，更新／取消）、已安裝同版本（移除／關閉）、移除（移除／取消）、進行中（輔色進度條＋百分比，取消）、完成（加進鍵盤清單的步驟，開啟語言設定／完成）、已移除、已取消、沒有完成（安裝程式給的錯誤訊息）。
- **關閉鈕:** 開始前與進行中等於「取消」，結束後等於「完成／關閉」。

### 捲軸

- **出現時機:** 頁面內容比視窗高時才出現，畫在視窗右緣（離邊 3px，上下各留 4px）。
- **平常:** 2px 寬的細線，第三層文字色。
- **滑鼠移到右緣 12px 內或拖曳中:** 變成 6px 寬、圓角 3px 的滑塊，次要文字色；可以拖曳。
- **點軌道:** 往點的方向捲一頁（視窗高 − 48px）。
- **滑塊長度:** 依可見比例，最短 24px。不是 Tab 停點。

### 字序清單

- **列:** 高 44px，列距 2px，圓角 4px。依序是拖曳把手（28×32px）、位置數字框（46×28px）、字（`row-char`）、本次新增的「新增」標記（輔色墨），最右邊是 ↑ ↓ × 圖示按鈕。
- **拖曳:** 被拖的列浮起並跟著滑鼠，底為輔色淡底加拖曳陰影，其他列即時讓出位置；靠近視窗上下緣時自動捲動。
- **位置數字:** 點一下變成文字框，輸入數字後按 Enter 或點別處即移動；Esc 取消。

### 版權聲明頁

- **內容:** 依序是本專案（PolyForm Noncommercial）、小麥注音資料（MIT）、windows-rs（MIT）。只列有授權義務的項目；傳統注音字序只是產生字表時的參考，不收錄它的內容，不列在這頁（使用者確認）。
- **每一項:** 一張卡片（卡片底、細線外框、圓角 6px，左右內距 16px）：名稱用 `body-strong`，下面三行 `caption` 次要文字色：版權人、「授權：…」、「用途：…」。
- **條文:** 卡片下方 4px 是完整條文：圖層底、細線外框、圓角 6px，內距左右 14px、上下 12px，`license` 字型自動換行，高度跟著內容；整頁一起捲動，條文框本身不捲。框下 8px 右對齊次要按鈕「複製條文」，按了複製整份條文，1.6 秒內顯示「已複製」。各項之間隔 16px。

### 匯出／匯入設定

- **位置:** 一般頁最後一張卡片「匯出／匯入設定」，右邊兩個次要按鈕「匯入…」「匯出…」（高 32px，寬 = 文字寬 + 32px、至少 80px，間距 8px）。
- **檔案:** 用系統的「另存新檔／開啟」對話框，篩選 `.cdybopomofo`。
- **確認:** 選好要匯入的檔案後，卡片下方 4px 出現同寬的面板（卡片底、細線外框、高 68px）：第一行「匯入「檔名」？」（`body`），第二行說明會取代什麼與備份位置（`caption`、次要文字色），右邊是主要按鈕「取代」與次要按鈕「取消」。
- **結果:** 成功或失敗都寫在卡片的說明行，取代原本的說明；失敗用錯誤色並寫出原因。

### 狀態與回饋

| 狀態 | 表現 |
| :--- | :--- |
| 懸停 | 疊懸停色，或換成控制項懸停色 |
| 焦點 | 用 Tab／Shift+Tab 走到每個控制項（拖曳把手除外，停用的控制項跳過），焦點控制項外 3px 畫 2px 主要文字色外框，圓角 = 控制項圓角 + 3（色票是外 6px、圓角 10，避開選取框）。文字框維持 2px 輔色墨下緣，不另畫外框。只有鍵盤會讓外框出現，點滑鼠就消失 |
| 鍵盤操作 | Enter／空白鍵 = 點一下；分段與色票是一組，Tab 只停在選中的那一個，←→（色票還有 ↑↓）換選；滑桿 ←↓／→↑ 一次 1%、PgDn／PgUp 一次 10%、Home／End 到兩端；Esc 取消焦點；沒有焦點時 ↑↓、PgUp、PgDn、Home、End 捲動頁面 |
| 停用 | 不透明度 45%，不接受點擊 |
| 錯誤 | 錯誤色的訊息文字，同時寫出原因 |
| 完成 | 按鈕文字改變（「已複製」），或訊息改為結果（「已把「X」放在第 N 個」） |

### 日誌與訊息

介面上沒有日誌畫面。輸入法的除錯紀錄寫在 `%LOCALAPPDATA%\CDY_BOPOMOFO\debug.log`（超過 1 MB 重新開始），只有開發者會看。每行是「時間 [程式 程序編號] 等級 訊息」，等級是 `DEBUG`（追查用的細節）、`INFO`（正常事件）、`WARN`（略過了某件事但還能用）、`ERROR`（失敗）。紀錄只寫狀態，不寫使用者打了哪些鍵。

### Motion

| 動態 | 時間 | 曲線 |
| :--- | ---: | :--- |
| 中/英提示停留 | 1100ms | 無轉場，直接出現與消失 |
| 文字插入點閃爍 | 530ms | 無轉場 |
| 「已複製」停留 | 1600ms | 無轉場 |

其餘狀態變化都是立即的，沒有動畫。

### Icons

都用 1–1.3px 線條即時繪製，沒有圖示檔：箭頭、×、齒輪、方格、資訊（圓圈裡的 i，用在「版權聲明」）是 12–16px；拖曳把手是六個 2.6px 圓點。

## Do's and Don'ts

### Do:

- **Do** 讓每一個浮動視窗的底色都帶輔色：候選清單與中/英提示用 `popup-surface-*`，設定視窗用 `window-*`。
- **Do** 新增顏色時同時定義淺色與深色兩個值。
- **Do** 讓要被選的字用 Microsoft JhengHei UI，並比旁邊的介面文字大。
- **Do** 浮動視窗用系統的陰影與 Windows 11 圓角，外框 1px 強線、圓角 8px。
- **Do** 把同一列的文字框與按鈕做成同高（32px）。
- **Do** 讓每個控制項都能用 Tab 走到並顯示焦點外框；一組單選（分段、色票）只算一個 Tab 停點，用方向鍵換選。
- **Do** 讓設定視窗標題顯示「《注音輸入法》(CDY_BOPOMOFO) 設定」。

### Don't:

- **Don't** 在候選清單預選或標示「建議」的字：反白只代表鍵盤游標的位置。
- **Don't** 讓浮動視窗取得焦點或跟著打字的程式之外的東西移動。
- **Don't** 在介面上直接用原始的輔色當底色或文字色，一律用混合過的版本；色塊與色票例外。
- **Don't** 在介面上自己畫陰影、光暈、模糊或漸層；模糊只用系統的 Acrylic，拖曳中的列是唯一自己畫的陰影。
- **Don't** 沿用 PIME 或微軟的圖示檔，圖示一律用文字與線條繪製；安裝用的 `cdy_bopomofo.ico` 也是建置時由 DLL 畫出來的。
- **Don't** 加入轉場動畫拖慢選字；提示與選單都是立即出現、立即消失。
