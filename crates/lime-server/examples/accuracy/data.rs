//! AJIMEE-Bench の項目と、その読み込み。

use std::path::Path;

use karukan_engine::katakana_to_hiragana;

/// 変換する 1 件。`kana` は IME が送るのと同じひらがな。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub index: String,
    pub kana: String,
    /// 左文脈。ない項目は空。
    pub context: String,
    /// 許容される変換結果。どれか 1 つと一致すれば正解。
    pub answers: Vec<String>,
}

impl Item {
    pub fn has_context(&self) -> bool {
        !self.context.is_empty()
    }
}

pub fn load_items(path: &Path) -> Result<Vec<Item>, String> {
    let json = std::fs::read_to_string(path).map_err(|e| {
        format!(
            "cannot read {}: {e}\nrun `cargo xtask bench-data` first",
            path.display()
        )
    })?;
    parse_items(&json)
}

pub fn parse_items(json: &str) -> Result<Vec<Item>, String> {
    let root: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let entries = root.as_array().ok_or("the top level is not an array")?;
    entries.iter().map(parse_item).collect()
}

fn parse_item(entry: &serde_json::Value) -> Result<Item, String> {
    let text = |key: &str| {
        entry[key]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("{key} is missing in {entry}"))
    };
    let answers: Vec<String> = entry["expected_output"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|answer| answer.as_str().map(str::to_owned))
        .collect();
    if answers.is_empty() {
        return Err(format!("no expected_output in {entry}"));
    }
    Ok(Item {
        index: text("index")?,
        kana: katakana_to_hiragana(&text("input")?),
        context: text("context_text")?,
        answers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
        {"index": "12", "context_text": "漫画の仕事", "input": "ノイライガクルヨウニ",
         "expected_output": ["の依頼が来るように"], "original_text": "x",
         "splitted_input_for_limited_input_length": []},
        {"index": "15", "context_text": "", "input": "コーヒー、ヴァイオリン",
         "expected_output": ["コーヒー、", "珈琲、"]}
    ]"#;

    #[test]
    fn the_katakana_input_becomes_the_hiragana_an_ime_would_send() {
        let items = parse_items(SAMPLE).unwrap();

        assert_eq!(items[0].kana, "のいらいがくるように");
        assert_eq!(items[1].kana, "こーひー、ゔぁいおりん");
    }

    #[test]
    fn context_and_every_accepted_answer_are_kept() {
        let items = parse_items(SAMPLE).unwrap();

        assert_eq!(items[0].context, "漫画の仕事");
        assert!(items[0].has_context());
        assert!(!items[1].has_context());
        assert_eq!(items[1].answers, ["コーヒー、", "珈琲、"]);
    }

    #[test]
    fn an_item_without_answers_is_rejected() {
        let json = r#"[{"index": "1", "context_text": "", "input": "ア", "expected_output": []}]"#;

        assert!(parse_items(json).unwrap_err().contains("expected_output"));
    }
}
