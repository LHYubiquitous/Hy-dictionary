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

/// Distinguishes full sentences (e.g. "She decided to back out of the deal."
/// or Chinese sentences) from dictionary headwords or short phrases.
pub fn is_sentence_query(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let ends_punct = trimmed
        .chars()
        .last()
        .is_some_and(|c| matches!(c, '.' | '!' | '?' | '。' | '！' | '？'));
    let cjk_count = trimmed
        .chars()
        .filter(|&c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
        .count();
    if cjk_count >= 6 || (cjk_count >= 3 && ends_punct) {
        return true;
    }
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.len() >= 5 {
        return true;
    }
    if words.len() >= 2 && ends_punct {
        return true;
    }
    false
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
            let lower = candidate.to_ascii_lowercase();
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
}
