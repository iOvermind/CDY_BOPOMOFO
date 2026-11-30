// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! 注音輸入引擎：大千鍵盤配置、音節組字、候選清單、符號表。
//! 與輸入法框架無關，由 TSF 輸入法 DLL（`tsf/`）使用。

pub mod bopomofo;
pub mod dict;
pub mod engine;
pub mod keys;
pub mod symbols;
