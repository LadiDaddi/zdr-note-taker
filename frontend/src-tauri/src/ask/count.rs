//! Questions the app can answer or recognise without the model: how often something was said, what
//! the user marked as important, and requests for a summary. A small language model cannot count
//! reliably, and answers "line 3 is marked", so it is not asked to do either.

use crate::items::search::{clock, day, say, Line, Passage, COMMON};
use std::collections::HashSet;

const VERBS: &[&str] = &[
    "mention", "mentions", "mentioned", "mentioning", "say", "says", "said", "saying", "use", "used", "using", "hear", "heard",
    "talk", "talked", "talking", "bring", "brought", "come", "comes", "came", "appear", "appears", "appeared", "spoken", "occur", "occurs",
    "repeat", "repeated", "reference", "referenced",
];
/// Words around the term that are not part of it.
const FILLER: &[&str] = &[
    "a", "about", "actually", "and", "are", "been", "being", "come", "did", "do", "does", "ever", "get", "gets", "got", "had", "has", "have", "he", "her", "him",
    "i", "is", "it's", "just", "me", "my", "of", "people", "phrase", "she", "speaker", "term", "that", "that's", "the", "they", "up", "was", "we", "we're", "we've",
    "were", "word", "words", "you", "being", "name", "someone", "anyone", "everyone", "to",
];
const TRAILING: &[&str] = &[
    "in", "during", "throughout", "within", "overall", "total", "altogether", "today", "here", "so", "across", "at", "by", "please", "again", "on", "for", "or", "there",
];
const PRONOUNS: &[&str] = &["it", "this", "that", "them", "these", "those", "one", "something", "anything"];
const NUMBERS: &[&str] = &["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];

fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('\u{2019}', "'")
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_matches('\'').to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

fn quoted(question: &str) -> Option<String> {
    for (open, close) in [('"', '"'), ('\u{201c}', '\u{201d}')] {
        let Some(start) = question.find(open) else { continue };
        let rest = &question[start + open.len_utf8()..];
        if let Some(end) = rest.find(close) {
            return Some(rest[..end].to_string()).filter(|t| !tokens(t).is_empty());
        }
    }
    None
}

fn trimmed(words: &[String]) -> Vec<String> {
    let mut words = words;
    while words.first().is_some_and(|w| FILLER.contains(&w.as_str())) {
        words = &words[1..];
    }
    while words.last().is_some_and(|w| FILLER.contains(&w.as_str())) {
        words = &words[..words.len() - 1];
    }
    words.to_vec()
}

/// The word or phrase to count, if this is a question about how often something was said.
fn term(question: &str) -> Option<Vec<String>> {
    // "... mentioning kettle: green kettle, old kettle?" explains the count; it is not the term.
    let first = question.split([':', ';', '?', '\n']).find(|p| {
        let words = tokens(p);
        words.iter().any(|w| VERBS.contains(&w.as_str()) || w == "count" || w == "occurrences")
    })?;
    let words = tokens(first);
    let has = |w: &str| words.iter().any(|x| x == w);
    let at = |w: &str| words.iter().rposition(|x| x == w);
    let times = at("times");
    let asks = times.is_some_and(|i| {
        let before = &words[..i];
        before.iter().any(|w| ["many", "number", "count"].contains(&w.as_str()))
            || (before.last().is_some_and(|w| NUMBERS.contains(&w.as_str()) || w.parse::<u32>().is_ok())
                && !["why", "what", "who", "when", "how"].iter().any(|w| has(w)))
    });
    let start = if asks {
        times? + 1
    } else if let Some(i) = words.windows(2).position(|w| w[0] == "how" && w[1] == "often") {
        i + 2
    } else if let Some(i) = at("mentions").or_else(|| at("occurrences")).filter(|_| has("many") || has("number") || has("count")) {
        i
    } else if let Some(i) = words.windows(3).position(|w| w[0] == "count" && (w[1..] == ["the", "word"] || w[1..] == ["the", "phrase"])) {
        i + 1
    } else {
        return None;
    };
    if let Some(term) = quoted(question) {
        return Some(tokens(&term));
    }
    let rest = &words[start..];
    let verb = rest.iter().position(|w| VERBS.contains(&w.as_str()) || w == "occurrences");
    let until_trailing = |words: &[String]| {
        let words = trimmed(words);
        let end = words.iter().position(|w| TRAILING.contains(&w.as_str())).unwrap_or(words.len());
        trimmed(&words[..end])
    };
    let mut found = match verb {
        Some(i) => until_trailing(&rest[i + 1..]),
        None => until_trailing(rest),
    };
    if found.is_empty() {
        found = trimmed(&rest[..verb?]);
    }
    let usable = !found.is_empty() && found.len() <= 4 && !(found.len() == 1 && PRONOUNS.contains(&found[0].as_str()));
    usable.then_some(found)
}

fn same(said: &str, wanted: &str) -> bool {
    let said = said.strip_suffix("'s").unwrap_or(said);
    let plural = |one: &str, many: &str| many.strip_prefix(one).is_some_and(|end| end == "s" || end == "es");
    said == wanted || plural(wanted, said) || (wanted.len() > 3 && plural(said, wanted))
}

fn count(text: &str, term: &[String]) -> usize {
    let said = tokens(text);
    let (mut i, mut found) = (0, 0);
    while i + term.len() <= said.len() {
        let (last, first) = term.split_last().unwrap();
        if said[i..i + first.len()] == *first && same(&said[i + first.len()], last) {
            found += 1;
            i += term.len();
        } else {
            i += 1;
        }
    }
    found
}

fn times(n: usize) -> String {
    match n {
        1 => "once".into(),
        2 => "twice".into(),
        n => format!("{n} times"),
    }
}

const LISTED: usize = 20;
const HOW: &str = "Counted word by word, not by the model.";

/// The term and its count per line, leaving out the user's own notes. None: ask the model instead.
fn counted<'a>(question: &str, lines: &'a [Line]) -> Option<(String, Vec<(&'a Line, usize)>)> {
    let term = term(question)?;
    let hits: Vec<(&Line, usize)> = lines.iter().filter(|l| !l.note).map(|l| (l, count(&l.text, &term))).filter(|(_, n)| *n > 0).collect();
    // A longer phrase that is never said word for word is probably a topic, which the model can judge.
    if hits.is_empty() && (term.len() > 2 || ["about", "topic", "subject"].iter().any(|w| tokens(question).iter().any(|q| q == w))) {
        return None;
    }
    Some((term.join(" "), hits))
}

/// "What did I mark as important?", but not a question about something said at that moment.
fn wants_marks(question: &str) -> bool {
    const MARKED: &[&str] = &["mark", "marked", "star", "starred", "flag", "flagged"];
    const REST: &[&str] = &[
        "important", "importance", "moment", "moments", "part", "parts", "line", "lines", "thing", "things", "point", "points", "bit", "bits",
        "list", "show", "give", "tell", "see", "were", "being", "everything", "anything", "all",
    ];
    let words = tokens(question);
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    (has(MARKED) || has(&["important"]) && has(&["moment", "moments"]))
        && !has(&["who", "why", "when", "how", "should", "not"])
        && words.iter().all(|w| [MARKED, REST, FILLER].iter().any(|l| l.contains(&w.as_str())) || COMMON.contains(&w.as_str()))
}

pub fn quote(line: &Line) -> String {
    let text = line.text.replace(['[', ']'], " ");
    let short: String = text.chars().take(300).collect();
    let who = line.speaker.as_deref().map(|s| format!("{s}: ")).unwrap_or_default();
    format!("{who}\u{201c}{}{}\u{201d}", short.trim(), if short.len() < text.len() { "\u{2026}" } else { "" })
}

fn marked(question: &str, lines: &[Line]) -> Option<Vec<Line>> {
    wants_marks(question).then(|| lines.iter().filter(|l| l.important && !l.note).cloned().collect())
}

fn moments(n: usize) -> String {
    if n == 1 { "1 moment".into() } else { format!("{n} moments") }
}

pub fn in_meeting(question: &str, lines: &[Line]) -> Option<String> {
    if let Some(found) = marked(question, lines) {
        if found.is_empty() {
            return Some("Nothing in this meeting is marked as important.".into());
        }
        let listed = found.iter().take(LISTED).map(|l| {
            let at = l.at.map(|s| format!("[{}] ", clock(s))).unwrap_or_default();
            format!("\n{at}{}", quote(l))
        });
        let more = if found.len() > LISTED { format!("\nand {} more", found.len() - LISTED) } else { String::new() };
        return Some(format!("You marked {} as important:\n{}{more}", moments(found.len()), listed.collect::<String>()));
    }
    let (term, hits) = counted(question, lines)?;
    if hits.is_empty() {
        return Some(format!("\u{201c}{term}\u{201d} is not in this transcript. {HOW}"));
    }
    let total: usize = hits.iter().map(|h| h.1).sum();
    let mut out = format!("\u{201c}{term}\u{201d} is said {}. {HOW}\n", times(total));
    for (line, n) in hits.iter().take(LISTED) {
        let at = line.at.map(|s| format!("[{}] ", clock(s))).unwrap_or_default();
        let who = line.speaker.as_deref().map(|s| format!("{s}, ")).unwrap_or_default();
        out.push_str(&format!("\n{at}{who}{}", times(*n)));
    }
    if hits.len() > LISTED {
        out.push_str(&format!("\nand {} more lines", hits.len() - LISTED));
    }
    Some(out)
}

fn source(line: &Line, number: usize) -> Passage {
    Passage {
        number,
        meeting_id: line.meeting_id.clone(),
        title: line.title.clone(),
        project: line.project.clone(),
        date: day(&line.created_at),
        line_id: line.line_id.clone(),
        at: line.at,
        text: say(line),
    }
}

pub fn in_all(question: &str, lines: &[Line]) -> Option<(String, Vec<Passage>)> {
    if let Some(found) = marked(question, lines) {
        if found.is_empty() {
            return Some(("Nothing in these meetings is marked as important.".into(), Vec::new()));
        }
        let mut out = format!("You marked {} as important:\n", moments(found.len()));
        let mut sources = Vec::new();
        for (i, line) in found.iter().rev().take(LISTED).enumerate() {
            out.push_str(&format!("\n{}: {} [{}]", line.title.replace(['[', ']'], " "), quote(line), i + 1));
            sources.push(source(line, i + 1));
        }
        if found.len() > LISTED {
            out.push_str(&format!("\nand {} earlier ones", found.len() - LISTED));
        }
        return Some((out, sources));
    }
    let (term, hits) = counted(question, lines)?;
    if hits.is_empty() {
        return Some((format!("\u{201c}{term}\u{201d} is not in these transcripts. {HOW}"), Vec::new()));
    }
    let mut meetings: Vec<(&Line, usize)> = Vec::new();
    for (line, n) in &hits {
        match meetings.last_mut().filter(|(first, _)| first.meeting_id == line.meeting_id) {
            Some((_, total)) => *total += n,
            None => meetings.push((line, *n)),
        }
    }
    let total: usize = meetings.iter().map(|m| m.1).sum();
    let plural = if meetings.len() == 1 { "meeting" } else { "meetings" };
    let mut out = format!("\u{201c}{term}\u{201d} is said {} in {} {plural}. {HOW}\n", times(total), meetings.len());
    let mut sources = Vec::new();
    for (i, (line, n)) in meetings.iter().rev().take(LISTED).enumerate() {
        out.push_str(&format!("\n{}: {} [{}]", line.title.replace(['[', ']'], " "), times(*n), i + 1));
        sources.push(source(line, i + 1));
    }
    if meetings.len() > LISTED {
        out.push_str(&format!("\nand {} earlier meetings", meetings.len() - LISTED));
    }
    Some((out, sources))
}

/// "Summarize this", "What was this all about?", "What did we discuss?", but not a question with a topic.
pub fn wants_summary(question: &str) -> bool {
    const CUES: &[&str] = &["summar", "recap", "overview", "gist", "takeaway", "highlight", "discuss", "happen", "tldr", "synopsis"];
    const NEUTRAL: &[&str] = &[
        "brief", "bullet", "call", "conversation", "cover", "describe", "detail", "discussion", "entire", "explain", "exactly", "full", "general", "give",
        "gave", "key", "main", "note", "one", "paragraph", "point", "provide", "purpose", "quick", "recording", "sentence", "session", "short", "simple",
        "talk", "three", "thing", "topic", "transcript", "two", "want", "what's", "whole", "write", "basically", "overall", "project", "make", "show", "i'd",
        "idea", "subject", "today", "went", "tl", "dr", "few", "five", "four", "can",
    ];
    let words = tokens(question);
    let bare: String = words.join(" ");
    // "calls" and "covered" are "call" and "cover", but "maintenance" is not "main".
    let neutral = |w: &str| NEUTRAL.iter().any(|n| w.strip_prefix(n).is_some_and(|end| ["", "s", "d", "ed", "ing"].contains(&end)));
    let cue = words.iter().any(|w| CUES.iter().any(|c| w.starts_with(c)))
        || (["main", "key"].iter().any(|k| bare.contains(&format!("{k} point"))))
        || bare == "tl dr" || bare.ends_with("about") || bare.contains("talk about") || bare.contains("meeting about") || bare.contains("all about");
    cue && !bare.contains("happened after") && !bare.contains("happened next")
        && !words.iter().any(|w| ["who", "when", "where", "why", "after", "before", "next"].contains(&w.as_str()))
        && words.iter().filter(|w| !COMMON.contains(&w.as_str())).all(|w| neutral(w) || CUES.iter().any(|c| w.starts_with(c)))
}

pub fn has_number(text: &str) -> bool {
    const SPOKEN: &[&str] = &[
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "fifteen", "twenty", "thirty", "forty",
        "fifty", "sixty", "seventy", "eighty", "ninety", "hundred", "thousand", "million", "percent", "half", "none", "no", "zero", "free",
    ];
    text.contains(|c: char| c.is_ascii_digit()) || tokens(text).iter().any(|w| SPOKEN.contains(&w.as_str()))
}

/// The thing asked for in "What is the budget?", when the answer is a sum of money and nobody used that
/// word. The model then gives the nearest price instead of saying that it is not there. Also when the thing is
/// an amount, such as a budget, and the answer has no number at all.
pub fn never_named(question: &str, answer: &str, lines: &[Line]) -> Option<String> {
    const MONEY: &[&str] = &["dollar", "dollars", "cent", "cents", "euro", "euros", "pound", "pounds", "usd", "bucks"];
    /// Plain words for a price, which people rarely say out loud.
    const PRICE: &[&str] = &["price", "cost", "total", "amount", "sum", "figure", "number", "charge", "value", "expense", "answer"];
    /// Things that are an amount, so an answer without any number is about something else.
    const AMOUNT: &[&str] = &["budget", "fee", "deposit", "rent", "salary", "discount", "refund", "fine", "tax"];
    let sum = answer.contains(['$', '\u{20ac}', '\u{a3}']) || tokens(answer).iter().any(|w| MONEY.contains(&w.as_str()));
    let asked = tokens(question);
    let rest = match asked.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["what", "is" | "was" | "are" | "were", "the" | "our" | "their" | "my" | "your", ..] => &asked[3..],
        ["what's", "the" | "our" | "their" | "my" | "your", ..] => &asked[2..],
        _ => return None,
    };
    let name = rest.last()?;
    let plain = |w: &String| PRICE.iter().any(|p| same(w, p)) || COMMON.contains(&w.as_str());
    let empty = AMOUNT.iter().any(|a| same(name, a)) && !has_number(answer) && !answer.contains("not say");
    if !(sum || empty) || rest.len() > 3 || rest.iter().any(plain) {
        return None;
    }
    let term = std::slice::from_ref(name);
    lines.iter().all(|l| count(&l.text, term) == 0).then(|| name.clone())
}

