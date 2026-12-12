//! Lightweight query normalization and inflection/phrase candidate generation
//! for English, Russian, and German. Purely lexical; never invents dictionary content.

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

fn has_german_chars(s: &str) -> bool {
    s.chars().any(|c| matches!(c, 'ä' | 'ö' | 'ü' | 'ß' | 'Ä' | 'Ö' | 'Ü'))
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out: String = first.to_uppercase().collect();
    out.push_str(chars.as_str());
    out
}

/// Returns candidate base forms (lemmas) for a single English, Russian, or German word,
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
    if has_german_chars(&lower) {
        german_inflection_candidates(&lower, &cleaned, &mut out);
        english_inflection_candidates(&lower, &mut out);
    } else {
        english_inflection_candidates(&lower, &mut out);
        german_inflection_candidates(&lower, &cleaned, &mut out);
    }
    out
}

fn english_inflection_candidates(lower: &str, out: &mut Vec<String>) {
    let mut push = |s: String| {
        if !s.is_empty() && s != lower && !out.contains(&s) && out.len() < 80 {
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

fn push_de_cand(out: &mut Vec<String>, original: &str, lower: &str, s: String) {
    if !s.is_empty() && s != original && s != lower && !out.contains(&s) && out.len() < 80 {
        out.push(s);
    }
}

fn push_de_noun(out: &mut Vec<String>, original: &str, lower: &str, stem: &str) {
    if stem.chars().count() < 2 {
        return;
    }
    push_de_cand(out, original, lower, capitalize_first(stem));
    push_de_cand(out, original, lower, stem.to_owned());
}

fn german_inflection_candidates(lower: &str, original: &str, out: &mut Vec<String>) {
    // 1. Capitalized German noun base candidate (`haus` -> `Haus`, `übung` -> `Übung`)
    let cap_base = capitalize_first(lower);
    if cap_base != original {
        push_de_cand(out, original, lower, cap_base);
    }

    // 2. `ß` <-> `ss` equivalence (both original-case/capitalized and lowercase)
    let mut ortho_forms: Vec<String> = vec![lower.to_owned()];
    if lower.contains('ß') {
        let ss = lower.replace('ß', "ss");
        if original.chars().next().is_some_and(|c| c.is_uppercase()) {
            push_de_cand(out, original, lower, capitalize_first(&ss));
        }
        push_de_cand(out, original, lower, ss.clone());
        ortho_forms.push(ss);
    }
    if lower.contains("ss") {
        let eszett = lower.replace("ss", "ß");
        if original.chars().next().is_some_and(|c| c.is_uppercase()) {
            push_de_cand(out, original, lower, capitalize_first(&eszett));
        }
        push_de_cand(out, original, lower, eszett.clone());
        ortho_forms.push(eszett);
    }

    // 3. High-frequency German irregular/modal verbs, comparatives, and irregular noun plurals
    for form_probe in &ortho_forms {
        for &(form, base) in GERMAN_IRREGULARS {
            if form == form_probe {
                push_de_cand(out, original, lower, base.to_owned());
            }
        }
    }

    // 4. Separable-prefix Partizip II (`aufgemacht` -> `aufmachen`, `angekommen` -> `ankommen`)
    for form_probe in &ortho_forms {
        for cand in german_separable_partizip_candidates(form_probe) {
            push_de_cand(out, original, lower, cand);
        }
    }

    // 5. Simple Partizip II (`ge-...-t`, `ge-...-et`, `ge-...-en`)
    for form_probe in &ortho_forms {
        for cand in german_partizip_candidates(form_probe) {
            push_de_cand(out, original, lower, cand);
        }
    }

    // 6. Regular German verb endings -> infinitive (`-en` / `-n`)
    for form_probe in &ortho_forms {
        for cand in german_verb_infinitives(form_probe) {
            push_de_cand(out, original, lower, cand);
        }
    }

    // 7. German noun plural & case de-inflection (including umlaut reversal `äu->au`, `ä->a`, `ö->o`, `ü->u`)
    for form_probe in &ortho_forms {
        for &(suf, min_stem) in &[
            ("innen", 3usize),
            ("ern", 2),
            ("er", 2),
            ("nen", 3),
            ("en", 2),
            ("es", 2),
            ("e", 2),
            ("n", 2),
            ("s", 2),
        ] {
            if let Some(stem) = form_probe.strip_suffix(suf) {
                if stem.chars().count() >= min_stem {
                    if suf == "innen" {
                        let fem = format!("{stem}in");
                        push_de_noun(out, original, lower, &fem);
                    }
                    push_de_noun(out, original, lower, stem);
                    for unumlaut in unumlaut_variants(stem) {
                        push_de_noun(out, original, lower, &unumlaut);
                    }
                    // Also handle `-e` nouns with `-n` plural (`Lampe`/`Lampen`, `Name`/`Namen`)
                    if suf == "n" || suf == "en" {
                        let with_e = format!("{stem}e");
                        push_de_noun(out, original, lower, &with_e);
                    }
                }
            }
        }
        // Zero-suffix umlaut plurals (`Mütter` -> `Mutter`, `Väter` -> `Vater`, `Äpfel` -> `Apfel`)
        for unumlaut in unumlaut_variants(form_probe) {
            push_de_noun(out, original, lower, &unumlaut);
        }
    }

    // 8. German adjective declensions & regular comparatives/superlatives
    for form_probe in &ortho_forms {
        for suf in [
            "esten", "ester", "estes", "estem", "este", "sten", "ster", "stes", "stem", "ste",
            "eren", "erer", "eres", "erem", "ere", "em", "en", "er", "es", "e",
        ] {
            if let Some(stem) = form_probe.strip_suffix(suf) {
                if stem.chars().count() >= 2 {
                    push_de_cand(out, original, lower, stem.to_owned());
                    for unumlaut in unumlaut_variants(stem) {
                        push_de_cand(out, original, lower, unumlaut);
                    }
                }
            }
        }
    }

    // 9. Lower-priority ASCII umlaut fallback (`ae`/`oe`/`ue` -> `ä`/`ö`/`ü`)
    if !has_german_chars(lower) {
        for umlaut_form in ascii_umlaut_variants(lower) {
            if original.chars().next().is_some_and(|c| c.is_uppercase()) {
                push_de_cand(out, original, lower, capitalize_first(&umlaut_form));
            }
            push_de_cand(out, original, lower, umlaut_form.clone());
            push_de_cand(out, original, lower, capitalize_first(&umlaut_form));
            // Also check irregulars and `ß` on the umlauted variant (e.g. `groesser` -> `größer` -> `groß`)
            let mut sub_probes = vec![umlaut_form.clone()];
            if umlaut_form.contains("ss") {
                let with_sz = umlaut_form.replace("ss", "ß");
                push_de_cand(out, original, lower, with_sz.clone());
                push_de_cand(out, original, lower, capitalize_first(&with_sz));
                sub_probes.push(with_sz);
            }
            for sp in &sub_probes {
                for &(form, base) in GERMAN_IRREGULARS {
                    if form == sp {
                        push_de_cand(out, original, lower, base.to_owned());
                    }
                }
                for cand in german_verb_infinitives(sp) {
                    push_de_cand(out, original, lower, cand);
                }
                if let Some(stem) = sp.strip_suffix("er").or_else(|| sp.strip_suffix("en")) {
                    if stem.chars().count() >= 2 {
                        push_de_cand(out, original, lower, stem.to_owned());
                        for u in unumlaut_variants(stem) {
                            push_de_noun(out, original, lower, &u);
                        }
                    }
                }
            }
        }
    }
}

fn german_separable_partizip_candidates(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    for &prefix in GERMAN_SEPARABLE_PREFIXES {
        let Some(rest) = word.strip_prefix(prefix) else {
            continue;
        };
        if !rest.starts_with("ge") || rest.chars().count() < 5 {
            continue;
        }
        // Check irregular Partizip II root (e.g. `an` + `gekommen` -> `ankommen`)
        for &(form, base) in GERMAN_IRREGULARS {
            if form == rest {
                let combined = format!("{prefix}{base}");
                if !out.contains(&combined) {
                    out.push(combined);
                }
            }
        }
        // Check regular `ge-...-t`/`-et`/`-en`
        for base in german_partizip_candidates(rest) {
            let combined = format!("{prefix}{base}");
            if !out.contains(&combined) {
                out.push(combined);
            }
        }
    }
    out
}

fn german_partizip_candidates(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(rest) = word.strip_prefix("ge") else {
        return out;
    };
    if rest.chars().count() < 3 {
        return out;
    }
    // Check `ge-...-et` (e.g. `gearbeitet` -> `arbeiten`)
    if let Some(stem) = rest.strip_suffix("et") {
        if stem.chars().count() >= 2 {
            out.push(format!("{stem}en"));
        }
    }
    // Check `ge-...-t` (e.g. `gemacht` -> `machen`, `gesammelt` -> `sammeln`)
    if let Some(stem) = rest.strip_suffix('t') {
        if stem.chars().count() >= 2 {
            if stem.ends_with("el") || stem.ends_with("er") {
                out.push(format!("{stem}n"));
            }
            out.push(format!("{stem}en"));
        }
    }
    // Check `ge-...-en` (e.g. `gelesen` -> `lesen`, `gefahren` -> `fahren`, `geschlafen` -> `schlafen`)
    if rest.ends_with("en") && rest.chars().count() >= 4 {
        out.push(rest.to_owned());
    }
    out
}

fn german_verb_infinitives(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && s != word && !out.contains(&s) {
            out.push(s);
        }
    };
    for &(suf, min_stem) in &[
        ("etest", 2usize),
        ("etet", 2),
        ("eten", 2),
        ("ete", 2),
        ("test", 2),
        ("tet", 2),
        ("ten", 2),
        ("te", 2),
        ("est", 2),
        ("st", 2),
        ("et", 2),
        ("t", 2),
        ("e", 2),
    ] {
        if let Some(stem) = word.strip_suffix(suf) {
            if stem.chars().count() >= min_stem {
                if stem.ends_with("el") || stem.ends_with("er") {
                    push(format!("{stem}n"));
                }
                push(format!("{stem}en"));
                // Also try un-umlauted stem for strong 2nd/3rd person present (`fährt` -> `fahren`, `schläft` -> `schlafen`)
                for u in unumlaut_variants(stem) {
                    push(format!("{u}en"));
                }
            }
        }
    }
    out
}

fn unumlaut_variants(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    if word.contains("äu") {
        out.push(word.replacen("äu", "au", 1));
    }
    for (from, to) in [('ä', 'a'), ('ö', 'o'), ('ü', 'u')] {
        if word.contains(from) {
            // Replace last occurrence first (most common in German compounds like `Krankenhäuser` -> `Krankenhaus`)
            if let Some(pos) = word.rfind(from) {
                let mut v = String::with_capacity(word.len());
                v.push_str(&word[..pos]);
                v.push(to);
                v.push_str(&word[pos + from.len_utf8()..]);
                if !out.contains(&v) {
                    out.push(v);
                }
            }
            let all = word.replace(from, &to.to_string());
            if !out.contains(&all) {
                out.push(all);
            }
        }
    }
    out
}

fn ascii_umlaut_variants(lower: &str) -> Vec<String> {
    let mut out = Vec::new();
    let pairs = [("ae", "ä"), ("oe", "ö"), ("ue", "ü")];
    let mut all_replaced = lower.to_owned();
    let mut count = 0usize;
    for &(digraph, umlaut) in &pairs {
        for (pos, _) in lower.match_indices(digraph) {
            count += 1;
            if count > 4 {
                break;
            }
            let mut single = String::with_capacity(lower.len());
            single.push_str(&lower[..pos]);
            single.push_str(umlaut);
            single.push_str(&lower[pos + 2..]);
            if !out.contains(&single) {
                out.push(single);
            }
        }
        all_replaced = all_replaced.replace(digraph, umlaut);
    }
    if all_replaced != lower && !out.contains(&all_replaced) {
        out.push(all_replaced);
    }
    out
}

const GERMAN_SEPARABLE_PREFIXES: &[&str] = &[
    "gegenüber",
    "zusammen",
    "zurück",
    "heraus",
    "herein",
    "hinaus",
    "hinein",
    "vorbei",
    "voraus",
    "weiter",
    "wieder",
    "statt",
    "auf",
    "aus",
    "bei",
    "dar",
    "ein",
    "fern",
    "fest",
    "fort",
    "heim",
    "her",
    "hin",
    "hoch",
    "los",
    "mit",
    "nach",
    "teil",
    "vor",
    "weg",
    "ab",
    "an",
    "um",
    "zu",
];

const GERMAN_IRREGULARS: &[(&str, &str)] = &[
    // sein
    ("bin", "sein"),
    ("bist", "sein"),
    ("ist", "sein"),
    ("sind", "sein"),
    ("seid", "sein"),
    ("war", "sein"),
    ("warst", "sein"),
    ("waren", "sein"),
    ("wart", "sein"),
    ("wäre", "sein"),
    ("wären", "sein"),
    ("gewesen", "sein"),
    ("sei", "sein"),
    // haben
    ("habe", "haben"),
    ("hast", "haben"),
    ("hat", "haben"),
    ("habt", "haben"),
    ("hatte", "haben"),
    ("hattest", "haben"),
    ("hatten", "haben"),
    ("hattet", "haben"),
    ("hätte", "haben"),
    ("hätten", "haben"),
    ("gehabt", "haben"),
    // werden
    ("werde", "werden"),
    ("wirst", "werden"),
    ("wird", "werden"),
    ("werdet", "werden"),
    ("wurde", "werden"),
    ("wurdest", "werden"),
    ("wurden", "werden"),
    ("wurdet", "werden"),
    ("würde", "werden"),
    ("würden", "werden"),
    ("geworden", "werden"),
    ("worden", "werden"),
    // Modal verbs: können, müssen, dürfen, sollen, wollen, mögen
    ("kann", "können"),
    ("kannst", "können"),
    ("könnt", "können"),
    ("konnte", "können"),
    ("konntest", "können"),
    ("konnten", "können"),
    ("könnte", "können"),
    ("könnten", "können"),
    ("gekonnt", "können"),
    ("muss", "müssen"),
    ("muß", "müssen"),
    ("musst", "müssen"),
    ("mußt", "müssen"),
    ("müsst", "müssen"),
    ("musste", "müssen"),
    ("musstest", "müssen"),
    ("mussten", "müssen"),
    ("müsste", "müssen"),
    ("gemusst", "müssen"),
    ("darf", "dürfen"),
    ("darfst", "dürfen"),
    ("dürft", "dürfen"),
    ("durfte", "dürfen"),
    ("durftest", "dürfen"),
    ("durften", "dürfen"),
    ("dürfte", "dürfen"),
    ("gedurft", "dürfen"),
    ("soll", "sollen"),
    ("sollst", "sollen"),
    ("sollt", "sollen"),
    ("sollte", "sollen"),
    ("solltest", "sollen"),
    ("sollten", "sollen"),
    ("gesollt", "sollen"),
    ("will", "wollen"),
    ("willst", "wollen"),
    ("wollt", "wollen"),
    ("wollte", "wollen"),
    ("wolltest", "wollen"),
    ("wollten", "wollen"),
    ("gewollt", "wollen"),
    ("mag", "mögen"),
    ("magst", "mögen"),
    ("mögt", "mögen"),
    ("mochte", "mögen"),
    ("mochten", "mögen"),
    ("möchte", "mögen"),
    ("möchtest", "mögen"),
    ("möchten", "mögen"),
    ("gemocht", "mögen"),
    // High-frequency strong & irregular verbs
    ("ging", "gehen"),
    ("gingst", "gehen"),
    ("gingen", "gehen"),
    ("gegangen", "gehen"),
    ("kam", "kommen"),
    ("kamst", "kommen"),
    ("kamen", "kommen"),
    ("käme", "kommen"),
    ("gekommen", "kommen"),
    ("siehst", "sehen"),
    ("sieht", "sehen"),
    ("sah", "sehen"),
    ("sahst", "sehen"),
    ("sahen", "sehen"),
    ("gesehen", "sehen"),
    ("gibst", "geben"),
    ("gibt", "geben"),
    ("gab", "geben"),
    ("gabst", "geben"),
    ("gaben", "geben"),
    ("gäbe", "geben"),
    ("gegeben", "geben"),
    ("nimmst", "nehmen"),
    ("nimmt", "nehmen"),
    ("nahm", "nehmen"),
    ("nahmst", "nehmen"),
    ("nahmen", "nehmen"),
    ("genommen", "nehmen"),
    ("sprichst", "sprechen"),
    ("spricht", "sprechen"),
    ("sprach", "sprechen"),
    ("sprachst", "sprechen"),
    ("sprachen", "sprechen"),
    ("gesprochen", "sprechen"),
    ("liest", "lesen"),
    ("las", "lesen"),
    ("lasen", "lesen"),
    ("gelesen", "lesen"),
    ("schrieb", "schreiben"),
    ("schriebst", "schreiben"),
    ("schrieben", "schreiben"),
    ("geschrieben", "schreiben"),
    ("fährst", "fahren"),
    ("fährt", "fahren"),
    ("fuhr", "fahren"),
    ("fuhrst", "fahren"),
    ("fuhren", "fahren"),
    ("gefahren", "fahren"),
    ("weiß", "wissen"),
    ("weiss", "wissen"),
    ("weißt", "wissen"),
    ("weisst", "wissen"),
    ("wisst", "wissen"),
    ("wusste", "wissen"),
    ("wussten", "wissen"),
    ("wüsste", "wissen"),
    ("gewusst", "wissen"),
    ("dachte", "denken"),
    ("dachtest", "denken"),
    ("dachten", "denken"),
    ("gedacht", "denken"),
    ("brachte", "bringen"),
    ("brachtest", "bringen"),
    ("brachten", "bringen"),
    ("gebracht", "bringen"),
    ("stand", "stehen"),
    ("standst", "stehen"),
    ("standen", "stehen"),
    ("gestanden", "stehen"),
    ("fand", "finden"),
    ("fandst", "finden"),
    ("fanden", "finden"),
    ("gefunden", "finden"),
    ("blieb", "bleiben"),
    ("bliebst", "bleiben"),
    ("blieben", "bleiben"),
    ("geblieben", "bleiben"),
    ("lag", "liegen"),
    ("lagst", "liegen"),
    ("lagen", "liegen"),
    ("gelegen", "liegen"),
    ("trank", "trinken"),
    ("trankst", "trinken"),
    ("tranken", "trinken"),
    ("getrunken", "trinken"),
    ("isst", "essen"),
    ("ißt", "essen"),
    ("aß", "essen"),
    ("ass", "essen"),
    ("aßen", "essen"),
    ("assen", "essen"),
    ("gegessen", "essen"),
    ("schläfst", "schlafen"),
    ("schläft", "schlafen"),
    ("schlief", "schlafen"),
    ("schliefen", "schlafen"),
    ("geschlafen", "schlafen"),
    ("hilfst", "helfen"),
    ("hilft", "helfen"),
    ("half", "helfen"),
    ("halfen", "helfen"),
    ("geholfen", "helfen"),
    ("hältst", "halten"),
    ("hält", "halten"),
    ("hielt", "halten"),
    ("hielten", "halten"),
    ("gehalten", "halten"),
    ("lässt", "lassen"),
    ("läßt", "lassen"),
    ("ließ", "lassen"),
    ("liess", "lassen"),
    ("ließen", "lassen"),
    ("liessen", "lassen"),
    ("gelassen", "lassen"),
    ("läufst", "laufen"),
    ("läuft", "laufen"),
    ("lief", "laufen"),
    ("liefen", "laufen"),
    ("gelaufen", "laufen"),
    ("trägst", "tragen"),
    ("trägt", "tragen"),
    ("trug", "tragen"),
    ("trugen", "tragen"),
    ("getragen", "tragen"),
    ("triffst", "treffen"),
    ("trifft", "treffen"),
    ("traf", "treffen"),
    ("trafen", "treffen"),
    ("getroffen", "treffen"),
    // Irregular adjectives / comparatives / superlatives
    ("besser", "gut"),
    ("bessere", "gut"),
    ("besseren", "gut"),
    ("besserer", "gut"),
    ("besseres", "gut"),
    ("beste", "gut"),
    ("besten", "gut"),
    ("bester", "gut"),
    ("bestes", "gut"),
    ("bestem", "gut"),
    ("mehr", "viel"),
    ("meiste", "viel"),
    ("meisten", "viel"),
    ("meister", "viel"),
    ("meistes", "viel"),
    ("größer", "groß"),
    ("größere", "groß"),
    ("größeren", "groß"),
    ("größte", "groß"),
    ("größten", "groß"),
    ("größter", "groß"),
    ("größtes", "groß"),
    ("höher", "hoch"),
    ("höhere", "hoch"),
    ("höheren", "hoch"),
    ("höchste", "hoch"),
    ("höchsten", "hoch"),
    ("näher", "nah"),
    ("nächste", "nah"),
    ("nächsten", "nah"),
    ("lieber", "gern"),
    ("liebste", "gern"),
    ("liebsten", "gern"),
    // High-frequency irregular noun plurals
    ("häuser", "Haus"),
    ("häusern", "Haus"),
    ("bücher", "Buch"),
    ("büchern", "Buch"),
    ("kinder", "Kind"),
    ("kindern", "Kind"),
    ("männer", "Mann"),
    ("männern", "Mann"),
    ("frauen", "Frau"),
    ("studenten", "Student"),
    ("autos", "Auto"),
    ("städte", "Stadt"),
    ("städten", "Stadt"),
    ("länder", "Land"),
    ("ländern", "Land"),
    ("hände", "Hand"),
    ("händen", "Hand"),
    ("füße", "Fuß"),
    ("füßen", "Fuß"),
    ("wörter", "Wort"),
    ("wörtern", "Wort"),
    ("ärzte", "Arzt"),
    ("ärzten", "Arzt"),
    ("gäste", "Gast"),
    ("gästen", "Gast"),
    ("plätze", "Platz"),
    ("plätzen", "Platz"),
    ("sätze", "Satz"),
    ("sätzen", "Satz"),
    ("nächte", "Nacht"),
    ("nächten", "Nacht"),
    ("bäume", "Baum"),
    ("bäumen", "Baum"),
    ("züge", "Zug"),
    ("zügen", "Zug"),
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
    fn german_inflections_sz_umlaut_nouns_verbs_and_adjectives() {
        // ß <-> ss equivalence
        assert!(inflection_candidates("Straße").contains(&"Strasse".to_owned()));
        assert!(inflection_candidates("Strasse").contains(&"Straße".to_owned()));
        assert!(inflection_candidates("große").contains(&"grosse".to_owned()));
        assert!(inflection_candidates("grosse").contains(&"große".to_owned()));
        assert!(inflection_candidates("heißt").contains(&"heisst".to_owned()));
        assert!(inflection_candidates("heisst").contains(&"heißt".to_owned()));

        // Umlaut ASCII fallback (lower priority)
        let uebung = inflection_candidates("uebung");
        assert!(uebung.contains(&"übung".to_owned()));
        assert!(uebung.contains(&"Übung".to_owned()));
        let groesser = inflection_candidates("groesser");
        assert!(groesser.contains(&"größer".to_owned()));
        assert!(groesser.contains(&"groß".to_owned()));

        // Noun capitalization, plural, genitive & dative plural
        assert!(inflection_candidates("haus").contains(&"Haus".to_owned()));
        assert!(inflection_candidates("häuser").contains(&"Haus".to_owned()));
        assert!(inflection_candidates("Häusern").contains(&"Haus".to_owned()));
        assert!(inflection_candidates("bücher").contains(&"Buch".to_owned()));
        assert!(inflection_candidates("kinder").contains(&"Kind".to_owned()));
        assert!(inflection_candidates("Kindern").contains(&"Kind".to_owned()));
        assert!(inflection_candidates("frauen").contains(&"Frau".to_owned()));
        assert!(inflection_candidates("studenten").contains(&"Student".to_owned()));
        assert!(inflection_candidates("autos").contains(&"Auto".to_owned()));
        assert!(inflection_candidates("Hauses").contains(&"Haus".to_owned()));

        // Verbs: regular, Partizip II, separable-prefix Partizip II, irregular/modal
        assert!(inflection_candidates("machte").contains(&"machen".to_owned()));
        assert!(inflection_candidates("machtest").contains(&"machen".to_owned()));
        assert!(inflection_candidates("gemacht").contains(&"machen".to_owned()));
        assert!(inflection_candidates("gelesen").contains(&"lesen".to_owned()));
        assert!(inflection_candidates("aufgemacht").contains(&"aufmachen".to_owned()));
        assert!(inflection_candidates("angekommen").contains(&"ankommen".to_owned()));
        assert!(inflection_candidates("bin").contains(&"sein".to_owned()));
        assert!(inflection_candidates("gewesen").contains(&"sein".to_owned()));
        assert!(inflection_candidates("hatte").contains(&"haben".to_owned()));
        assert!(inflection_candidates("wurde").contains(&"werden".to_owned()));
        assert!(inflection_candidates("kann").contains(&"können".to_owned()));
        assert!(inflection_candidates("musste").contains(&"müssen".to_owned()));
        assert!(inflection_candidates("ging").contains(&"gehen".to_owned()));
        assert!(inflection_candidates("sprach").contains(&"sprechen".to_owned()));
        assert!(inflection_candidates("nahm").contains(&"nehmen".to_owned()));
        assert!(inflection_candidates("wusste").contains(&"wissen".to_owned()));
        assert!(inflection_candidates("brachte").contains(&"bringen".to_owned()));
        assert!(inflection_candidates("getroffen").contains(&"treffen".to_owned()));

        // Adjective declensions and irregular comparatives/superlatives
        for form in ["guten", "guter", "gutes", "gutem", "besser", "besten"] {
            assert!(
                inflection_candidates(form).contains(&"gut".to_owned()),
                "expected `{form}` -> `gut`"
            );
        }
        assert!(inflection_candidates("mehr").contains(&"viel".to_owned()));
        assert!(inflection_candidates("meisten").contains(&"viel".to_owned()));
        assert!(inflection_candidates("größer").contains(&"groß".to_owned()));
        assert!(inflection_candidates("größten").contains(&"groß".to_owned()));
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
