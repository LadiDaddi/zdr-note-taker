//! Fixed patterns for personal information, including the way people say it out loud.
//! These run alongside the model and always win: they do not depend on a score.

use super::Span;
use regex::Regex;
use std::sync::LazyLock;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("built-in pattern")
}

const TLD: &str = r"(?:com|org|net|gov|edu|us|io|co|info|biz|mil|ai)";

static EMAIL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b[\w.+-]+\s?@\s?[\w-]+(?:\.[\w-]+)+"));
// "sam dot rivera at gmail dot com", "sam at gmail.com"
static SPOKEN_EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i)\b([\w.+-]+)(?:\s+(?:dot|underscore|dash|hyphen|period)\s+[\w.+-]+)*\s+at\s+(?:[\w-]+\s+){{0,2}}?[\w-]+(?:(?:\s+dot\s+|\.)[\w-]+)*(?:\s+dot\s+|\.){TLD}\b"
    ))
});
static IP: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:\d{1,3}\.){3}\d{1,3}\b"));
static STREET: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b\d{1,6}\s+(?:[NSEW]\.?\s+)?(?:[A-Z0-9][\w'.]*\s+){1,4}(?i:street|st|avenue|ave|road|rd|drive|dr|lane|ln|boulevard|blvd|court|ct|circle|cir|terrace|trail|parkway|pkwy|highway|hwy|way|place|loop)\b\.?(?:,?\s+(?i:apt|apartment|unit|suite|lot)\.?\s*#?\w+)?")
});
static BIRTH: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\b(?:born(?:\s+(?:on|in))?|date of birth|birth\s?date|birthday|d\.?o\.?b\.?)\b(?:\s+(?:is|was))?\W+((?:(?:january|february|march|april|may|june|july|august|september|october|november|december|(?:19|20)\d\d|\d{1,2}(?:st|nd|rd|th)?|the|of|first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|eleventh|twelfth|thirteenth|fourteenth|fifteenth|sixteenth|seventeenth|eighteenth|nineteenth|twentieth|thirtieth|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|one|two|three|four|five|six|seven|eight|nine|ten)\b[\s,/.-]*)+)")
});
static TOKEN: LazyLock<Regex> = LazyLock::new(|| re(r"[^\s,;?!]+(?:,\d{3})*"));
static MONEY_OR_BIG: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:\$[\d.,]+|\d{1,3}(?:,\d{3})+)(?:\.\d+)?\.?$"));
static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:19|20)\d\d\.?$"));
static ID_WORD: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\b(?:social(?:\s+security)?|ssn|last (?:four|4)|account|routing|pin|passcode|pass\s?code|password|security code|cvv|cvc|card|licen[sc]e|passport|badge|employee (?:id|number)|member (?:id|number)|patient|medical record|phone|cell|number is|id is|id number)\b[^.?!]{0,30}$")
});

