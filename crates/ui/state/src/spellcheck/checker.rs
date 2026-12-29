use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

const APOSTROPHES: [char; 2] = ['\'', '\u{2019}'];
const SUGGESTION_LIMIT: usize = 5;

/// Keep both sets loaded so a composer can switch without reading dictionary files again.
pub struct Spellers {
    preferred: Arc<Speller>,
    english: Option<Arc<Speller>>,
}

impl Spellers {
    pub fn new(
        dictionaries: impl IntoIterator<Item = (&'static str, spellbook::Dictionary)>,
    ) -> Self {
        let (english, preferred): (Vec<_>, Vec<_>) = dictionaries
            .into_iter()
            .partition(|(code, _)| super::is_english(code));
        let (preferred, english) = if preferred.is_empty() {
            (english, None)
        } else {
            (
                preferred,
                (!english.is_empty()).then(|| Arc::new(Speller::new(english))),
            )
        };
        Self {
            preferred: Arc::new(Speller::new(preferred)),
            english,
        }
    }

    pub fn active(&self, english: bool) -> &Arc<Speller> {
        match &self.english {
            Some(speller) if english => speller,
            _ => &self.preferred,
        }
    }

    pub fn alternative(&self, english: bool) -> Option<&Arc<Speller>> {
        self.english.as_ref().map(|_| self.active(!english))
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn from_word_lists(lists: &[(&'static str, &str)]) -> Self {
        Self::new(lists.iter().map(|&(code, words)| {
            (
                code,
                spellbook::Dictionary::new("SET UTF-8\n", words).unwrap(),
            )
        }))
    }
}

pub struct Speller {
    dictionaries: Vec<(&'static str, spellbook::Dictionary)>,
}

impl Speller {
    fn new(dictionaries: Vec<(&'static str, spellbook::Dictionary)>) -> Self {
        Self { dictionaries }
    }

    pub fn languages(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.dictionaries.iter().map(|(code, _)| *code)
    }

    pub fn language_label(&self) -> Option<String> {
        let mut codes = self.languages();
        let mut label = codes.next()?.split('-').next()?.to_ascii_uppercase();
        if codes.next().is_some() {
            label.push('+');
        }
        Some(label)
    }

    pub fn is_empty(&self) -> bool {
        self.dictionaries.is_empty()
    }

    pub fn check(&self, word: &str, own_words: &HashSet<String>) -> bool {
        self.dictionaries.is_empty()
            || own_words.contains(word)
            || own_words.contains(&word.to_lowercase())
            || self
                .dictionaries
                .iter()
                .any(|(_, dictionary)| dictionary.check(word))
    }

    pub fn misspelled(&self, text: &str, own_words: &HashSet<String>) -> Vec<Range<usize>> {
        if self.dictionaries.is_empty() {
            return Vec::new();
        }
        words(text)
            .into_iter()
            .filter(|range| !self.check(&text[range.clone()], own_words))
            .collect()
    }

    pub fn suggestions(&self, word: &str) -> Vec<String> {
        let mut suggestions: Vec<String> = Vec::new();
        let mut found = Vec::new();
        for (_, dictionary) in &self.dictionaries {
            found.clear();
            dictionary.suggest(word, &mut found);
            for suggestion in found.drain(..) {
                if !suggestions.contains(&suggestion) {
                    suggestions.push(suggestion);
                }
            }
        }
        let word: Vec<char> = word.to_lowercase().chars().collect();
        suggestions.sort_by_cached_key(|suggestion| {
            let candidate: Vec<char> = suggestion.to_lowercase().chars().collect();
            edit_distance(&word, &candidate)
        });
        suggestions.truncate(SUGGESTION_LIMIT);
        suggestions
    }
}

fn edit_distance(left: &[char], right: &[char]) -> usize {
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    let mut before_previous = previous.clone();
    for (row, left_char) in left.iter().enumerate() {
        let mut current = vec![row + 1; right.len() + 1];
        for (column, right_char) in right.iter().enumerate() {
            let cost = usize::from(left_char != right_char);
            current[column + 1] = (previous[column] + cost)
                .min(previous[column + 1] + 1)
                .min(current[column] + 1);
            if row > 0
                && column > 0
                && *left_char == right[column - 1]
                && left[row - 1] == *right_char
            {
                current[column + 1] = current[column + 1].min(before_previous[column - 1] + 1);
            }
        }
        before_previous = std::mem::replace(&mut previous, current);
    }
    previous[right.len()]
}

fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || APOSTROPHES.contains(&character)
}

fn skips_chunk(chunk: &str) -> bool {
    chunk.contains("://")
        || chunk.starts_with("www.")
        || chunk.contains('@')
        || chunk.contains('/')
        || chunk.contains('\\')
        || chunk.starts_with('#')
}

fn checkable(word: &str) -> bool {
    word.chars()
        .filter(|character| character.is_alphabetic())
        .count()
        > 1
        && !word.chars().any(|character| character.is_numeric())
        && !(word.chars().all(|character| !character.is_lowercase()))
}

pub fn words(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut chunk_start = 0;
    for (index, character) in text.char_indices().chain([(text.len(), ' ')]) {
        if !character.is_whitespace() {
            continue;
        }
        let chunk = &text[chunk_start..index];
        if !chunk.is_empty() && !skips_chunk(chunk) {
            words_in_chunk(chunk, chunk_start, &mut ranges);
        }
        chunk_start = index + character.len_utf8();
    }
    ranges
}

fn words_in_chunk(chunk: &str, offset: usize, ranges: &mut Vec<Range<usize>>) {
    let mut start = None;
    for (index, character) in chunk.char_indices().chain([(chunk.len(), ' ')]) {
        match (start, is_word_char(character)) {
            (None, true) => start = Some(index),
            (Some(begin), false) => {
                start = None;
                let word = chunk[begin..index].trim_matches(APOSTROPHES.as_slice());
                if checkable(word) {
                    let begin = begin + chunk[begin..index].find(word).unwrap_or(0);
                    ranges.push(offset + begin..offset + begin + word.len());
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{Speller, Spellers, words};

    fn texts(text: &str) -> Vec<&str> {
        words(text).into_iter().map(|range| &text[range]).collect()
    }

    #[test]
    fn words_skip_links_mentions_numbers_and_acronyms() {
        assert_eq!(
            texts("See https://exampel.com, mail ada@exampel.com or #tagg: it's v2 NASA ok"),
            ["See", "mail", "or", "it's", "ok"]
        );
    }

    #[test]
    fn quotes_and_punctuation_do_not_belong_to_the_word() {
        assert_eq!(
            texts("'quoted', (word)... don’t"),
            ["quoted", "word", "don’t"]
        );
    }

    #[test]
    fn ranges_are_byte_offsets() {
        let text = "Zażółć gęślą jaźń";
        let ranges = words(text);
        assert_eq!(&text[ranges[1].clone()], "gęślą");
    }

    #[test]
    fn own_words_and_any_dictionary_accept_a_word() {
        let english = spellbook::Dictionary::new("SET UTF-8\n", "2\nhello\nworld\n").unwrap();
        let polish = spellbook::Dictionary::new("SET UTF-8\n", "1\ncześć\n").unwrap();
        let speller = Speller::new(vec![("en-US", english), ("pl", polish)]);
        let own = HashSet::from(["rusty".to_owned()]);
        let text = "hello cześć wrold Rusty";
        let wrong: Vec<_> = speller
            .misspelled(text, &own)
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(wrong, ["wrold"]);
        assert!(speller.suggestions("wrold").contains(&"world".to_owned()));
    }

    #[test]
    fn suggestions_follow_the_selected_dictionaries_and_share_personal_words() {
        let spellers = Spellers::from_word_lists(&[
            ("en-GB", "1\ncolour\n"),
            ("en-US", "1\ncolor\n"),
            ("fr", "1\ncouleur\n"),
        ]);
        let own = HashSet::from(["rusty".to_owned()]);
        let preferred = spellers.active(false);
        let english = spellers.active(true);
        assert!(preferred.misspelled("couleur Rusty", &own).is_empty());
        assert!(english.misspelled("color colour Rusty", &own).is_empty());
        assert_eq!(preferred.suggestions("couelur"), ["couleur"]);
        assert!(
            !english
                .suggestions("couelur")
                .iter()
                .any(|word| word == "couleur")
        );
        assert!(
            english
                .suggestions("colro")
                .iter()
                .any(|word| word == "color")
        );
    }

    #[test]
    fn a_single_available_language_stays_active_for_both_preferences() {
        for code in ["fr", "en-GB"] {
            let spellers = Spellers::from_word_lists(&[(code, "1\ntest\n")]);
            for english in [false, true] {
                assert!(spellers.alternative(english).is_none());
                assert_eq!(
                    spellers.active(english).misspelled("tset", &HashSet::new()),
                    [0..4]
                );
            }
        }
    }

    #[test]
    fn closer_suggestions_come_first() {
        let dictionary =
            spellbook::Dictionary::new("SET UTF-8\nTRY adeinc\n", "2\ncandida\ncandidate\n")
                .unwrap();
        let speller = Speller::new(vec![("en-US", dictionary)]);
        assert_eq!(
            speller.suggestions("candiate").first().map(String::as_str),
            Some("candidate")
        );
        assert_eq!(super::edit_distance(&['a', 'b'], &['b', 'a']), 1);
    }

    #[test]
    fn without_dictionaries_nothing_is_misspelled() {
        let speller = Speller::new(Vec::new());
        assert!(speller.misspelled("qwrty zxcv", &HashSet::new()).is_empty());
    }
}
