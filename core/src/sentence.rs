//! Phase 3 sentence detection and phrase-aware interactive tokenization.
//! Keeps sentence context intact so users can click words or multi-word
//! phrases (e.g. `back out of`) for dictionary lookup.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenKind {
    Phrase,
    Word,
    Separator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SentenceToken {
    pub text: String,
    pub lookup: String,
    pub kind: TokenKind,
}

/// Distinguishes full sentences (e.g. "She decided to back out of the deal.",
/// Chinese sentences, Russian multi-word sentences, or German clauses/sentences)
/// from dictionary headwords, short phrases, or abbreviations (e.g. "z. B.", "d. h.").
pub fn is_sentence_query(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    if is_german_abbreviation_query(trimmed) {
        return false;
    }
    let without_closing = trimmed.trim_end_matches(|c: char| {
        matches!(
            c,
            '»' | '«' | '‹' | '›' | '"' | '\'' | '“' | '”' | '‘' | '’' | ')' | ']' | '」' | '』' | '）'
        )
    });
    let ends_punct = without_closing
        .chars()
        .last()
        .is_some_and(|c| matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | '…'));
    let cjk_count = trimmed
        .chars()
        .filter(|&c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
        .count();
    let kana_count = trimmed
        .chars()
        .filter(|&c| ('\u{3040}'..='\u{30FF}').contains(&c))
        .count();
    let hangul_count = trimmed
        .chars()
        .filter(|&c| ('\u{AC00}'..='\u{D7AF}').contains(&c))
        .count();
    if cjk_count >= 6 || (cjk_count >= 3 && ends_punct) {
        return true;
    }
    if ends_punct && (kana_count >= 3 || hangul_count >= 3) {
        return true;
    }
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.len() >= 5 {
        return true;
    }
    if words.len() >= 2 && ends_punct {
        return true;
    }
    let cyrillic_words = words
        .iter()
        .filter(|w| w.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)))
        .count();
    if cyrillic_words >= 4 {
        return true;
    }
    let has_clause_punct = trimmed
        .chars()
        .any(|c| matches!(c, ',' | ';' | ':' | '—'));
    if words.len() >= 3 && has_clause_punct {
        return true;
    }
    false
}

fn is_german_abbreviation_query(trimmed: &str) -> bool {
    let collapsed = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = collapsed.to_lowercase();
    matches!(
        lower.as_str(),
        "z. b."
            | "z.b."
            | "d. h."
            | "d.h."
            | "u. a."
            | "u.a."
            | "u. s. w."
            | "usw."
            | "bzw."
            | "dr."
            | "prof."
            | "nr."
            | "ca."
            | "v. a."
            | "o. ä."
            | "s. o."
            | "s. u."
            | "i. d. r."
            | "m. e."
    )
}

