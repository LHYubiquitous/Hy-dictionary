//! Lightweight query normalization and inflection/phrase candidate generation
//! for English and Russian. Purely lexical; never invents dictionary content.

/// Strips Russian combining stress marks (`\u{0301}` acute, `\u{0300}` grave)
/// and collapses runs of whitespace into single ASCII spaces.
pub fn normalize_query(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|&c| c != '\u{0301}' && c != '\u{0300}')
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn has_cyrillic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}

/// Returns candidate base forms (lemmas) for a single English or Russian word,
/// in priority order, excluding `word` itself.
pub fn inflection_candidates(word: &str) -> Vec<String> {
    let cleaned = normalize_query(word);
    let lower = cleaned.to_lowercase();
    if lower.is_empty() || lower.contains(' ') {
        return Vec::new();
    }
    if has_cyrillic(&lower) {
        return russian_inflection_candidates(&lower);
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

fn russian_inflection_candidates(lower: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && s != lower && !out.contains(&s) && out.len() < 48 {
            out.push(s);
        }
    };

    // 1. High-priority `ё` <-> `е` orthographic variants (e.g. `еще` <-> `ещё`, `всё` <-> `все`)
    if lower.contains('ё') {
        push(lower.replace('ё', "е"));
    }
    if lower.contains('е') {
        let e_positions: Vec<usize> = lower.match_indices('е').map(|(i, _)| i).collect();
        if e_positions.len() <= 3 {
            for pos in e_positions {
                let mut variant = String::with_capacity(lower.len() + 2);
                variant.push_str(&lower[..pos]);
                variant.push('ё');
                variant.push_str(&lower[pos + 'е'.len_utf8()..]);
                push(variant);
            }
        }
    }

    // 2. High-frequency irregular Russian forms
    let forms_to_check: Vec<String> = if lower.contains('ё') {
        vec![lower.to_owned(), lower.replace('ё', "е")]
    } else {
        vec![lower.to_owned()]
    };
    for probe in &forms_to_check {
        for &(form, base) in RUSSIAN_IRREGULARS {
            if form == probe {
                push(base.to_owned());
                if base.contains('ё') {
                    push(base.replace('ё', "е"));
                }
            }
        }
    }

    // 3. Reflexive verbs (`-ся` / `-сь` -> `...ться`)
    if let Some(base_no_refl) = lower.strip_suffix("ся").or_else(|| lower.strip_suffix("сь")) {
        if base_no_refl.chars().count() >= 3 {
            for verb_inf in russian_verb_infinitives(base_no_refl) {
                push(format!("{verb_inf}ся"));
                push(verb_inf);
            }
        }
    }

    // 4. Productive verb conjugations & past tense -> infinitive
    for verb_inf in russian_verb_infinitives(lower) {
        push(verb_inf);
    }

    // 5. Adjective case/gender/plural endings -> masc nominative (`-ый`, `-ий`, `-ой`)
    for &(suf, min_stem) in &[
        ("ого", 2usize),
        ("его", 2),
        ("ому", 2),
        ("ему", 2),
        ("ыми", 2),
        ("ими", 2),
        ("ую", 2),
        ("юю", 2),
        ("ая", 2),
        ("яя", 2),
        ("ое", 2),
        ("ее", 2),
        ("ые", 2),
        ("ие", 2),
        ("ой", 2),
        ("ей", 2),
        ("ым", 2),
        ("им", 2),
        ("ых", 2),
        ("их", 2),
        ("ом", 2),
        ("ем", 2),
    ] {
        if let Some(stem) = lower.strip_suffix(suf) {
            if stem.chars().count() >= min_stem {
                push(format!("{stem}ый"));
                push(format!("{stem}ий"));
                push(format!("{stem}ой"));
            }
        }
    }

    // 6. Noun 6-case & plural endings (longest suffixes first)
    for &(suf, replacements) in RUSSIAN_NOUN_SUFFIXES {
        if let Some(stem) = lower.strip_suffix(suf) {
            if stem.chars().count() >= 2 {
                for &rep in replacements {
                    push(format!("{stem}{rep}"));
                }
            }
        }
    }

    out
}

fn russian_verb_infinitives(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    let rules: &[(&str, &[&str])] = &[
        ("аешь", &["ать"]),
        ("аете", &["ать"]),
        ("ает", &["ать"]),
        ("аем", &["ать"]),
        ("ают", &["ать"]),
        ("аю", &["ать"]),
        ("яешь", &["ять"]),
        ("яете", &["ять"]),
        ("яет", &["ять"]),
        ("яем", &["ять"]),
        ("яют", &["ять"]),
        ("яю", &["ять"]),
        ("уешь", &["овать", "евать"]),
        ("уете", &["овать", "евать"]),
        ("ует", &["овать", "евать"]),
        ("уем", &["овать", "евать"]),
        ("уют", &["овать", "евать"]),
        ("ую", &["овать", "евать"]),
        ("ишь", &["ить", "еть", "ать"]),
        ("ите", &["ить", "еть", "ать"]),
        ("ит", &["ить", "еть", "ать"]),
        ("им", &["ить", "еть", "ать"]),
        ("ят", &["ить", "еть", "ять"]),
        ("ат", &["ать", "ить", "еть"]),
        ("ешь", &["ать", "еть", "ить"]),
        ("ете", &["ать", "еть", "ить"]),
        ("ёшь", &["ать", "еть", "ти"]),
        ("ёте", &["ать", "еть", "ти"]),
        ("ет", &["ать", "еть", "ить"]),
        ("ем", &["ать", "еть", "ить"]),
        ("ёт", &["ать", "еть", "ти"]),
        ("ём", &["ать", "еть", "ти"]),
        ("ут", &["ать", "уть", "ти"]),
        ("ют", &["ать", "ять", "ить"]),
        ("ала", &["ать"]),
        ("ало", &["ать"]),
        ("али", &["ать"]),
        ("ал", &["ать"]),
        ("ила", &["ить"]),
        ("ило", &["ить"]),
        ("или", &["ить"]),
        ("ил", &["ить"]),
        ("ела", &["еть"]),
        ("ело", &["еть"]),
        ("ели", &["еть"]),
        ("ел", &["еть"]),
        ("яла", &["ять"]),
        ("яло", &["ять"]),
        ("яли", &["ять"]),
        ("ял", &["ять"]),
        ("ула", &["уть"]),
        ("уло", &["уть"]),
        ("ули", &["уть"]),
        ("ул", &["уть"]),
        ("ла", &["ть"]),
        ("ло", &["ть"]),
        ("ли", &["ть"]),
        ("л", &["ть"]),
        ("ю", &["ить", "ать", "еть", "ять"]),
        ("у", &["ить", "ать", "уть"]),
    ];
    for &(suf, infs) in rules {
        if let Some(stem) = word.strip_suffix(suf) {
            if stem.chars().count() >= 2 {
                for &inf in infs {
                    let cand = format!("{stem}{inf}");
                    if !out.contains(&cand) {
                        out.push(cand);
                    }
                }
            }
        }
    }
    out
}

const RUSSIAN_NOUN_SUFFIXES: &[(&str, &[&str])] = &[
    ("ами", &["", "а", "о"]),
    ("ями", &["я", "ь", "е", "й", "ие", "ия"]),
    ("ах", &["", "а", "о"]),
    ("ях", &["я", "ь", "е", "й", "ие", "ия"]),
    ("ам", &["", "а", "о"]),
    ("ям", &["я", "ь", "е", "й", "ие", "ия"]),
    ("ов", &["", "о"]),
    ("ев", &["й", "е", "ь", ""]),
    ("ёв", &["й", "ь", ""]),
    ("ей", &["ь", "я", "й", ""]),
    ("ом", &["", "о"]),
    ("ем", &["е", "ь", "й", ""]),
    ("ём", &["ь", "й", ""]),
    ("ой", &["а", ""]),
    ("ою", &["а"]),
    ("ею", &["я"]),
    ("ии", &["ия", "ие", "ий"]),
    ("ию", &["ия", "ие", "ий"]),
    ("ий", &["ие", "ия"]),
    ("а", &["", "о"]),
    ("я", &["ь", "й", "е"]),
    ("у", &["а", "", "о"]),
    ("ю", &["я", "ь", "й", "е"]),
    ("е", &["а", "я", "", "о", "ь", "й"]),
    ("ы", &["а", ""]),
    ("и", &["а", "я", "ь", "", "й"]),
    ("о", &[""]),
];

const RUSSIAN_IRREGULARS: &[(&str, &str)] = &[
    ("люди", "человек"),
    ("людей", "человек"),
    ("людям", "человек"),
    ("людьми", "человек"),
    ("людях", "человек"),
    ("дети", "ребёнок"),
    ("детей", "ребёнок"),
    ("детям", "ребёнок"),
    ("детьми", "ребёнок"),
    ("детях", "ребёнок"),
    ("лет", "год"),
    ("времени", "время"),
    ("времена", "время"),
    ("времён", "время"),
    ("времен", "время"),
    ("имени", "имя"),
    ("имена", "имя"),
    ("имён", "имя"),
    ("иду", "идти"),
    ("идёшь", "идти"),
    ("идешь", "идти"),
    ("идёт", "идти"),
    ("идет", "идти"),
    ("идём", "идти"),
    ("идем", "идти"),
    ("идёте", "идти"),
    ("идете", "идти"),
    ("идут", "идти"),
    ("шёл", "идти"),
    ("шел", "идти"),
    ("шла", "идти"),
    ("шло", "идти"),
    ("шли", "идти"),
    ("был", "быть"),
    ("была", "быть"),
    ("было", "быть"),
    ("были", "быть"),
    ("буду", "быть"),
    ("будешь", "быть"),
    ("будет", "быть"),
    ("будем", "быть"),
    ("будете", "быть"),
    ("будут", "быть"),
    ("будь", "быть"),
    ("могу", "мочь"),
    ("можешь", "мочь"),
    ("может", "мочь"),
    ("можем", "мочь"),
    ("можете", "мочь"),
    ("могут", "мочь"),
    ("мог", "мочь"),
    ("могла", "мочь"),
    ("могло", "мочь"),
    ("могли", "мочь"),
    ("хочу", "хотеть"),
    ("хочешь", "хотеть"),
    ("хочет", "хотеть"),
    ("хотим", "хотеть"),
    ("хотите", "хотеть"),
    ("хотят", "хотеть"),
    ("вижу", "видеть"),
    ("видишь", "видеть"),
    ("видит", "видеть"),
    ("пишу", "писать"),
    ("пишешь", "писать"),
    ("пишет", "писать"),
    ("пишут", "писать"),
    ("скажу", "сказать"),
    ("скажешь", "сказать"),
    ("скажет", "сказать"),
    ("беру", "брать"),
    ("берёшь", "брать"),
    ("берешь", "брать"),
    ("берёт", "брать"),
    ("берет", "брать"),
    ("даю", "дать"),
    ("даёшь", "дать"),
    ("даёт", "дать"),
    ("дал", "дать"),
    ("дала", "дать"),
    ("ем", "есть"),
    ("ешь", "есть"),
    ("ест", "есть"),
    ("едим", "есть"),
    ("едят", "есть"),
    ("живу", "жить"),
    ("живёшь", "жить"),
    ("живёт", "жить"),
    ("живет", "жить"),
    ("стану", "стать"),
    ("станет", "стать"),
    ("пойду", "пойти"),
    ("пойдёт", "пойти"),
    ("пойдет", "пойти"),
    ("пошёл", "пойти"),
    ("пошел", "пойти"),
    ("приду", "прийти"),
    ("придёт", "прийти"),
    ("придет", "прийти"),
    ("пришёл", "прийти"),
    ("пришел", "прийти"),
    ("лучше", "хороший"),
    ("лучший", "хороший"),
    ("хуже", "плохой"),
    ("худший", "плохой"),
    ("больше", "большой"),
    ("меньше", "маленький"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_whitespace() {
        assert_eq!(normalize_query("  back   out\tof  "), "back out of");
        assert_eq!(normalize_query("приве\u{0301}т   ми\u{0301}р"), "привет мир");
    }

    #[test]
    fn russian_inflections_and_yo_normalization() {
        assert!(inflection_candidates("еще").contains(&"ещё".to_owned()));
        assert!(inflection_candidates("всё").contains(&"все".to_owned()));
        assert!(inflection_candidates("книгу").contains(&"книга".to_owned()));
        assert!(inflection_candidates("книгах").contains(&"книга".to_owned()));
        assert!(inflection_candidates("читаю").contains(&"читать".to_owned()));
        assert!(inflection_candidates("читал").contains(&"читать".to_owned()));
        assert!(inflection_candidates("русского").contains(&"русский".to_owned()));
        assert!(inflection_candidates("люди").contains(&"человек".to_owned()));
        assert!(inflection_candidates("шёл").contains(&"идти".to_owned()));
        assert!(inflection_candidates("занимается").contains(&"заниматься".to_owned()));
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