// Health, only when it is said about a person. "The diabetes program" is a topic and stays.
const CONDITION: &str = r"(?:(?:type (?:one|two|1|2) |stage (?:one|two|three|four|[1-4]|i{1,3}|iv) |breast |lung |colon |prostate |skin |high |chronic |severe |clinical |major |bipolar |post.?traumatic |substance |alcohol |opioid |heart |kidney |liver |panic |anxiety |eating |sleep )*(?:diabetes|diabetic|cancer|leukemia|lymphoma|melanoma|tumou?r|asthma|copd|epilepsy|seizures?|depression|anxiety|bipolar|schizophrenia|ptsd|adhd|autism|dementia|alzheimer'?s|parkinson'?s|multiple sclerosis|lupus|arthritis|fibromyalgia|hiv|aids|hepatitis(?: [abc])?|tuberculosis|covid(?:.?19)?|pneumonia|stroke|heart attack|blood pressure|hypertension|heart disease|heart failure|kidney disease|kidney failure|liver disease|migraines?|disorder|addiction|sleep apnea|miscarriage|pregnant|endometriosis|hernia|concussion|anemia|sickle cell(?: disease)?|crohn'?s(?: disease)?|celiac(?: disease)?))";
const MEDICINE: &str = r"(?:insulin|metformin|ozempic|wegovy|lisinopril|atorvastatin|lipitor|warfarin|eliquis|xarelto|prednisone|albuterol|zoloft|sertraline|prozac|fluoxetine|lexapro|escitalopram|wellbutrin|bupropion|cymbalta|xanax|alprazolam|ativan|lorazepam|klonopin|valium|adderall|ritalin|vyvanse|lithium|seroquel|abilify|gabapentin|oxycodone|oxycontin|hydrocodone|percocet|vicodin|morphine|methadone|suboxone|chemo(?:therapy)?|dialysis|antidepressants?|blood thinners?|opioids)";
static HEALTH: LazyLock<[Regex; 2]> = LazyLock::new(|| {
    // Somebody, then at most a few words, then the condition. "My mother was just diagnosed with lung cancer"
    let who = r"(?:\b(?i:I|you|he|she|they|we|who|(?:my|his|her|their|your|our)\s+[\w'-]+)(?:'(?:s|m|re|ve|d))?|\[NAME\](?:'s)?|\b[A-Z][a-z]+(?:'s)?)";
    let soon = r"(?:\s+(?:is|was|were|has|have|had|been|just|also|recently|still|got|who|really|now|probably|being|a|the|an|some)){0,4}";
    [
        re(&format!(
            r"{who}{soon}(?:\s+(?i:diagnosed\s+with|suffer(?:s|ed|ing)?\s+from|(?:being\s+)?treated\s+for|tested\s+positive\s+for|recover(?:s|ed|ing)?\s+from|liv(?:es|ing)\s+with|battl(?:es|ed|ing)|d(?:ied|ying)\s+(?:of|from)|has|have|had|got|is|was|am|are)|'(?i:s\s+got|ve\s+got|s|m|re|ve))(?:\s+(?i:a|an|the|some|really|very|bad|mild|early|been|diagnosed|with)){{0,4}}\s+((?i:{CONDITION}))\b"
        )),
        re(&format!(
            r"{who}{soon}\s+(?i:takes?|took|taking|needs?|started|starting|stopped|uses?|using|on|prescribed|gets?|getting|goes\s+to|going\s+through)(?:\s+(?i:a|an|the|some|her|his|my|their|more|daily|on|off|taking)){{0,3}}\s+((?i:{MEDICINE}))\b"
        )),
    ]
});

/// How many digits a spoken or written token stands for. None means it is not a number.
fn digits(token: &str) -> Option<usize> {
    let word = token.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase();
    if word.is_empty() {
        return None;
    }
    if word.chars().any(|c| c.is_ascii_digit()) {
        let letters = word.chars().filter(|c| c.is_alphabetic()).count();
        // "Q3", "24th" and "B12" are not identifiers on their own.
        return (letters == 0).then(|| word.chars().filter(|c| c.is_ascii_digit()).count());
    }
    word.split('-').map(|part| match part {
        "zero" | "oh" | "o" | "one" | "two" | "three" | "four" | "five" | "six" | "seven" | "eight" | "nine" => Some(1),
        "ten" | "eleven" | "twelve" | "thirteen" | "fourteen" | "fifteen" | "sixteen" | "seventeen"
        | "eighteen" | "nineteen" | "twenty" | "thirty" | "forty" | "fifty" | "sixty" | "seventy"
        | "eighty" | "ninety" => Some(2),
        _ => None,
    }).sum()
}

fn is_joiner(token: &str) -> bool {
    let word = token.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase();
    word.is_empty() || matches!(word.as_str(), "dash" | "hyphen" | "double" | "triple" | "area" | "code" | "then" | "and" | "uh" | "um")
}

