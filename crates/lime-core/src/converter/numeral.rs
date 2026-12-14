//! Numerals read in kana (にせんご), as the Arabic digits (2005) the neural engine writes.
//!
//! The dictionary has a word for each single digit and none for a number, so a reading such
//! as にせんご has to be recognised as a number to be spelled by `2005`.

/// Shorter numerals are the dictionary's own words (に is `2`).
const MIN_VALUE: u64 = 10;
const MAX_UNIT_STEP: u64 = 10_000;

#[derive(Clone, Copy)]
enum Token {
    Digit(u64),
    /// 十 百 千
    Unit(u64),
    /// 万
    Myriad,
}

/// Readings that can be a token, longest first so that しち is not し and きゅう is not き.
/// Sound changes of the units (さんびゃく, ろっぴゃく, いっせん) are listed as they are said.
const TOKENS: &[(&str, Token)] = &[
    ("いち", Token::Digit(1)),
    ("いっ", Token::Digit(1)),
    ("さん", Token::Digit(3)),
    ("よん", Token::Digit(4)),
    ("しち", Token::Digit(7)),
    ("なな", Token::Digit(7)),
    ("ろく", Token::Digit(6)),
    ("ろっ", Token::Digit(6)),
    ("はち", Token::Digit(8)),
    ("はっ", Token::Digit(8)),
    ("きゅう", Token::Digit(9)),
    ("じゅう", Token::Unit(10)),
    ("じゅっ", Token::Unit(10)),
    ("じっ", Token::Unit(10)),
    ("ひゃく", Token::Unit(100)),
    ("びゃく", Token::Unit(100)),
    ("ぴゃく", Token::Unit(100)),
    ("せん", Token::Unit(1000)),
    ("ぜん", Token::Unit(1000)),
    ("まん", Token::Myriad),
    ("に", Token::Digit(2)),
    ("ご", Token::Digit(5)),
    ("し", Token::Digit(4)),
    ("よ", Token::Digit(4)),
    ("く", Token::Digit(9)),
];

fn token_at(rest: &str) -> Option<(usize, Token)> {
    TOKENS
        .iter()
        .find(|(reading, _)| rest.starts_with(reading))
        .map(|&(reading, token)| (reading.len(), token))
}

/// The number built so far: whole groups of 万, the group being read, and a digit waiting
/// for its unit.
#[derive(Clone, Copy, Default)]
struct Reading {
    myriads: u64,
    group: u64,
    digit: Option<u64>,
    /// The last unit in the group, so that units only get smaller (にせんひゃく, not ひゃくせん).
    last_unit: Option<u64>,
}

impl Reading {
    fn value(&self) -> u64 {
        self.myriads + self.group + self.digit.unwrap_or(0)
    }

    fn with(mut self, token: Token) -> Option<Reading> {
        match token {
            Token::Digit(d) => {
                self.digit.is_none().then_some(())?;
                self.digit = Some(d);
            }
            Token::Unit(unit) => {
                self.last_unit
                    .is_none_or(|last| unit < last)
                    .then_some(())?;
                self.group += self.digit.take().unwrap_or(1) * unit;
                self.last_unit = Some(unit);
            }
            Token::Myriad => {
                let group = self.group + self.digit.take().unwrap_or(0);
                (group > 0).then_some(())?;
                self.myriads += group * MAX_UNIT_STEP;
                self.group = 0;
                self.last_unit = None;
            }
        }
        Some(self)
    }
}

/// Every prefix of `rest` that reads a number of `MIN_VALUE` or more, with its length in
/// bytes and its value, shortest first.
pub(super) fn numerals(rest: &str) -> Vec<(usize, u64)> {
    let mut found = Vec::new();
    let (mut len, mut reading) = (0, Reading::default());
    while let Some((token_len, token)) = token_at(&rest[len..]) {
        let Some(next) = reading.with(token) else {
            break;
        };
        reading = next;
        len += token_len;
        if reading.value() >= MIN_VALUE {
            found.push((len, reading.value()));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value_of(reading: &str) -> Option<u64> {
        numerals(reading)
            .into_iter()
            .find(|&(len, _)| len == reading.len())
            .map(|(_, value)| value)
    }

    #[test]
    fn numbers_are_read_by_their_units() {
        assert_eq!(value_of("じゅう"), Some(10));
        assert_eq!(value_of("にじゅう"), Some(20));
        assert_eq!(value_of("よんじゅうご"), Some(45));
        assert_eq!(value_of("ひゃく"), Some(100));
        assert_eq!(value_of("にせんご"), Some(2005));
        assert_eq!(value_of("ごじゅう"), Some(50));
        assert_eq!(value_of("せん"), Some(1000));
    }

    #[test]
    fn the_sound_changes_of_the_units_are_read() {
        assert_eq!(value_of("さんびゃく"), Some(300));
        assert_eq!(value_of("ろっぴゃく"), Some(600));
        assert_eq!(value_of("はっぴゃく"), Some(800));
        assert_eq!(value_of("さんぜん"), Some(3000));
        assert_eq!(value_of("はっせん"), Some(8000));
        assert_eq!(value_of("いっせん"), Some(1000));
        assert_eq!(value_of("じゅっ"), Some(10));
    }

    #[test]
    fn a_myriad_multiplies_the_group_before_it() {
        assert_eq!(value_of("いちまん"), Some(10_000));
        assert_eq!(value_of("じゅうまん"), Some(100_000));
        assert_eq!(value_of("にまんさんぜん"), Some(23_000));
        assert_eq!(value_of("じゅうにまんよんせんごひゃく"), Some(124_500));
    }

    #[test]
    fn every_prefix_that_is_a_number_is_a_candidate() {
        assert_eq!(
            numerals("にせんごねん"),
            [(9, 2000), (12, 2005)],
            "に alone is the dictionary's"
        );
        assert_eq!(numerals("にじゅうろくにち"), [(12, 20), (18, 26)]);
    }

    #[test]
    fn what_is_not_a_number_is_not_read() {
        assert_eq!(value_of("ごご"), None);
        assert_eq!(value_of("ひゃくせん"), None);
        assert_eq!(value_of("まん"), None);
        assert_eq!(value_of("きしゃ"), None);
        assert_eq!(numerals(""), []);
    }
}
