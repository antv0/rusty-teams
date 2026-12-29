mod catalog;
mod checker;
mod dictionaries;

use std::collections::HashSet;
use std::ops::Range;

pub use catalog::{LANGUAGES, Language, default_languages, find, native_name};
pub use checker::{Speller, Spellers, words};
pub use dictionaries::{DictionaryFiles, decode, download, load, locate};

const ENABLED_KEY: &str = "spellcheck.enabled";
const LANGUAGES_KEY: &str = "spellcheck.languages";
const WORDS_KEY: &str = "spellcheck.words";

#[derive(Default)]
pub struct SpellcheckState {
    pub enabled: bool,
    pub languages: Vec<String>,
    pub own_words: HashSet<String>,
    pub spellers: Option<Spellers>,
    pub loading: bool,
    pub downloading: HashSet<String>,
    pub failed: HashSet<String>,
    pub generation: u64,
}

impl SpellcheckState {
    pub fn misspelled(&self, text: &str) -> Vec<Range<usize>> {
        match (&self.spellers, self.enabled) {
            (Some(spellers), true) => spellers.active(false).misspelled(text, &self.own_words),
            _ => Vec::new(),
        }
    }

    pub fn suggestions(&self, word: &str) -> Vec<String> {
        self.spellers
            .as_ref()
            .map(|spellers| spellers.active(false).suggestions(word))
            .unwrap_or_default()
    }
}

pub fn load_enabled(store: &store::Store) -> bool {
    store.meta(ENABLED_KEY).ok().flatten().as_deref() != Some("0")
}

pub fn save_enabled(store: &store::Store, enabled: bool) {
    if let Err(error) = store.set_meta(ENABLED_KEY, if enabled { "1" } else { "0" }) {
        log::warn!("saving {ENABLED_KEY} failed: {error}");
    }
}

fn is_english(code: &str) -> bool {
    code.split('-').next() == Some("en")
}

pub fn load_languages(store: &store::Store, fallback: &[&str]) -> Vec<String> {
    match store.meta(LANGUAGES_KEY).ok().flatten() {
        Some(saved) => saved
            .split(',')
            .filter(|code| find(code).is_some())
            .map(str::to_owned)
            .collect(),
        None => {
            let mut languages: Vec<_> = default_languages(fallback)
                .into_iter()
                .filter(|code| find(code).and_then(locate).is_some())
                .collect();
            if !languages.is_empty()
                && !languages.iter().any(|code| is_english(code))
                && let Some(english) = LANGUAGES
                    .iter()
                    .find(|language| is_english(language.code) && locate(language).is_some())
            {
                languages.push(english.code.to_owned());
            }
            languages
        }
    }
}

pub fn save_languages(store: &store::Store, languages: &[String]) {
    if let Err(error) = store.set_meta(LANGUAGES_KEY, &languages.join(",")) {
        log::warn!("saving {LANGUAGES_KEY} failed: {error}");
    }
}

pub fn load_own_words(store: &store::Store) -> HashSet<String> {
    store
        .meta(WORDS_KEY)
        .ok()
        .flatten()
        .map(|saved| {
            saved
                .lines()
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub fn save_own_words(store: &store::Store, words: &HashSet<String>) {
    let mut sorted: Vec<&str> = words.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    if let Err(error) = store.set_meta(WORDS_KEY, &sorted.join("\n")) {
        log::warn!("saving {WORDS_KEY} failed: {error}");
    }
}
