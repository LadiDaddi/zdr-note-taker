use std::sync::{Arc, Mutex};
use log::{info, error};
use tokio::sync::mpsc;
use serde::{Serialize, Deserialize};

use super::recording_state::AudioChunk;

/// Structured transcript segment for JSON export
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub id: String,
    pub text: String,
    pub audio_start_time: f64, // Seconds from recording start
    pub audio_end_time: f64,   // Seconds from recording start
    pub duration: f64,          // Segment duration in seconds
    pub display_time: String,   // Formatted time for display like "[02:15]"
    pub confidence: f32,
    pub sequence_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
}

/// Holds the transcript in memory until the interface saves it in the encrypted database.
/// There is no code path that writes captured audio.
pub struct RecordingSaver {
    meeting_name: Option<String>,
    transcript_segments: Arc<Mutex<Vec<TranscriptSegment>>>,
}

impl RecordingSaver {
    pub fn new() -> Self {
        Self {
            meeting_name: None,
            transcript_segments: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Set the meeting name for this recording session
    pub fn set_meeting_name(&mut self, name: Option<String>) {
        self.meeting_name = name;
    }

    /// Add or update a structured transcript segment (upserts based on sequence_id)
    pub fn add_transcript_segment(&self, segment: TranscriptSegment) {
        if let Ok(mut segments) = self.transcript_segments.lock() {
            // Check if segment with same sequence_id exists (update it)
            if let Some(existing) = segments.iter_mut().find(|s| s.sequence_id == segment.sequence_id) {
                *existing = segment.clone();
                info!("Updated transcript segment {} (seq: {}) - total segments: {}",
                      segment.id, segment.sequence_id, segments.len());
            } else {
                // New segment, add it
                segments.push(segment.clone());
                info!("Added new transcript segment {} (seq: {}) - total segments: {}",
                      segment.id, segment.sequence_id, segments.len());
            }
        } else {
            error!("Failed to lock transcript segments for adding segment {}", segment.id);
        }
    }

    /// Legacy method for backward compatibility - converts text to basic segment
    pub fn add_transcript_chunk(&self, text: String) {
        let segment = TranscriptSegment {
            id: format!("seg_{}", chrono::Utc::now().timestamp_millis()),
            text,
            audio_start_time: 0.0,
            audio_end_time: 0.0,
            duration: 0.0,
            display_time: "[00:00]".to_string(),
            confidence: 1.0,
            sequence_id: 0,
            speaker: None,
        };
        self.add_transcript_segment(segment);
    }

    /// Discard captured audio.
    ///
    /// The channel is drained until the pipeline closes it, so shutdown and flush
    /// ordering stay the same as upstream. Chunks are dropped from memory immediately.
    pub fn start_accumulation(&mut self, mut receiver: mpsc::UnboundedReceiver<AudioChunk>) {
        tokio::spawn(async move {
            while receiver.recv().await.is_some() {}
            info!("Audio discard task ended");
        });
    }

    /// Always zero saved chunks: audio is never stored.
    pub fn get_stats(&self) -> (usize, u32) {
        (0, 48000)
    }

    /// Get accumulated transcript segments (for reload sync)
    pub fn get_transcript_segments(&self) -> Vec<TranscriptSegment> {
        if let Ok(segments) = self.transcript_segments.lock() {
            segments.clone()
        } else {
            Vec::new()
        }
    }

    /// Get meeting name (for reload sync)
    pub fn get_meeting_name(&self) -> Option<String> {
        self.meeting_name.clone()
    }
}

impl Default for RecordingSaver {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::recording_state::DeviceType;

    #[tokio::test]
    async fn drains_audio_and_keeps_only_text() {
        let mut saver = RecordingSaver::new();
        let (tx, rx) = mpsc::unbounded_channel();
        saver.start_accumulation(rx);
        for chunk_id in 0..2000 {
            tx.send(AudioChunk {
                data: vec![0.25; 4800],
                sample_rate: 48000,
                timestamp: chunk_id as f64 * 0.1,
                chunk_id,
                device_type: DeviceType::Microphone,
            }).expect("receiver must stay open until the pipeline closes the channel");
        }
        tokio::task::yield_now().await;
        assert!(!tx.is_closed());
        drop(tx);
        saver.add_transcript_chunk("hello".to_string());
        assert_eq!(saver.get_transcript_segments().len(), 1);
    }
}
