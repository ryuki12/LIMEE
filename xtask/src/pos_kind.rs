//! Decides from Mozc's `id.def` how each POS id behaves at a bunsetsu boundary.
//!
//! Ids are not stable across Mozc versions, so nothing here names an id: every rule reads
//! the POS name, and the engine only ever sees the resulting kind per id.

use lime_core::dict::PosKind;

use crate::download::TaskResult;

/// Fields of a POS name: part of speech, three subcategories, conjugation type and form,
/// then the word form some ids are specific to.
const FIELD_COUNT: usize = 7;
const CONJUGATION_TYPE: usize = 4;
const WORD_FORM: usize = 6;

const SAHEN_SURU_CONJUGATION: &str = "サ変・スル";
/// 名詞,非自立 words that behave like an auxiliary (食べるの, 行くんだ). The others in that
/// class (こと, ため, とき, ところ) are written with kanji, so they stay independent to keep
/// their kanji candidates reachable.
const AUXILIARY_LIKE_NOUN_FORMS: [&str; 4] = ["の", "のん", "ん", "ン"];

fn fields(name: &str) -> [&str; FIELD_COUNT] {
    let mut out = [""; FIELD_COUNT];
    for (slot, part) in out.iter_mut().zip(name.split(',')) {
        *slot = part;
    }
    out
}

fn noun_kind(f: &[&str; FIELD_COUNT]) -> PosKind {
    match (f[1], f[2]) {
        ("接尾", _) => PosKind::Attached,
        ("数", _) => PosKind::Number,
        ("サ変接続", _) => PosKind::SahenNoun,
        ("特殊", "助動詞語幹") => PosKind::Attached,
        ("非自立", "助動詞語幹" | "形容動詞語幹") => PosKind::Attached,
        ("非自立", _) if AUXILIARY_LIKE_NOUN_FORMS.contains(&f[WORD_FORM]) => PosKind::Attached,
        _ => PosKind::Independent,
    }
}

fn verb_kind(f: &[&str; FIELD_COUNT]) -> PosKind {
    match f[1] {
        "接尾" | "非自立" => PosKind::Attached,
        "自立" if f[CONJUGATION_TYPE] == SAHEN_SURU_CONJUGATION => PosKind::SuruVerb,
        _ => PosKind::Independent,
    }
}

pub fn classify(name: &str) -> PosKind {
    let f = fields(name);
    match f[0] {
        "助詞" | "助動詞" => PosKind::Attached,
        "動詞" => verb_kind(&f),
        "形容詞" if matches!(f[1], "接尾" | "非自立") => PosKind::Attached,
        "名詞" => noun_kind(&f),
        "接頭詞" => PosKind::Prefix,
        "記号" if f[1] != "アルファベット" => PosKind::Symbol,
        _ => PosKind::Independent,
    }
}