/// Tokenizes a sentence into clickable words and multi-word phrases.
/// `is_known_phrase` lets the caller match phrases present in imported
/// dictionaries in addition to the built-in common phrasal verb list.
pub fn tokenize_sentence<F>(sentence: &str, mut is_known_phrase: F) -> Vec<SentenceToken>
where
    F: FnMut(&str) -> bool,
{
    let raw_spans = split_spans(sentence);
    let word_indices: Vec<usize> = raw_spans
        .iter()
        .enumerate()
        .filter_map(|(idx, (is_word, _))| is_word.then_some(idx))
        .collect();

    let mut out = Vec::new();
    let mut span_cursor = 0;
    let mut word_cursor = 0;

    while span_cursor < raw_spans.len() {
        let (is_word, text) = &raw_spans[span_cursor];
        if !*is_word {
            out.push(SentenceToken {
                text: text.clone(),
                lookup: String::new(),
                kind: TokenKind::Separator,
            });
            span_cursor += 1;
            continue;
        }

        // Try longest phrase window (up to 4 words) starting at `word_cursor`
        let mut matched_phrase: Option<(usize, String)> = None;
        let max_len = (word_indices.len() - word_cursor).min(4);
        for len in (2..=max_len).rev() {
            let end_span = word_indices[word_cursor + len - 1];
            // Only merge across plain space separators (don't merge across commas/periods)
            let contiguous_spaces = (span_cursor..end_span).all(|i| {
                raw_spans[i].0 || raw_spans[i].1.chars().all(|c| c.is_ascii_whitespace())
            });
            if !contiguous_spaces {
                continue;
            }
            let candidate = (word_cursor..word_cursor + len)
                .map(|wi| raw_spans[word_indices[wi]].1.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let lower = candidate.to_lowercase();
            if COMMON_PHRASES.contains(&lower.as_str()) || is_known_phrase(&lower) {
                matched_phrase = Some((end_span, candidate));
                break;
            }
        }

        if let Some((end_span, phrase_text)) = matched_phrase {
            let raw_text = raw_spans[span_cursor..=end_span]
                .iter()
                .map(|(_, s)| s.as_str())
                .collect::<String>();
            out.push(SentenceToken {
                text: raw_text,
                lookup: phrase_text,
                kind: TokenKind::Phrase,
            });
            // Advance word_cursor past merged words
            while word_cursor < word_indices.len() && word_indices[word_cursor] <= end_span {
                word_cursor += 1;
            }
            span_cursor = end_span + 1;
        } else {
            out.push(SentenceToken {
                text: text.clone(),
                lookup: text.clone(),
                kind: TokenKind::Word,
            });
            word_cursor += 1;
            span_cursor += 1;
        }
    }

    out
}

fn split_spans(input: &str) -> Vec<(bool, String)> {
    let mut spans = Vec::new();
    let mut cur = String::new();
    let mut cur_word: Option<bool> = None;

    for ch in input.chars() {
        let is_word = ch.is_alphanumeric() || ch == '\'' || ch == '-';
        match cur_word {
            Some(w) if w == is_word => cur.push(ch),
            Some(w) => {
                spans.push((w, std::mem::take(&mut cur)));
                cur.push(ch);
                cur_word = Some(is_word);
            }
            None => {
                cur.push(ch);
                cur_word = Some(is_word);
            }
        }
    }
    if let Some(w) = cur_word {
        if !cur.is_empty() {
            spans.push((w, cur));
        }
    }
    spans
}

const COMMON_PHRASES: &[&str] = &[
    "back out of",
    "take into account",
    "look forward to",
    "put up with",
    "get along with",
    "run out of",
    "come up with",
    "get rid of",
    "make up for",
    "catch up with",
    "carry out",
    "figure out",
    "find out",
    "give up",
    "point out",
    "set up",
    "turn down",
    "break down",
    "come across",
    "look up",
    "in order to",
    "as well as",
    "at least",
    "in fact",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_sentences_from_phrases() {
        assert!(!is_sentence_query("run"));
        assert!(!is_sentence_query("back out of"));
        assert!(is_sentence_query("She decided to back out of the deal."));
        assert!(is_sentence_query("What does this mean?"));
        assert!(is_sentence_query("このバスは空港に停まりますか？"));
        assert!(is_sentence_query("지금 문을 열었나요?"));
        assert!(!is_sentence_query("ありがとう"));
    }

    #[test]
    fn classifies_russian_words_vs_sentences_and_tokenizes_cyrillic() {
        // Single Russian words stay dictionary lookups (even with trailing punctuation)
        assert!(!is_sentence_query("привет"));
        assert!(!is_sentence_query("достопримечательность"));
        assert!(!is_sentence_query("Спасибо!"));
        // Short 2-word Russian phrase without punctuation stays dictionary-first
        assert!(!is_sentence_query("доброе утро"));
        // Multi-word Russian sentences are detected cleanly
        assert!(is_sentence_query("Как дела?"));
        assert!(is_sentence_query("Привет, как дела"));
        assert!(is_sentence_query("Я хочу выучить русский язык"));
        assert!(is_sentence_query("Он решил отказаться от сделки."));
        assert!(is_sentence_query("«Это отличный день!»"));

        let tokens = tokenize_sentence("Привет, как дела?", |_| false);
        let words: Vec<&str> = tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Word)
            .map(|t| t.lookup.as_str())
            .collect();
        assert_eq!(words, vec!["Привет", "как", "дела"]);
    }

    #[test]
    fn tokenizes_back_out_of_as_single_phrase() {
        let tokens = tokenize_sentence("She decided to back out of the deal.", |_| false);
        let phrases: Vec<&str> = tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Phrase)
            .map(|t| t.lookup.as_str())
            .collect();
        assert_eq!(phrases, vec!["back out of"]);
        let words: Vec<&str> = tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Word)
            .map(|t| t.lookup.as_str())
            .collect();
        assert_eq!(words, vec!["She", "decided", "to", "the", "deal"]);
    }

    #[test]
    fn classifies_german_words_abbreviations_and_sentences() {
        // Single German words & long compound nouns stay dictionary lookups
        assert!(!is_sentence_query("Straße"));
        assert!(!is_sentence_query("Geschwindigkeitsbegrenzung"));
        assert!(!is_sentence_query("Danke!"));
        // Common German abbreviations stay dictionary lookups
        assert!(!is_sentence_query("z. B."));
        assert!(!is_sentence_query("d. h."));
        assert!(!is_sentence_query("u. a."));
        assert!(!is_sentence_query("bzw."));
        assert!(!is_sentence_query("Dr. Müller"));
        assert!(!is_sentence_query("Nr. 5"));
        // German sentences, clauses & typographic quotes classify as sentences
        assert!(is_sentence_query("Wie geht es dir?"));
        assert!(is_sentence_query("Ich habe das Buch nicht gelesen."));
        assert!(is_sentence_query("„Größe, Übung und Straße in München.“"));
        assert!(is_sentence_query("«Das ist ein guter Plan!»"));
        assert!(is_sentence_query("Heute regnet es, aber morgen"));

        let tokens = tokenize_sentence("Größe, Übung und Straße in München.", |_| false);
        let words: Vec<&str> = tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Word)
            .map(|t| t.lookup.as_str())
            .collect();
        assert_eq!(words, vec!["Größe", "Übung", "und", "Straße", "in", "München"]);
    }
}