/// Too few words of its own to search with, for a follow-up such as "And when is that due?"
pub fn is_follow_up(question: &str) -> bool {
    tokens(question).iter().filter(|w| !COMMON.contains(&w.as_str())).collect::<HashSet<_>>().len() <= 2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::search::line;

    fn kettle() -> Vec<Line> {
        [
            (7.0, "me", "Good morning, shall we begin?"),
            (9.0, "him", "The green kettle is missing, and the old kettle leaks."),
            (11.0, "me", "A green kettle then, or a steel kettle, whichever is in the shop."),
            (49.0, "me", "The oven does not heat up."),
        ]
        .iter()
        .enumerate()
        .map(|(i, (at, who, text))| {
            let mut line = line("m", &format!("l{i}"), *at, text);
            line.speaker = Some(who.to_string());
            line
        })
        .collect()
    }

    #[test]
    fn a_price_is_not_an_answer_about_something_never_named() {
        let lines = [line("m", "a", 0.0, "The new chairs cost 900 dollars. The fees are due in May.")];
        let named = |question: &str, answer: &str| never_named(question, answer, &lines);
        let price = "The new chairs cost 900 dollars.";
        assert_eq!(named("What is the budget?", price).as_deref(), Some("budget"));
        assert_eq!(named("What's our chair budget?", "It is $900.").as_deref(), Some("budget"));
        for question in ["What is the fee?", "What is the price?", "What was the total cost?", "How much are they?", "What did the chairs cost?", "What is the budget for the chairs we ordered?"] {
            assert_eq!(named(question, price), None, "{question}");
        }
        assert_eq!(named("What is the deadline?", "May 4th."), None);
        let other = "The oven is not working. Why is the back door stuck?";
        assert_eq!(named("What is the budget?", other).as_deref(), Some("budget"));
        for (question, answer) in [("What is the fee?", other), ("What is the problem?", other), ("What is the budget?", "Two thousand."), ("What is the budget?", "12 percent more.")] {
            assert_eq!(named(question, answer), None, "{question}");
        }
        assert_eq!(named("What is the budget?", "The transcript does not say."), None);
    }

    #[test]
    fn counts_every_way_the_question_was_asked() {
        let mut lines = kettle();
        let mut note = line("m", "n", 12.0, "kettle kettle kettle");
        note.note = true; // Typed, so nobody said it.
        lines.push(note);
        for question in [
            "How many times do we mention kettle?",
            "Hold on, isn't it three times that we are mentioning kettle: green kettle, old kettle, steel kettle?",
            "Can you count how many times kettle is mentioned?",
            "how many times was kettle mentioned in this meeting",
            "How often does kettle come up?",
            "How many mentions of kettle are there?",
            "How many times did he say the word \"kettle\" in total?",
            "count the word kettle",
            "how many times did we talk about kettle",
            "What is the number of times kettle was said?",
        ] {
            let said = in_meeting(question, &lines).unwrap_or_else(|| panic!("{question}"));
            assert!(said.contains("\u{201c}kettle\u{201d} is said 4 times") && said.contains("[00:09] him, twice") && said.contains("[00:11] me, twice"), "{question}: {said}");
        }
        assert!(in_meeting("How many times did we say green kettle?", &lines).unwrap().contains("said twice"));
        assert!(in_meeting("How many times was copper mentioned?", &lines).unwrap().contains("not in this transcript"));
    }

    #[test]
    fn leaves_other_questions_to_the_model() {
        let lines = kettle();
        for question in [
            "What did we say about kettle?", "How many people said yes?", "How many times will the vendor visit?", "How many times did we mention it?",
            "What times did they mention for the call?", "How many times did we talk about moving the whole office somewhere?", "How much is the kettle?",
            "Why was kettle mentioned three times?", "What was the final count?",
        ] {
            assert!(in_meeting(question, &lines).is_none(), "{question}");
        }
    }

    #[test]
    fn whole_words_and_plurals() {
        let count = |text: &str, term: &str| count(text, &tokens(term));
        assert_eq!(count("Kettle, kettles and kettledrum KETTLE.", "kettle"), 3);
        assert_eq!(count("The budget. Budgets! The budget's fine.", "budgets"), 3);
        assert_eq!(count("a cat, category", "cat"), 1);
        assert_eq!(count("green kettle green kettle", "green kettle"), 2);
    }

    #[test]
    fn lists_what_was_marked() {
        let mut lines = kettle();
        assert_eq!(in_meeting("What did I mark as important?", &lines).unwrap(), "Nothing in this meeting is marked as important.");
        lines[2].important = true;
        for question in [
            "What did I mark as important?", "what were the important moments", "Show me everything I marked", "What was the important moment about?",
            "Which moments are marked as important?", "What did I star?", "List the important moments of this meeting",
        ] {
            let said = in_meeting(question, &lines).unwrap_or_else(|| panic!("{question}"));
            assert!(said.starts_with("You marked 1 moment as important:\n\n[00:11] me: \u{201c}A green kettle"), "{said}");
        }
        for question in ["What is important?", "Who marked it?", "What did we say about the budget in the marked part?", "What was the most important decision?"] {
            assert!(in_meeting(question, &lines).is_none(), "{question}");
        }
        let (said, sources) = in_all("What did I mark as important?", &lines).unwrap();
        assert!(said.contains("Call m: me: ") && said.ends_with("[1]") && sources[0].line_id == "l2", "{said}");
    }

    #[test]
    fn counts_per_meeting() {
        let lines = vec![line("a", "a0", 1.0, "Roof roof."), line("b", "b0", 1.0, "Nothing."), line("c", "c0", 5.0, "The roof."), line("c", "c1", 9.0, "Roof again.")];
        let (said, sources) = in_all("How many times was the roof mentioned?", &lines).unwrap();
        assert!(said.contains("4 times in 2 meetings") && said.contains("Call c: twice [1]") && said.contains("Call a: twice [2]"), "{said}");
        assert_eq!((sources[0].meeting_id.as_str(), sources[0].line_id.as_str()), ("c", "c0"));
    }

    #[test]
    fn knows_a_request_for_a_summary() {
        for yes in [
            "Write a short summary of this meeting", "Summarize", "What was this meeting about?", "What did we discuss?",
            "What did we talk about?", "What happened in this meeting?", "key points please", "Can you recap the call?", "tl;dr",
        ] {
            assert!(wants_summary(yes), "{yes}");
        }
        for no in [
            "Summarize what we said about the budget", "What was the important moment about?", "What did we decide?", "Who talked about pancakes?",
            "What happened after the vote?", "What happened with maintenance?", "What about the roof?",
        ] {
            assert!(!wants_summary(no), "{no}");
        }
    }
}
