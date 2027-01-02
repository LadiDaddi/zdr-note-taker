//! Rule-based clean-up of dictated text. No language model, so it never rewrites a sentence.

use regex::{NoExpand, RegexBuilder};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Replacement {
    /// What the speech model writes. Empty for a word that only needs the right spelling.
    pub heard: String,
    /// What should be typed.
    pub write: String,
}

fn is_filler(word: &str) -> bool {
    // "UM" and "UH" in capitals are usually initials.
    let mut chars = word.chars();
    let rest_is_lower = chars.next().is_some() && chars.all(|c| c.is_lowercase());
    rest_is_lower && matches!(word.to_lowercase().as_str(), "um" | "umm" | "ummm" | "uh" | "uhh" | "uhhh" | "uhm" | "erm")
}

fn ends_sentence(text: &str) -> bool {
    text.ends_with(['.', '?', '!'])
}

fn remove_fillers(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut capital = false;
    for token in text.split_whitespace() {
        let word = token.trim_end_matches([',', '.', '?', '!', ';', ':', '…']);
        if is_filler(word) {
            let mark = &token[word.len()..];
            if let Some(last) = out.last_mut() {
                if ends_sentence(mark) && !ends_sentence(last) {
                    *last = format!("{}{mark}", last.trim_end_matches([',', ';', ':']));
                } else if mark.starts_with(',') && last.ends_with(',') {
                    // "So, um, I think" reads as "So I think".
                    last.pop();
                }
            }
            capital |= word.starts_with(char::is_uppercase);
            continue;
        }
        let starts = out.last().map_or(true, |last| ends_sentence(last));
        if capital && starts {
            let mut chars = token.chars();
            let first = chars.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            out.push(first + chars.as_str());
        } else {
            out.push(token.to_string());
        }
        capital = false;
    }
    out.join(" ")
}

/// Capital letters and punctuation. The words stay the same.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// As the speech model writes it.
    #[default]
    Formal,
    /// Fewer commas and no period at the end.
    Casual,
    /// Also small letters and no commas.
    VeryCasual,
    /// An exclamation mark at the end.
    Excited,
}

/// A comma after one of these at the start of a sentence can go.
const OPENERS: &[&str] = &["so", "well", "yeah", "yes", "no", "ok", "okay", "hey", "hi", "also", "and", "but", "oh", "anyway", "thanks", "sure", "then", "actually"];

/// "Hello" and "I", but not "NASA", "iPhone" or "B2B".
fn is_plain(word: &str) -> bool {
    word.chars().skip(1).all(|c| !c.is_uppercase() && !c.is_numeric())
}

fn style(text: &str, style: Style) -> String {
    let without_period = |text: &str| match text.strip_suffix('.') {
        Some(rest) if !rest.ends_with('.') => rest.to_string(),
        _ => text.to_string(),
    };
    match style {
        Style::Formal => text.to_string(),
        Style::Excited => match without_period(text) {
            short if short.len() < text.len() => short + "!",
            same => same,
        },
        Style::Casual => {
            let mut starts = true;
            let words: Vec<&str> = text.split(' ').map(|token| {
                let bare = token.strip_suffix(',').filter(|word| starts && OPENERS.contains(&word.to_lowercase().as_str()));
                starts = ends_sentence(token);
                bare.unwrap_or(token)
            }).collect();
            without_period(&words.join(" "))
        }
        Style::VeryCasual => {
            let words: Vec<String> = text.split(' ').map(|token| {
                let token = token.strip_suffix(',').unwrap_or(token);
                let letters = token.trim_matches(|c: char| !c.is_alphanumeric());
                if is_plain(letters) { token.to_lowercase() } else { token.to_string() }
            }).collect();
            without_period(&words.join(" "))
        }
    }
}

/// Everyday words an entry such as "IT" or "US" must not catch.
const SHORT_WORDS: &[&str] = &["a", "am", "an", "and", "are", "as", "at", "be", "but", "by", "can", "do", "for", "go", "had", "has", "he", "her", "him", "his", "hi", "how", "i", "if", "in", "is", "it", "its", "me", "my", "no", "not", "now", "of", "off", "oh", "ok", "on", "one", "or", "our", "out", "she", "so", "the", "to", "too", "up", "us", "was", "we", "who", "why", "you"];

/// Finds a phrase as whole words.
fn whole(phrase: &str, pattern: &str, any_case: bool) -> Option<regex::Regex> {
    let edge = |c: Option<char>| if c.is_some_and(|c| c.is_alphanumeric() || c == '_') { r"\b" } else { "" };
    RegexBuilder::new(&format!("{}{pattern}{}", edge(phrase.chars().next()), edge(phrase.chars().last())))
        .case_insensitive(any_case).build().ok()
}

