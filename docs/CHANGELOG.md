# 《注音輸入法》(CDY_BOPOMOFO) 變更紀錄

本檔案記錄本專案所有值得使用者知道的變更。

格式依 [Keep a Changelog](https://keepachangelog.com/zh-TW/1.1.0/)，版本號依語意化版本
（見 `rules/VERSION_RULES.md`）。日期格式為 `YYYY-MM-DD`。

## [Unreleased]

### Added (新增)
- 每打完一個音就跳出候選字選單，用 1–9 選字，可翻頁。
- 單按 Shift 切換中/英、Shift+Space 切換全形／半形，切換時在游標旁短暫提示。
- 工作列的「中／英」圖示，點一下切換，右鍵選單可開啟設定視窗。
- 設定視窗的「一般」頁可設定色彩模式、候選字大小，以及是否用 Shift 切換中/英。
- 設定視窗的「候選清單」頁可瀏覽所有讀音，並調整字序、新增與刪除字；改完下一個音就套用。
- 介面跟隨 Windows 的深色／淺色模式與輔色。

### Changed (變更)
- 字序改依傳統注音排列，每個音收錄的字不變。
- 輸入法在 Windows 鍵盤清單中的名稱改為「注音輸入法 (CDY_BOPOMOFO)」。
