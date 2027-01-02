/// Supported audio file extensions for import and retranscription.
///
/// All are decoded in-process by Symphonia: MP4, MOV, M4A, WAV, MP3, FLAC, OGG, AAC.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "m4a", "wav", "mp3", "flac", "ogg", "aac"
];
