//! Lightweight English query normalization and inflection/phrase candidate
//! generation for P1-04. Purely lexical; never invents dictionary content.

/// Collapses runs of whitespace into single ASCII spaces and trims ends.
pub fn normalize_query(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Returns candidate base forms (lemmas) for a single English word, in
/// priority order, excluding `word` itself.
pub fn inflection_candidates(word: &str) -> Vec<String> {
    let lower = word.to_ascii_lowercase();
    if lower.is_empty() || lower.contains(' ') {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && s != lower && !out.contains(&s) {
            out.push(s);
        }
    };

    for &(form, base) in IRREGULARS {
        if form == lower {
            push(base.to_owned());
        }
    }

    // Plural / 3rd-person singular -s / -es / -ies
    if let Some(stem) = lower.strip_suffix("ies") {
        if stem.len() >= 2 {
            push(format!("{stem}y"));
        }
    }
    if let Some(stem) = lower.strip_suffix("ves") {
        if stem.len() >= 2 {
            push(format!("{stem}f"));
            push(format!("{stem}fe"));
        }
    }
    if let Some(stem) = lower.strip_suffix("es") {
        if stem.len() >= 2 {
            push(format!("{stem}e"));
            push(stem.to_owned());
        }
    }
    if let Some(stem) = lower.strip_suffix('s') {
        if stem.len() >= 2 && !lower.ends_with("ss") {
            push(stem.to_owned());
        }
    }

    // Past / participle -ed / -ied
    if let Some(stem) = lower.strip_suffix("ied") {
        if stem.len() >= 2 {
            push(format!("{stem}y"));
        }
    }
    if let Some(stem) = lower.strip_suffix("ed") {
        if stem.len() >= 2 {
            push(format!("{stem}e"));
            push(stem.to_owned());
            if let Some(undoubled) = undouble_trailing(stem) {
                push(undoubled);
            }
        }
    }

    // Progressive / gerund -ing
    if let Some(stem) = lower.strip_suffix("ing") {
        if stem.len() >= 2 {
            push(stem.to_owned());
            push(format!("{stem}e"));
            if let Some(undoubled) = undouble_trailing(stem) {
                push(undoubled);
            }
            if let Some(ie_stem) = stem.strip_suffix('y') {
                if !ie_stem.is_empty() {
                    push(format!("{ie_stem}ie"));
                }
            }
        }
    }

    // Comparative / superlative -er / -est / -ier / -iest
    if let Some(stem) = lower.strip_suffix("ier") {
        if stem.len() >= 2 {
            push(format!("{stem}y"));
        }
    } else if let Some(stem) = lower.strip_suffix("er") {
        if stem.len() >= 2 {
            push(format!("{stem}e"));
            push(stem.to_owned());
            if let Some(undoubled) = undouble_trailing(stem) {
                push(undoubled);
            }
        }
    }
    if let Some(stem) = lower.strip_suffix("iest") {
        if stem.len() >= 2 {
            push(format!("{stem}y"));
        }
    } else if let Some(stem) = lower.strip_suffix("est") {
        if stem.len() >= 2 {
            push(format!("{stem}e"));
            push(stem.to_owned());
            if let Some(undoubled) = undouble_trailing(stem) {
                push(undoubled);
            }
        }
    }

    out
}

/// For multi-word queries like "backed out of", yields phrases with the first
/// word lemmatized (e.g. "back out of").
pub fn phrase_inflection_candidates(phrase: &str) -> Vec<String> {
    let mut parts = phrase.split_whitespace();
    let Some(first) = parts.next() else {
        return Vec::new();
    };
    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() {
        return Vec::new();
    }
    let tail = rest.join(" ");
    inflection_candidates(first)
        .into_iter()
        .map(|lemma| format!("{lemma} {tail}"))
        .collect()
}

/// Longest-first proper multi-word prefixes (>= 2 words) of a phrase, e.g. for
/// "back out of" -> ["back out"]. Never degrades a multi-word term down to a
/// single unrelated first word (e.g. "Generative Language API" -> "Generative").
pub fn phrase_prefixes(phrase: &str) -> Vec<String> {
    let words: Vec<&str> = phrase.split_whitespace().collect();
    if words.len() <= 2 {
        return Vec::new();
    }
    (2..words.len())
        .rev()
        .map(|len| words[..len].join(" "))
        .collect()
}

fn undouble_trailing(stem: &str) -> Option<String> {
    let bytes = stem.as_bytes();
    if bytes.len() >= 2 {
        let last = bytes[bytes.len() - 1];
        let prev = bytes[bytes.len() - 2];
        if last == prev && last.is_ascii_alphabetic() && !matches!(last, b'a' | b'e' | b'i' | b'o' | b'u' | b's' | b'l' | b'z') {
            return Some(stem[..stem.len() - 1].to_owned());
        }
        // Double 'l' in British/American spelling (e.g. travelled -> travel)
        if last == prev && last == b'l' && bytes.len() >= 3 {
            return Some(stem[..stem.len() - 1].to_owned());
        }
    }
    None
}

const IRREGULARS: &[(&str, &str)] = &[
    // Common irregular verbs
    ("am", "be"),
    ("is", "be"),
    ("are", "be"),
    ("was", "be"),
    ("were", "be"),
    ("been", "be"),
    ("being", "be"),
    ("has", "have"),
    ("had", "have"),
    ("having", "have"),
    ("does", "do"),
    ("did", "do"),
    ("done", "do"),
    ("went", "go"),
    ("gone", "go"),
    ("goes", "go"),
    ("ran", "run"),
    ("saw", "see"),
    ("seen", "see"),
    ("came", "come"),
    ("took", "take"),
    ("taken", "take"),
    ("made", "make"),
    ("got", "get"),
    ("gotten", "get"),
    ("gave", "give"),
    ("given", "give"),
    ("found", "find"),
    ("thought", "think"),
    ("told", "tell"),
    ("became", "become"),
    ("left", "leave"),
    ("felt", "feel"),
    ("brought", "bring"),
    ("began", "begin"),
    ("begun", "begin"),
    ("kept", "keep"),
    ("held", "hold"),
    ("wrote", "write"),
    ("written", "write"),
    ("stood", "stand"),
    ("heard", "hear"),
    ("meant", "mean"),
    ("met", "meet"),
    ("paid", "pay"),
    ("sat", "sit"),
    ("spoke", "speak"),
    ("spoken", "speak"),
    ("led", "lead"),
    ("grew", "grow"),
    ("grown", "grow"),
    ("lost", "lose"),
    ("fell", "fall"),
    ("fallen", "fall"),
    ("sent", "send"),
    ("built", "build"),
    ("understood", "understand"),
    ("drew", "draw"),
    ("drawn", "draw"),
    ("broke", "break"),
    ("broken", "break"),
    ("spent", "spend"),
    ("rose", "rise"),
    ("risen", "rise"),
    ("drove", "drive"),
    ("driven", "drive"),
    ("bought", "buy"),
    ("wore", "wear"),
    ("worn", "wear"),
    ("chose", "choose"),
    ("chosen", "choose"),
    ("taught", "teach"),
    ("caught", "catch"),
    ("fought", "fight"),
    ("sold", "sell"),
    ("slept", "sleep"),
    ("won", "win"),
    ("hung", "hang"),
    ("struck", "strike"),
    ("swam", "swim"),
    ("swum", "swim"),
    ("sang", "sing"),
    ("sung", "sing"),
    ("drank", "drink"),
    ("drunk", "drink"),
    ("ate", "eat"),
    ("eaten", "eat"),
    ("flew", "fly"),
    ("flown", "fly"),
    ("forgave", "forgive"),
    ("forgiven", "forgive"),
    ("forgot", "forget"),
    ("forgotten", "forget"),
    ("froze", "freeze"),
    ("frozen", "freeze"),
    ("hid", "hide"),
    ("hidden", "hide"),
    ("rode", "ride"),
    ("ridden", "ride"),
    ("shook", "shake"),
    ("shaken", "shake"),
    ("stole", "steal"),
    ("stolen", "steal"),
    ("swore", "swear"),
    ("sworn", "swear"),
    ("tore", "tear"),
    ("torn", "tear"),
    ("threw", "throw"),
    ("thrown", "throw"),
    ("woke", "wake"),
    ("woken", "wake"),
    ("said", "say"),
    ("knew", "know"),
    ("known", "know"),
    ("lay", "lie"),
    ("lain", "lie"),
    // Irregular nouns
    ("children", "child"),
    ("men", "man"),
    ("women", "woman"),
    ("people", "person"),
    ("feet", "foot"),
    ("teeth", "tooth"),
    ("mice", "mouse"),
    ("geese", "goose"),
    ("oxen", "ox"),
    ("indices", "index"),
    ("matrices", "matrix"),
    ("criteria", "criterion"),
    ("phenomena", "phenomenon"),
    // Irregular adjectives / adverbs
    ("better", "good"),
    ("best", "good"),
    ("worse", "bad"),
    ("worst", "bad"),
    ("more", "much"),
    ("most", "much"),
    ("less", "little"),
    ("least", "little"),
    ("farther", "far"),
    ("farthest", "far"),
    ("further", "far"),
    ("furthest", "far"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_whitespace() {
        assert_eq!(normalize_query("  back   out\tof  "), "back out of");
    }

    #[test]
    fn inflections_cover_irregular_and_regular() {
        assert!(inflection_candidates("went").contains(&"go".to_owned()));
        assert!(inflection_candidates("running").contains(&"run".to_owned()));
        assert!(inflection_candidates("studies").contains(&"study".to_owned()));
        assert!(inflection_candidates("stopped").contains(&"stop".to_owned()));
        assert!(inflection_candidates("making").contains(&"make".to_owned()));
        assert!(inflection_candidates("better").contains(&"good".to_owned()));
        assert!(inflection_candidates("children").contains(&"child".to_owned()));
    }

    #[test]
    fn phrase_candidates_and_prefixes() {
        assert!(phrase_inflection_candidates("backed out of").contains(&"back out of".to_owned()));
        assert_eq!(phrase_prefixes("back out of"), vec!["back out"]);
        assert_eq!(
            phrase_prefixes("get out of hand"),
            vec!["get out of", "get out"]
        );
        assert!(phrase_prefixes("Generative Language").is_empty());
        assert!(phrase_prefixes("run").is_empty());
    }
}
