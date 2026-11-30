// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)
//
// 符號取自小麥注音輸入法 (McBopomofo) `Source/Data/BPMFPunctuations.txt` 的
// `_punctuation_list`（commit 83bef83），MIT License，
// Copyright (c) 2011-2026 Mengjuei Hsieh et al.；見 docs/THIRD_PARTY_NOTICES.md。
// 分類是本專案自己分的。

//! 符號表：中文模式下沒在打注音時按 ` 開的選單，先選分類，再選要送出的符號。

/// 符號表的一類。
pub struct SymbolCategory {
    pub name: &'static str,
    pub symbols: &'static [&'static str],
}

pub const SYMBOL_TABLE: &[SymbolCategory] = &[
    SymbolCategory {
        name: "標點",
        symbols: &[
            "\u{3000}", "，", "、", "。", "．", "；", "：", "？", "！", "︰", "?", "⋯", "‥", "…",
            "｜", "—", "︴", "﹏",
        ],
    },
    SymbolCategory {
        name: "括號",
        symbols: &[
            "（", "）", "《", "》", "〈", "〉", "【", "】", "｛", "｝", "〔", "〕", "「", "」",
            "『", "』",
        ],
    },
    SymbolCategory {
        name: "直式括號",
        symbols: &[
            "︵", "︶", "︽", "︾", "︿", "﹀", "︻", "︼", "︷", "︸", "︹", "︺", "﹁", "﹂",
            "﹃", "﹄",
        ],
    },
    SymbolCategory {
        name: "圖形",
        symbols: &[
            "＃", "＆", "＊", "※", "§", "〃", "○", "●", "◎", "㊣", "△", "▽", "▲", "▼", "☆", "★",
            "◇", "◆", "□", "■", "♀", "♂",
        ],
    },
    SymbolCategory {
        name: "箭頭",
        symbols: &["→", "←", "↑", "↓", "↗", "↖", "↘", "↙"],
    },
    SymbolCategory {
        name: "單位",
        symbols: &[
            "㏕", "㎜", "㎝", "㎞", "㏎", "㎡", "㎎", "㎏", "㏄", "℃", "℉", "°",
        ],
    },
    SymbolCategory {
        name: "數學",
        symbols: &[
            "±", "×", "÷", "≒", "≠", "≦", "≧", "∼", "∠", "⊥", "∟", "≡", "⊿", "∞", "√", "∴", "∵",
        ],
    },
    SymbolCategory {
        name: "框線",
        symbols: &[
            "┌", "┬", "┐", "├", "┼", "┤", "└", "┴", "┘", "─", "│", "═", "╞", "╪", "╡", "╱", "╲",
            "╳", "╭", "╮", "╰", "╯",
        ],
    },
    SymbolCategory {
        name: "方塊",
        symbols: &[
            "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█", "▏", "▎", "▍", "▌", "▋", "▊", "▉", "▔",
        ],
    },
    SymbolCategory {
        name: "數字",
        symbols: &[
            "〡", "〢", "〣", "〤", "〥", "〦", "〧", "〨", "〩", "十", "卄", "卅", "Ⅰ", "Ⅱ", "Ⅲ",
            "Ⅳ", "Ⅴ", "Ⅵ", "Ⅶ", "Ⅷ", "Ⅸ", "Ⅹ",
        ],
    },
    SymbolCategory {
        name: "希臘字母",
        symbols: &[
            "Α", "Β", "Γ", "Δ", "Ε", "Ζ", "Η", "Θ", "Ι", "Κ", "Λ", "Μ", "Ν", "Ξ", "Ο", "Π", "Ρ",
            "Σ", "Τ", "Υ", "Φ", "Χ", "Ψ", "Ω", "α", "β", "γ", "δ", "ε", "ζ", "η", "θ", "ι", "κ",
            "λ", "μ", "ν", "ξ", "ο", "π", "ρ", "σ", "τ", "υ", "φ", "χ", "ψ", "ω",
        ],
    },
];

/// 選單上顯示的文字：看不見的全形空白改顯示說明，其他符號照原樣。
pub fn label(symbol: &str) -> &str {
    match symbol {
        "\u{3000}" => "（全形空白）",
        _ => symbol,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 小麥注音 `_punctuation_list` 的 217 個符號，照原檔順序。
    const MCBOPOMOFO: &str = "\u{3000}，、。．；：？！︰?⋯‥…｜—︴﹏（）︵︶《》︽︾〈〉︿﹀【】︻︼｛｝︷︸〔〕︹︺「」﹁﹂『』﹃﹄＃＆＊※§〃○●◎㊣△▽▲▼∴∵☆★◇◆□■♀♂→←↑↓↗↖↘↙㏕㎜㎝㎞㏎㎡㎎㎏㏄℃℉°±×÷≒≠≦≧∼∠⊥∟≡⊿∞√┌┬┐├┼┤└┴┘─│═╞╪╡╱╲╳╭╮╰╯▁▂▃▄▅▆▇█▏▎▍▌▋▊▉▔〡〢〣〤〥〦〧〨〩十卄卅ⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩαβγδεζηθικλμνξοπρστυφχψω";

    #[test]
    fn table_holds_every_mcbopomofo_symbol_exactly_once() {
        let mut ours: Vec<&str> = SYMBOL_TABLE
            .iter()
            .flat_map(|c| c.symbols.iter().copied())
            .collect();
        ours.sort_unstable();
        assert!(ours.windows(2).all(|w| w[0] != w[1]), "duplicate symbol");
        let mut theirs: Vec<String> = MCBOPOMOFO.chars().map(String::from).collect();
        theirs.sort_unstable();
        assert_eq!(theirs.len(), 217);
        assert_eq!(ours, theirs);
    }
}
