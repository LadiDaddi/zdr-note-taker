//! Who said what. Audio goes to a local speaker model and is dropped; only turn times are kept,
//! and only until the recording ends. No voiceprint is stored, so numbers restart every meeting.

pub mod sortformer;

use anyhow::{anyhow, Result};
use sortformer::{DiarizationConfig, Sortformer, SpeakerSegment, StreamingProfile};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, watch};

const RATE: f64 = 16_000.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub speaker: Option<usize>,
}

/// Turn word start times (relative to `offset`) into words on the recording clock.
pub fn timed_words(words: Vec<(String, f64)>, offset: f64, duration: f64) -> Vec<Word> {
    let starts: Vec<f64> = words.iter().map(|w| w.1).collect();
    words
        .into_iter()
        .enumerate()
        .map(|(i, (text, start))| {
            let next = starts.get(i + 1).copied().unwrap_or(duration);
            // A long pause after a word is not part of the word.
            let end = next.min(start + 0.8).max(start + 0.08);
            Word { text, start: offset + start, end: offset + end, speaker: None }
        })
        .collect()
}

/// For engines without word times: spread the words evenly by length. Speaker changes inside
/// a segment are then approximate.
pub fn estimated_words(text: &str, offset: f64, duration: f64) -> Vec<Word> {
    let total = text.split_whitespace().map(|w| w.chars().count() + 1).sum::<usize>().max(1) as f64;
    let mut at = 0.0;
    let words = text
        .split_whitespace()
        .map(|w| {
            let start = at;
            at += duration * (w.chars().count() + 1) as f64 / total;
            (w.to_string(), start)
        })
        .collect();
    timed_words(words, offset, duration)
}

/// Give every word the speaker who talks most during it.
pub fn assign(words: &mut [Word], turns: &[SpeakerSegment]) {
    let turns: Vec<(f64, f64, usize)> =
        turns.iter().map(|t| (t.start as f64 / RATE, t.end as f64 / RATE, t.speaker_id)).collect();
    for word in words.iter_mut() {
        let mut talk = [0.0_f64; sortformer::NUM_SPEAKERS];
        let mut nearest: Option<(f64, usize)> = None;
        for &(start, end, id) in &turns {
            talk[id] += (word.end.min(end) - word.start.max(start)).max(0.0);
            let gap = (start - word.end).max(word.start - end).max(0.0);
            if gap <= 1.5 && nearest.map_or(true, |(best, _)| gap < best) {
                nearest = Some((gap, id));
            }
        }
        let best = (0..talk.len()).max_by(|&a, &b| talk[a].total_cmp(&talk[b])).unwrap();
        word.speaker = if talk[best] > 0.0 { Some(best) } else { nearest.map(|n| n.1) };
    }
    // One stray word inside someone else's sentence is nearly always a boundary error.
    for i in 1..words.len().saturating_sub(1) {
        if words[i - 1].speaker == words[i + 1].speaker
            && words[i].speaker != words[i - 1].speaker
            && words[i].end - words[i].start < 0.5
            && !words[i - 1].text.ends_with(['.', '?', '!'])
        {
            words[i].speaker = words[i - 1].speaker;
        }
    }
}

/// Numbers speakers 1, 2, 3 in the order they first appear in the transcript.
#[derive(Default)]
pub struct Labels(Vec<usize>);

impl Labels {
    pub fn label(&mut self, speaker: usize) -> String {
        let index = self.0.iter().position(|&s| s == speaker).unwrap_or_else(|| {
            self.0.push(speaker);
            self.0.len() - 1
        });
        format!("Speaker {}", index + 1)
    }
}

/// Speaker turns for the recording in progress.
pub struct Live {
    turns: Mutex<Vec<SpeakerSegment>>,
    /// Seconds of audio analysed so far; infinite once finished or failed.
    done: watch::Sender<f64>,
    /// Set when the model stopped working. Taken once, to warn the user once.
    failed: std::sync::atomic::AtomicBool,
}

static LIVE: Mutex<Option<Arc<Live>>> = Mutex::new(None);

pub fn current() -> Option<Arc<Live>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn config() -> DiarizationConfig {
    DiarizationConfig { min_duration_on: 0.1, min_duration_off: 0.2, ..Default::default() }
}