fn numbers(text: &str, out: &mut Vec<Span>) {
    // (start, end, digits, all tokens are years)
    let mut run: Option<(usize, usize, usize, bool)> = None;
    let mut close = |run: &mut Option<(usize, usize, usize, bool)>| {
        if let Some((start, end, count, years)) = run.take() {
            let near_id_word = || ID_WORD.is_match(&text[..start]);
            // Seven digits is the shortest phone number; four after "last four" or "PIN" is enough.
            if (count >= 7 && !years) || (count >= 3 && near_id_word()) {
                out.push(Span { start, end, label: "NUMBER" });
            }
        }
    };
    let tokens: Vec<_> = TOKEN.find_iter(text).collect();
    for (i, token) in tokens.iter().enumerate() {
        let raw = token.as_str();
        if MONEY_OR_BIG.is_match(raw) {
            close(&mut run);
        } else if let Some(count) = digits(raw) {
            let year = YEAR.is_match(raw);
            let end = token.start() + raw.trim_end_matches(['.', ')', ':']).len();
            run = Some(match run {
                Some((start, _, total, years)) => (start, end, total + count, years && year),
                None => (token.start(), end, count, year),
            });
        } else if run.is_some_and(|(_, _, total, _)| total >= 3)
            && matches!(raw.to_ascii_lowercase().as_str(), "for" | "to" | "too" | "ate" | "won")
            && tokens.get(i + 1).is_some_and(|next| digits(next.as_str()) == Some(1))
        {
            // "4 2" at the end of a phone number is often heard as "for two".
            run = run.map(|(start, end, total, years)| (start, end, total + 1, years));
        } else if !is_joiner(raw) {
            close(&mut run);
        }
    }
    close(&mut run);
}

/// The date-and-time title the app gives a new meeting. It is not an identifier.
pub fn is_automatic_title(text: &str) -> bool {
    static TITLE: LazyLock<Regex> = LazyLock::new(|| re(r"^Meeting (?:\d\d(?:_\d\d){5}|20\d\d-\d\d-\d\d_\d\d-\d\d-\d\d)$"));
    TITLE.is_match(text)
}