/// One kind per id, indexed by id. The ids must run from 0 without gaps, because the
/// engine indexes this table by id.
pub fn parse_pos_kinds(id_def: &str) -> TaskResult<Vec<PosKind>> {
    let mut kinds = Vec::new();
    for (i, line) in id_def.lines().enumerate() {
        let (id, name) = line
            .split_once(' ')
            .ok_or_else(|| format!("line {}: no space", i + 1))?;
        let id: usize = id.parse().map_err(|_| format!("line {}: bad id", i + 1))?;
        if id != kinds.len() {
            return Err(format!("line {}: id {id} breaks the 0.. sequence", i + 1).into());
        }
        kinds.push(classify(name));
    }
    Ok(kinds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str) -> PosKind {
        classify(name)
    }

    #[test]
    fn particles_and_auxiliaries_attach() {
        assert_eq!(kind("助詞,係助詞,*,*,*,*,は"), PosKind::Attached);
        assert_eq!(kind("助動詞,不変化型,基本形,う"), PosKind::Attached);
        assert_eq!(
            kind("助動詞,*,*,*,特殊・デス,基本形,です"),
            PosKind::Attached
        );
    }

    #[test]
    fn auxiliary_verbs_and_adjectives_attach_but_full_ones_do_not() {
        assert_eq!(kind("動詞,非自立,*,*,一段,連用形,*"), PosKind::Attached);
        assert_eq!(kind("動詞,接尾,*,*,一段,未然形,*"), PosKind::Attached);
        assert_eq!(
            kind("形容詞,非自立,*,*,形容詞・アウオ段,基本形,*"),
            PosKind::Attached
        );
        assert_eq!(
            kind("形容詞,接尾,*,*,形容詞・イ段,基本形,*"),
            PosKind::Attached
        );
        assert_eq!(kind("動詞,自立,*,*,一段,連用形,*"), PosKind::Independent);
        assert_eq!(
            kind("形容詞,自立,*,*,形容詞・イ段,基本形,*"),
            PosKind::Independent
        );
    }

    #[test]
    fn suffixes_attach_and_numerals_form_runs() {
        assert_eq!(kind("名詞,接尾,助数詞,*,*,*,*"), PosKind::Attached);
        assert_eq!(kind("名詞,数,漢数字,*,*,*,万"), PosKind::Number);
    }

    #[test]
    fn dependent_nouns_attach_only_when_they_act_like_auxiliaries() {
        assert_eq!(kind("名詞,非自立,一般,*,*,*,の"), PosKind::Attached);
        assert_eq!(kind("名詞,非自立,一般,*,*,*,ん"), PosKind::Attached);
        assert_eq!(kind("名詞,非自立,助動詞語幹,*,*,*,よう"), PosKind::Attached);
        assert_eq!(
            kind("名詞,非自立,形容動詞語幹,*,*,*,みたい"),
            PosKind::Attached
        );
        assert_eq!(kind("名詞,特殊,助動詞語幹,*,*,*,*"), PosKind::Attached);
        assert_eq!(kind("名詞,非自立,一般,*,*,*,こと"), PosKind::Independent);
        assert_eq!(
            kind("名詞,非自立,副詞可能,*,*,*,とき"),
            PosKind::Independent
        );
    }

    #[test]
    fn prefixes_symbols_and_the_rest() {
        assert_eq!(kind("接頭詞,名詞接続,*,*,*,*,お"), PosKind::Prefix);
        assert_eq!(kind("記号,句点,*,*,*,*,。"), PosKind::Symbol);
        assert_eq!(kind("記号,括弧開,*,*,*,*,*"), PosKind::Symbol);
        assert_eq!(kind("記号,アルファベット,*,*,*,*,*"), PosKind::Independent);
        assert_eq!(kind("名詞,一般,*,*,*,*,*"), PosKind::Independent);
        assert_eq!(kind("副詞,助詞類接続,*,*,*,*,すぐ"), PosKind::Independent);
        assert_eq!(kind("BOS/EOS,*,*,*,*,*,*"), PosKind::Independent);
    }

    #[test]
    fn sahen_nouns_let_suru_join_them() {
        assert_eq!(kind("名詞,サ変接続,*,*,*,*,*"), PosKind::SahenNoun);
        assert_eq!(
            kind("動詞,自立,*,*,サ変・スル,基本形,する"),
            PosKind::SuruVerb
        );
        assert_eq!(
            kind("動詞,自立,*,*,サ変・−ズル,基本形,ずる"),
            PosKind::Independent
        );
    }

    #[test]
    fn kinds_are_indexed_by_id() {
        let kinds = parse_pos_kinds("0 BOS/EOS,*,*,*,*,*,*\n1 助詞,係助詞,*,*,*,*,は\n").unwrap();
        assert_eq!(kinds, [PosKind::Independent, PosKind::Attached]);
    }

    #[test]
    fn ids_that_skip_or_repeat_are_an_error() {
        assert!(parse_pos_kinds("0 a\n2 b\n").is_err());
        assert!(parse_pos_kinds("0 a\n0 b\n").is_err());
        assert!(parse_pos_kinds("x a\n").is_err());
    }
}
