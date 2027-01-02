//! Turns a spoken due date ("by Friday", "January 5th") into a calendar date.
//! Plain rules, not the model: a wrong date is worse than none, so anything unclear gives None.

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const FULL_MONTHS: [&str; 12] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december",
];
const NUMBERS: [&str; 13] =
    ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
const ORDINALS: [&str; 20] = [
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth", "eleventh", "twelfth",
    "thirteenth", "fourteenth", "fifteenth", "sixteenth", "seventeenth", "eighteenth", "nineteenth", "twentieth",
];

fn weekday(word: &str) -> Option<Weekday> {
    const DAYS: [(&str, Weekday); 7] = [
        ("monday", Weekday::Mon), ("tuesday", Weekday::Tue), ("wednesday", Weekday::Wed), ("thursday", Weekday::Thu),
        ("friday", Weekday::Fri), ("saturday", Weekday::Sat), ("sunday", Weekday::Sun),
    ];
    let word = word.strip_suffix("'s").unwrap_or(word);
    DAYS.iter().find(|(name, _)| *name == word || (word.len() == 3 && name.starts_with(word))).map(|d| d.1)
}

fn month(word: &str) -> Option<u32> {
    let at = FULL_MONTHS.iter().position(|m| *m == word)
        .or_else(|| MONTHS.iter().position(|m| *m == word))
        .or_else(|| (word == "sept").then_some(8))?;
    Some(at as u32 + 1)
}

fn number(word: &str) -> Option<u32> {
    if matches!(word, "a" | "an") {
        return Some(1);
    }
    NUMBERS.iter().position(|n| *n == word).map(|n| n as u32).or_else(|| word.parse().ok())
}

/// "5", "5th", "fifth"
fn day(word: &str) -> Option<u32> {
    let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let ending = &word[digits.len()..];
    if !digits.is_empty() && matches!(ending, "" | "st" | "nd" | "rd" | "th") {
        return digits.parse().ok().filter(|d| (1..=31).contains(d));
    }
    ORDINALS.iter().position(|o| *o == word).map(|d| d as u32 + 1)
}

/// The next time this month and day come round. A date a few weeks back is kept as overdue.
fn in_year(base: NaiveDate, month: u32, day: u32, year: Option<i32>) -> Option<NaiveDate> {
    if let Some(year) = year {
        return NaiveDate::from_ymd_opt(year, month, day);
    }
    let this = NaiveDate::from_ymd_opt(base.year(), month, day)?;
    if this < base - Days::new(60) { NaiveDate::from_ymd_opt(base.year() + 1, month, day) } else { Some(this) }
}

fn month_end(base: NaiveDate) -> Option<NaiveDate> {
    base.with_day(1)?.checked_add_months(Months::new(1))?.pred_opt()
}

fn monday(base: NaiveDate) -> NaiveDate {
    base - Days::new(base.weekday().num_days_from_monday() as u64)
}

