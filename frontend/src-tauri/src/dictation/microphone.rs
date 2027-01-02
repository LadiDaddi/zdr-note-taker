//! Records the microphone into memory for one dictation.

use crate::audio::devices::{default_input_device, AudioDevice, DeviceType as Direction};
use crate::audio::recording_state::{AudioChunk, DeviceType, RecordingState};
use crate::audio::stream::AudioStream;
use anyhow::{anyhow, Result};
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

pub struct Microphone {
    stream: AudioStream,
    state: Arc<RecordingState>,
    first: AudioChunk,
    chunks: UnboundedReceiver<AudioChunk>,
}

impl Microphone {
    /// Opens the microphone picked in Settings > Recordings, or the system default.
    pub async fn open(app: &AppHandle) -> Result<Self> {
        let picked = crate::audio::recording_preferences::load_recording_preferences(app).await
            .ok().and_then(|p| p.preferred_mic_device);
        if let Some(name) = picked {
            match Self::open_device(AudioDevice::new(name, Direction::Input)).await {
                Ok(open) => return Ok(open),
                Err(e) => log::warn!("Chosen microphone did not open, using the default: {e}"),
            }
        }
        let device = tokio::task::spawn_blocking(default_input_device).await?
            .map_err(|_| anyhow!("No microphone found"))?;
        Self::open_device(device).await.map_err(|e| {
            log::error!("Microphone did not open: {e}");
            anyhow!("The microphone could not be opened")
        })
    }

    async fn open_device(device: AudioDevice) -> Result<Self> {
        let state = RecordingState::new();
        state.set_keep_raw_volume();
        let (sender, mut chunks) = unbounded_channel();
        state.set_audio_sender(sender);
        state.start_recording()?;
        let stream = AudioStream::create(Arc::new(device), state.clone(), DeviceType::Microphone, None).await?;
        // An open microphone can take a while to deliver sound. "Listening" must not show before it does.
        match tokio::time::timeout(Duration::from_secs(5), chunks.recv()).await {
            Ok(Some(first)) => Ok(Self { stream, state, first, chunks }),
            _ => {
                let _ = stream.stop().await;
                state.stop_recording();
                Err(anyhow!("The microphone opened but sent no sound"))
            }
        }
    }

    /// Stop, and return everything heard as 16 kHz mono at an even volume.
    pub async fn finish(mut self) -> Result<Vec<f32>> {
        let stopped = self.stream.stop().await;
        self.state.stop_recording();
        let mut rate = self.first.sample_rate;
        let mut samples = self.first.data;
        while let Ok(chunk) = self.chunks.try_recv() {
            rate = chunk.sample_rate;
            samples.extend(chunk.data);
        }
        if samples.is_empty() {
            stopped?;
        }
        tokio::task::spawn_blocking(move || {
            crate::audio::audio_processing::resample(&samples, rate, 16_000).map(even_out)
        }).await?
    }
}

/// Raise quiet speech with one gain for the whole dictation. A key click is brief, so it does not
/// set the level. The limit keeps an empty recording quiet.
fn even_out(mut samples: Vec<f32>) -> Vec<f32> {
    let mut levels: Vec<f32> = samples.iter().map(|s| s.abs()).collect();
    if levels.is_empty() {
        return samples;
    }
    let loud = levels.len() * 199 / 200;
    let loud = *levels.select_nth_unstable_by(loud, f32::total_cmp).1;
    let gain = (0.5 / loud.max(1e-6)).clamp(1.0, 20.0);
    for sample in &mut samples {
        *sample = (*sample * gain).clamp(-1.0, 1.0);
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::even_out;

    #[test]
    fn quiet_speech_is_raised_evenly_despite_a_key_click() {
        let mut samples = vec![0.05f32; 16_000];
        samples[10] = 0.9;
        let out = even_out(samples);
        assert!((out[0] - 0.5).abs() < 0.01 && (out[15_999] - 0.5).abs() < 0.01);
        assert_eq!(out[10], 1.0);
    }

    #[test]
    fn loud_speech_is_left_alone_and_silence_stays_quiet() {
        assert_eq!(even_out(vec![0.7; 1000])[5], 0.7);
        assert!(even_out(vec![0.0005; 1000])[5] < 0.02);
        assert!(even_out(Vec::new()).is_empty());
    }
}