/// Start the live speaker thread. It ends when the returned sender is dropped.
pub fn start_live() -> Option<mpsc::UnboundedSender<Vec<f32>>> {
    *LIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let path = crate::privacy::models::speaker_model()?;
    let live = Arc::new(Live { turns: Mutex::new(Vec::new()), done: watch::channel(0.0).0, failed: false.into() });
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<f32>>();
    let worker = Arc::clone(&live);
    std::thread::Builder::new()
        .name("speakers".into())
        .spawn(move || {
            let result = (|| -> Result<()> {
                let mut model = Sortformer::load(&path, 2, config(), StreamingProfile::live())?;
                let add = |turns: Vec<SpeakerSegment>| {
                    worker.turns.lock().unwrap_or_else(|e| e.into_inner()).extend(turns)
                };
                while let Some(samples) = rx.blocking_recv() {
                    add(model.feed(&samples)?);
                    worker.done.send_replace(model.processed_samples() as f64 / RATE);
                }
                add(model.flush()?);
                Ok(())
            })();
            if let Err(error) = result {
                log::error!("Speaker detection stopped: {error}");
                worker.failed.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            worker.done.send_replace(f64::INFINITY);
        })
        .ok()?;
    *LIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(live);
    Some(tx)
}

impl Live {
    /// True the first time it is asked after speaker detection stopped working.
    pub fn take_failure(&self) -> bool {
        self.failed.swap(false, std::sync::atomic::Ordering::SeqCst)
    }

    /// Wait until audio up to `until` seconds is analysed, then label the words.
    /// On a slow PC this gives up after a while and leaves words unlabelled rather than stall.
    pub async fn assign(&self, words: &mut [Word], until: f64) {
        let mut done = self.done.subscribe();
        let ready = tokio::time::timeout(Duration::from_secs(45), done.wait_for(|t| *t >= until)).await;
        if ready.is_err() {
            log::warn!("Speaker detection is behind; a segment was left without a speaker");
        }
        let turns: Vec<SpeakerSegment> = {
            let all = self.turns.lock().unwrap_or_else(|e| e.into_inner());
            let from = words.first().map_or(0.0, |w| w.start) - 2.0;
            all.iter().filter(|t| t.end as f64 / RATE >= from).cloned().collect()
        };
        assign(words, &turns);
    }
}

/// Speaker turns for a whole file, using the model's higher-accuracy offline settings.
pub fn diarize_file(
    path: &Path,
    samples: &[f32],
    keep_going: impl Fn(f32) -> bool,
) -> Result<Vec<SpeakerSegment>> {
    let threads = (std::thread::available_parallelism().map_or(2, |n| n.get()) / 2).clamp(1, 6);
    let mut model = Sortformer::load(path, threads, config(), StreamingProfile::offline())?;
    let mut turns = Vec::new();
    let step = 16_000 * 27;
    for (i, chunk) in samples.chunks(step).enumerate() {
        if !keep_going((i * step) as f32 / samples.len() as f32) {
            return Err(anyhow!("Import cancelled"));
        }
        turns.extend(model.feed(chunk)?);
    }
    turns.extend(model.flush()?);
    Ok(turns)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(start: f64, end: f64, speaker_id: usize) -> SpeakerSegment {
        SpeakerSegment { start: (start * RATE) as u64, end: (end * RATE) as u64, speaker_id }
    }

    #[test]
    fn splits_one_segment_between_two_speakers() {
        let raw = ["Are", "you", "ready?", "Yes", "I", "am."];
        let raw = raw.iter().enumerate().map(|(i, w)| (w.to_string(), i as f64 * 0.5)).collect();
        let mut words = timed_words(raw, 10.0, 3.0);
        assign(&mut words, &[turn(10.0, 11.45, 3), turn(11.5, 13.0, 0)]);
        let ids: Vec<_> = words.iter().map(|w| w.speaker).collect();
        assert_eq!(ids, [Some(3), Some(3), Some(3), Some(0), Some(0), Some(0)]);
        let mut labels = Labels::default();
        assert_eq!((labels.label(3), labels.label(0), labels.label(3)),
                   ("Speaker 1".into(), "Speaker 2".into(), "Speaker 1".into()));
    }

    #[test]
    fn stray_word_is_absorbed_but_a_reply_is_kept() {
        let raw = vec![("we".into(), 0.0), ("should".into(), 0.3), ("go.".into(), 0.6)];
        let mut words = timed_words(raw, 0.0, 0.9);
        assign(&mut words, &[turn(0.0, 0.3, 0), turn(0.3, 0.6, 1), turn(0.6, 0.9, 0)]);
        assert!(words.iter().all(|w| w.speaker == Some(0)));

        let raw = vec![("Agreed?".into(), 0.0), ("Yes.".into(), 0.3), ("Good.".into(), 0.6)];
        let mut words = timed_words(raw, 0.0, 0.9);
        assign(&mut words, &[turn(0.0, 0.3, 0), turn(0.3, 0.6, 1), turn(0.6, 0.9, 0)]);
        assert_eq!(words[1].speaker, Some(1));
    }

    #[test]
    fn far_from_any_turn_stays_unlabelled() {
        let mut words = estimated_words("hello there", 20.0, 1.0);
        assign(&mut words, &[turn(0.0, 5.0, 0)]);
        assert!(words.iter().all(|w| w.speaker.is_none()));
    }

    /// Real model check: SPEAKER_WAV=16k-mono.wav cargo test real_speakers -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_speakers() {
        let path = std::path::PathBuf::from(std::env::var("SPEAKER_MODEL").unwrap());
        let bytes = std::fs::read(std::env::var("SPEAKER_WAV").unwrap()).unwrap();
        let samples: Vec<f32> = bytes[44..].chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        for (name, profile) in [("live", StreamingProfile::live()), ("offline", StreamingProfile::offline())] {
            let mut model = Sortformer::load(&path, 2, config(), profile).unwrap();
            let clock = std::time::Instant::now();
            let mut turns = Vec::new();
            for chunk in samples.chunks(1600) {
                turns.extend(model.feed(chunk).unwrap());
            }
            turns.extend(model.flush().unwrap());
            println!("{name}: {:.1}s audio in {:.1}s", samples.len() as f64 / RATE, clock.elapsed().as_secs_f64());
            for t in turns {
                println!("  {:6.2}-{:6.2} S{}", t.start as f64 / RATE, t.end as f64 / RATE, t.speaker_id);
            }
        }
    }
}