/// "GitHub" also finds "git hub" and "Github". "Blue Kite" also finds "blue-kite".
fn spelling(word: &str) -> String {
    let mut pattern = String::new();
    let mut before: Option<char> = None;
    for c in word.chars() {
        if c == ' ' || c == '-' {
            if !pattern.ends_with(r"[\s-]?") {
                pattern.push_str(r"[\s-]?");
            }
        } else {
            if before.is_some_and(|b| b.is_lowercase() && b.is_alphabetic()) && c.is_uppercase() {
                pattern.push_str(r"[\s-]?");
            }
            pattern.push_str(&regex::escape(&c.to_string()));
        }
        before = Some(c);
    }
    pattern
}

pub fn tidy(text: &str, fillers: bool, chosen: Style, replacements: &[Replacement]) -> String {
    let text = if fillers { remove_fillers(text) } else { text.split_whitespace().collect::<Vec<_>>().join(" ") };
    // The dictionary comes last, so its spelling wins over the style.
    let mut text = style(&text, chosen);
    for r in replacements {
        let (heard, write) = (r.heard.trim(), r.write.trim());
        let pattern = if !heard.is_empty() {
            whole(heard, &regex::escape(heard), true)
        } else if write.is_empty() || SHORT_WORDS.contains(&write.to_lowercase().as_str()) {
            None
        } else {
            whole(write, &spelling(write), true)
        };
        if let Some(pattern) = pattern {
            text = pattern.replace_all(&text, NoExpand(&r.write)).into_owned();
        }
    }
    text.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fillers_go_and_the_sentence_still_reads() {
        for (said, typed) in [
            ("Um, I think so.", "I think so."),
            ("Uh the plan works.", "The plan works."),
            ("So, um, I think so.", "So I think so."),
            ("I want, uh, three.", "I want three."),
            ("We ship Friday, um. Then we rest.", "We ship Friday. Then we rest."),
            ("Done. Um, next item.", "Done. Next item."),
            ("Um.", ""),
            // Not fillers.
            ("Uh-huh, the UM umbrella.", "Uh-huh, the UM umbrella."),
        ] {
            assert_eq!(tidy(said, true, Style::Formal, &[]), typed);
        }
        assert_eq!(tidy("Um,  yes.", false, Style::Formal, &[]), "Um, yes.");
    }

    #[test]
    fn replacements_match_whole_words_and_are_literal() {
        let list = [
            Replacement { heard: "blew kite".into(), write: "Blue Kite".into() },
            Replacement { heard: "cat".into(), write: "$1 dog".into() },
            Replacement { heard: "C++".into(), write: "Cpp".into() },
            Replacement { heard: " ".into(), write: "x".into() },
        ];
        assert_eq!(tidy("Blew Kite, cat, category, C++.", true, Style::Formal, &list), "Blue Kite, $1 dog, category, Cpp.");
    }
    #[test]
    fn a_style_changes_capitals_and_punctuation_but_no_words() {
        let said = "So, I called NASA, and Maria, about 1,000 iPhones. It went well.";
        for (chosen, typed) in [
            (Style::Formal, said),
            (Style::Casual, "So I called NASA, and Maria, about 1,000 iPhones. It went well"),
            (Style::VeryCasual, "so i called NASA and maria about 1,000 iPhones. it went well"),
            (Style::Excited, "So, I called NASA, and Maria, about 1,000 iPhones. It went well!"),
        ] {
            assert_eq!(tidy(said, true, chosen, &[]), typed);
        }
        for chosen in [Style::Casual, Style::VeryCasual, Style::Excited] {
            assert!(tidy("Are you there?", true, chosen, &[]).ends_with('?'));
            assert!(tidy("Wait...", true, chosen, &[]).ends_with("..."));
        }
    }

    /// The examples on the Style page.
    #[test]
    fn the_examples_on_screen_are_true() {
        let page = include_str!("../../../src/components/Dictation/Styles.tsx");
        for chosen in [Style::Formal, Style::Casual, Style::VeryCasual, Style::Excited] {
            let typed = tidy("So, are you free Friday? I can book the room.", true, chosen, &[]);
            assert!(page.contains(&format!("'{typed}'")), "{typed}");
        }
    }

    #[test]
    fn a_word_alone_fixes_its_spelling_in_every_style() {
        let word = |write: &str| Replacement { heard: String::new(), write: write.into() };
        let list = [word("GitHub"), word("Blue Kite"), word("Contoso"), word("IT"), word("")];
        let said = "I put it on git hub, Github and GITHUB. Blue-kite and contoso too. Get hubs.";
        assert_eq!(tidy(said, true, Style::Formal, &list), "I put it on GitHub, GitHub and GitHub. Blue Kite and Contoso too. Get hubs.");
        assert_eq!(tidy("Contoso, please.", true, Style::VeryCasual, &list), "Contoso please");
        // "to get her" is not "Together".
        assert_eq!(tidy("I came to get her.", true, Style::Formal, &[word("Together")]), "I came to get her.");
    }
}