pub fn find(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut add = |regex: &Regex, label| {
        out.extend(regex.find_iter(text).map(|m| Span { start: m.start(), end: m.end(), label }));
    };
    add(&EMAIL, "EMAIL");
    add(&IP, "IP ADDRESS");
    add(&STREET, "ADDRESS");
    for found in SPOKEN_EMAIL.captures_iter(text) {
        // "look at amazon.com" is a website, not somebody's address.
        let first = found[1].to_ascii_lowercase();
        let verb = ["look", "looking", "looked", "is", "are", "was", "be", "it", "them", "me", "us", "work", "works",
            "worked", "working", "that", "this", "find", "found", "available", "online", "shop", "buy", "here", "over", "or", "and"];
        if !verb.contains(&first.as_str()) {
            let all = found.get(0).unwrap();
            out.push(Span { start: all.start(), end: all.end(), label: "EMAIL" });
        }
    }
    for found in BIRTH.captures_iter(text) {
        let date = found.get(1).unwrap();
        if date.as_str().trim_matches(|c: char| !c.is_alphanumeric()).len() > 3 {
            out.push(Span { start: date.start(), end: date.start() + date.as_str().trim_end_matches([' ', ',', '.', '-', '/']).len(), label: "DATE OF BIRTH" });
        }
    }
    // A word that often stands first in a sentence is not somebody's name.
    static TOPIC: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:The|This|That|These|Those|It|There|What|Our|Program|Programs|Grant|Funding|Budget|Topic|Item|Project|Research|Section|Department|Clinic|Hospital|One|Most|Many|Some|And|But|So|If|When)\b")
    });
    for found in HEALTH.iter().flat_map(|r| r.captures_iter(text)) {
        let (all, what) = (found.get(0).unwrap(), found.get(1).unwrap());
        // "We have a diabetes program", "they use insulin pumps": the word describes something else.
        static THING: LazyLock<Regex> = LazyLock::new(|| {
            re(r"(?i)^\s+(?:program|programs|grant|grants|clinic|clinics|research|awareness|screening|screenings|services?|initiative|policy|policies|unit|center|centre|treatment|treatments|study|studies|data|numbers|rates?|cases|prevention|funding|education|campaign|project|support|response|task|pumps?|vendor|contract|budget|walk|month)\b")
        });
        if !TOPIC.is_match(all.as_str()) && !THING.is_match(&text[what.end()..]) {
            out.push(Span { start: what.start(), end: what.end(), label: "HEALTH" });
        }
    }
    numbers(text, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn masked(text: &str) -> String {
        super::super::apply(text, &super::super::merge(find(text)))
    }

    #[test]
    fn masks_written_and_spoken_identifiers() {
        for (input, expected) in [
            ("My social is 123-45-6789.", "My social is [NUMBER]."),
            ("It's one two three, four five, six seven eight nine.", "It's [NUMBER]."),
            ("Call 202 555 0142 tomorrow", "Call [NUMBER] tomorrow"),
            ("Call (202) 555-0142 tomorrow", "Call [NUMBER] tomorrow"),
            ("The last four are 6789", "The last four are [NUMBER]"),
            ("call 2 0 2, 5 5 5, 0 1 for two", "call [NUMBER]"),
            ("card 4111 1111 1111 1111 please", "card [NUMBER] please"),
            ("mail sam.rivera@example.com now", "mail [EMAIL] now"),
            ("mail sam dot rivera at example dot com now", "mail [EMAIL] now"),
            ("mail sam dot rivera at some shop dot org now", "mail [EMAIL] now"),
            ("She lives at 1420 North Oak Street, Apt 4.", "She lives at [ADDRESS]."),
            ("He was born on March 3rd, 1984.", "He was born on [DATE OF BIRTH]."),
            ("date of birth is 03/04/1984", "date of birth is [DATE OF BIRTH]"),
            ("server 10.0.4.17 is down", "server [IP ADDRESS] is down"),
        ] {
            assert_eq!(masked(input), expected);
        }
    }

    #[test]
    fn masks_health_said_about_a_person_and_keeps_topics() {
        for (input, expected) in [
            ("She was just diagnosed with lung cancer last week.", "She was just diagnosed with [HEALTH] last week."),
            ("My mother has diabetes.", "My mother has [HEALTH]."),
            ("[NAME] has type two diabetes and is out Friday.", "[NAME] has [HEALTH] and is out Friday."),
            ("I'm on Zoloft now.", "I'm on [HEALTH] now."),
            ("He takes insulin at noon.", "He takes [HEALTH] at noon."),
            ("She's pregnant.", "She's [HEALTH]."),
            ("They tested positive for COVID-19 on Monday.", "They tested positive for [HEALTH] on Monday."),
        ] {
            assert_eq!(masked(input), expected);
        }
        for text in [
            "The diabetes program needs a new budget.",
            "We have a diabetes program in three locations.",
            "They have cancer screenings on Friday.",
            "The asthma study starts in May.",
            "We discussed depression and anxiety training.",
            "This is a stroke of luck.",
            "The server is a headache.",
        ] {
            assert_eq!(masked(text), text);
        }
    }

    #[test]
    fn keeps_automatic_titles() {
        assert!(is_automatic_title("Meeting 05_03_25_10_00_00"));
        assert!(is_automatic_title("Meeting 2026-12-29_07-23-11"));
        assert!(!is_automatic_title("Meeting 123-45-6789"));
    }

    #[test]
    fn leaves_ordinary_meeting_talk_alone() {
        for text in [
            "The budget is $1,250,000 for 2026.",
            "We compared 2024, 2025, 2026 and 2027.",
            "About 1,250,000 visitors.",
            "Between 5000 to 7000 people, from 2024 to 2026.",
            "Book room 214 for two people.",
            "There are two or three options, maybe four.",
            "Version 3.5 ships in Q3, on the 24th.",
            "Have a look at amazon.com for one.",
            "We have 12 people on the way.",
            "It costs five hundred dollars.",
        ] {
            assert_eq!(masked(text), text);
        }
    }
}
