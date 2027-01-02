//! Keeps Windows COM running until the app exits.
//!
//! cpal stores one audio-device enumerator for the whole process, but starts COM only on the
//! thread that made it. When the last such thread ends, Windows can unload the audio COM code and
//! leave cpal holding a dead pointer. Holding COM open prevents that.

#[link(name = "ole32")]
extern "system" {
    fn CoIncrementMTAUsage(cookie: *mut *mut std::ffi::c_void) -> i32;
}

/// Call before any audio-device call. Safe to call more than once.
pub fn keep_com_running() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let mut cookie = std::ptr::null_mut();
        // SAFETY: `cookie` is a valid out-pointer. It is never released, so COM stays up until exit.
        let result = unsafe { CoIncrementMTAUsage(&mut cookie) };
        if result < 0 {
            log::error!("Could not keep Windows COM running: 0x{:08X}", result as u32);
        }
    });
}

#[cfg(test)]
mod tests {
    use cpal::traits::HostTrait;

    fn use_audio_from_short_lived_threads() {
        for _ in 0..20 {
            std::thread::spawn(|| {
                let host = cpal::default_host();
                let _ = host.default_output_device();
                let _ = host.output_devices().map(|devices| devices.count());
            })
            .join()
            .unwrap();
        }
    }

    #[test]
    fn audio_calls_survive_the_end_of_earlier_threads() {
        super::keep_com_running();
        use_audio_from_short_lived_threads();
    }

    /// Shows the crash this module prevents. Run alone: it can end the whole test process.
    #[test]
    #[ignore]
    fn audio_calls_without_the_guard() {
        use_audio_from_short_lived_threads();
    }
}