/// `base` is the day of the meeting. With `fixed_only`, only full dates count, for a meeting
/// whose real day is unknown.
pub fn resolve(said: &str, base: NaiveDate, fixed_only: bool) -> Option<NaiveDate> {
    let said = said.to_lowercase().replace('’', "'");
    let words: Vec<&str> = said
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '/' | '\'' | '-')))
        .filter(|w| !w.is_empty())
        .collect();

    // January 5th / the 5th of January / 2027-01-05 / 1/5
    for (i, word) in words.iter().enumerate() {
        if let Ok(date) = NaiveDate::parse_from_str(word, "%Y-%m-%d") {
            return Some(date);
        }
        let slashed: Vec<u32> = word.split('/').filter_map(|p| p.parse().ok()).collect();
        if word.contains('/') {
            // Month first, as written in the United States.
            return match slashed[..] {
                [m, d] => in_year(base, m, d, None),
                [m, d, y] => in_year(base, m, d, Some(if y < 100 { 2000 + y as i32 } else { y as i32 })),
                _ => None,
            };
        }
        if let Some(m) = month(word) {
            let after = words.get(i + 1).and_then(|w| day(w)).map(|d| (d, i + 2));
            let before = || {
                let back = if i >= 2 && words[i - 1] == "of" { i - 2 } else { i.checked_sub(1)? };
                day(words[back]).map(|d| (d, i + 1))
            };
            if let Some((d, next)) = after.or_else(before) {
                let year = words.get(next).and_then(|w| w.parse::<i32>().ok()).filter(|y| (2000..2100).contains(y));
                return in_year(base, m, d, year);
            }
            // "may" is usually not the month, and a bare month is no due date.
        }
    }
    if fixed_only {
        return None;
    }

    let has = |phrase: &str| format!(" {} ", words.join(" ")).contains(&format!(" {phrase} "));
    if has("day after tomorrow") {
        return Some(base + Days::new(2));
    }
    if has("tomorrow") {
        return Some(base + Days::new(1));
    }
    if ["today", "tonight", "end of day", "end of the day", "eod", "this afternoon", "this evening", "this morning"].iter().any(|p| has(p)) {
        return Some(base);
    }
    for (i, word) in words.iter().enumerate() {
        let Some(wanted) = weekday(word) else { continue };
        let ahead = (7 + wanted.num_days_from_monday() - base.weekday().num_days_from_monday()) % 7;
        // On a Friday, "Friday" means the next one.
        let coming = base + Days::new(if ahead == 0 { 7 } else { ahead as u64 });
        let before = i.checked_sub(1).map(|b| words[b]);
        return match before {
            Some("last") => None,
            Some("next") => Some(monday(base) + Days::new(7 + wanted.num_days_from_monday() as u64)),
            _ if has("week from") => Some(coming + Days::new(7)),
            _ => Some(coming),
        };
    }
    if has("end of next week") {
        return Some(monday(base) + Days::new(11));
    }
    if ["end of week", "end of the week", "this week", "eow", "end of this week"].iter().any(|p| has(p)) {
        let friday = monday(base) + Days::new(4);
        return Some(friday.max(base));
    }
    if ["end of month", "end of the month", "this month", "eom", "month end"].iter().any(|p| has(p)) {
        return month_end(base);
    }
    if has("end of next month") {
        return month_end(base.checked_add_months(Months::new(1))?);
    }
    // in two weeks / within 3 days / a week from now
    for pair in words.windows(2) {
        let Some(count) = number(pair[0]).filter(|n| *n <= 366) else { continue };
        match pair[1] {
            "day" | "days" => return Some(base + Days::new(count as u64)),
            "week" | "weeks" => return Some(base + Days::new(7 * count as u64)),
            "month" | "months" => return base.checked_add_months(Months::new(count)),
            _ => {}
        }
    }
    if has("next week") {
        return Some(monday(base) + Days::new(11)); // its Friday
    }
    // the 15th
    let spoken = words.iter().find(|w| w.ends_with(|c: char| c.is_ascii_alphabetic()) && has(&format!("the {w}")))?;
    let d = day(spoken).filter(|_| !matches!(*spoken, "first" | "second" | "third"))?;
    let this = base.with_day(d);
    match this.filter(|t| *t >= base) {
        Some(date) => Some(date),
        None => base.with_day(1)?.checked_add_months(Months::new(1))?.with_day(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spoken_dates() {
        let base = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap(); // a Wednesday
        for (said, expected) in [
            ("by Friday", "2027-01-01"),
            ("on Wednesday", "2027-01-06"),
            ("next Friday", "2027-01-08"),
            ("a week from Friday", "2027-01-08"),
            ("tomorrow morning", "2026-12-31"),
            ("the day after tomorrow", "2027-01-01"),
            ("end of day", "2026-12-30"),
            ("by the end of the week", "2027-01-01"),
            ("end of the month", "2026-12-31"),
            ("next week", "2027-01-08"),
            ("in two weeks", "2027-01-13"),
            ("within 3 days", "2027-01-02"),
            ("January 5th", "2027-01-05"),
            ("january fifth", "2027-01-05"),
            ("the 5th of January", "2027-01-05"),
            ("December 12", "2026-12-12"),
            ("March 3, 2028", "2028-03-03"),
            ("1/15", "2027-01-15"),
            ("the 15th", "2027-01-15"),
            ("the 31st", "2026-12-31"),
        ] {
            assert_eq!(resolve(said, base, false).map(|d| d.to_string()).as_deref(), Some(expected), "{said}");
        }
        for unclear in ["soon", "as soon as possible", "last Friday", "may be later", "the second one", "February 30th", "13/45", "", "the first draft"] {
            assert_eq!(resolve(unclear, base, false), None, "{unclear}");
        }
    }

    #[test]
    fn an_imported_file_gets_only_full_dates() {
        let base = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        assert_eq!(resolve("by Friday", base, true), None);
        assert_eq!(resolve("January 5th", base, true).unwrap().to_string(), "2027-01-05");
    }
}
