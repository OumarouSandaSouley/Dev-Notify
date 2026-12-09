//! Discreet cross-platform audio chimes synthesized in pure Rust and played
//! in-process via `rodio`.

use std::f32::consts::TAU;
use std::num::NonZero;

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, Player};

const SAMPLE_RATE: u32 = 48_000;
const CHIME_PEAK_GAIN: f32 = 0.22;

/// Semantic chime type corresponding to command completion outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChimeKind {
    /// Bright, brief ascending chime for exit code `0`.
    Success,
    /// Muted, calm descending chime for non-zero exit codes.
    Failure,
}

/// Pluggable audio playback backend for completion chimes.
pub trait AudioBackend: Send + Sync {
    /// Plays the requested chime, returning an error message if audio output is
    /// unavailable or fails.
    fn play(&self, kind: ChimeKind) -> Result<(), String>;
}

/// Cross-platform in-process audio backend backed by `rodio`.
#[derive(Debug, Default, Clone, Copy)]
pub struct RodioAudioBackend;

impl AudioBackend for RodioAudioBackend {
    fn play(&self, kind: ChimeKind) -> Result<(), String> {
        let mut sink_handle = DeviceSinkBuilder::open_default_sink()
            .map_err(|err| format!("failed to open audio output: {err}"))?;
        sink_handle.log_on_drop(false);
        let player = Player::connect_new(sink_handle.mixer());

        let samples = synthesize_chime(kind);
        let channels = NonZero::new(1).expect("non-zero channel count");
        let rate = NonZero::new(SAMPLE_RATE).expect("non-zero sample rate");
        player.append(SamplesBuffer::new(channels, rate, samples));
        player.sleep_until_end();
        Ok(())
    }
}

struct ToneSpec {
    start_ms: f32,
    duration_ms: f32,
    freq_hz: f32,
    decay_rate: f32,
}

/// Synthesizes a smooth, discreet 48 kHz mono `f32` chime with soft attack,
/// warm second-harmonic coloring, and exponential decay.
#[must_use]
pub fn synthesize_chime(kind: ChimeKind) -> Vec<f32> {
    let tones: &[ToneSpec] = match kind {
        ChimeKind::Success => &[
            // Crisp ascending perfect fifth (E5 -> B5)
            ToneSpec {
                start_ms: 0.0,
                duration_ms: 170.0,
                freq_hz: 659.25,
                decay_rate: 16.0,
            },
            ToneSpec {
                start_ms: 85.0,
                duration_ms: 265.0,
                freq_hz: 987.77,
                decay_rate: 12.0,
            },
        ],
        ChimeKind::Failure => &[
            // Calm, muted descending major third (E4 -> C4)
            ToneSpec {
                start_ms: 0.0,
                duration_ms: 180.0,
                freq_hz: 329.63,
                decay_rate: 14.0,
            },
            ToneSpec {
                start_ms: 95.0,
                duration_ms: 285.0,
                freq_hz: 261.63,
                decay_rate: 11.0,
            },
        ],
    };

    let total_ms = tones
        .iter()
        .map(|t| t.start_ms + t.duration_ms)
        .fold(0.0_f32, f32::max);
    let total_samples = ((total_ms / 1000.0) * SAMPLE_RATE as f32).ceil() as usize;
    let mut buffer = vec![0.0_f32; total_samples];

    for tone in tones {
        mix_tone(&mut buffer, tone);
    }

    // Apply a brief 8 ms tail fade to guarantee a clean zero end-point.
    let tail_samples = ((0.008 * SAMPLE_RATE as f32) as usize).min(buffer.len());
    let start_tail = buffer.len().saturating_sub(tail_samples);
    for (idx, sample) in buffer[start_tail..].iter_mut().enumerate() {
        let ratio = 1.0 - (idx as f32 / tail_samples.max(1) as f32);
        *sample *= ratio;
    }

    for sample in &mut buffer {
        *sample = (*sample * CHIME_PEAK_GAIN).clamp(-1.0, 1.0);
    }

    buffer
}

fn mix_tone(buffer: &mut [f32], tone: &ToneSpec) {
    let start_idx = ((tone.start_ms / 1000.0) * SAMPLE_RATE as f32) as usize;
    let len_samples = ((tone.duration_ms / 1000.0) * SAMPLE_RATE as f32) as usize;
    let attack_secs = 0.008_f32;

    for offset in 0..len_samples {
        let Some(slot) = buffer.get_mut(start_idx + offset) else {
            break;
        };
        let t = offset as f32 / SAMPLE_RATE as f32;
        let attack = (t / attack_secs).min(1.0);
        // Smooth raised-cosine onset prevents audible clicks.
        let smooth_attack = 0.5 - 0.5 * (std::f32::consts::PI * attack).cos();
        let env = smooth_attack * (-tone.decay_rate * t).exp();

        let fundamental = (TAU * tone.freq_hz * t).sin();
        let harmonic =
            0.16 * (TAU * (tone.freq_hz * 2.0) * t).sin() * (-tone.decay_rate * 1.8 * t).exp();
        *slot += env * (fundamental + harmonic);
    }
}

/// Sample rate in Hz of chimes produced by [`synthesize_chime`].
#[must_use]
pub const fn chime_sample_rate() -> u32 {
    SAMPLE_RATE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesized_chimes_are_non_empty_bounded_and_click_free() {
        for kind in [ChimeKind::Success, ChimeKind::Failure] {
            let samples = synthesize_chime(kind);
            assert!(samples.len() > (chime_sample_rate() / 4) as usize);
            assert!(samples
                .iter()
                .all(|s| s.is_finite() && (-1.0..=1.0).contains(s)));

            let first = samples.first().copied().unwrap_or(1.0);
            let last = samples.last().copied().unwrap_or(1.0);
            assert!(first.abs() < 1e-4, "onset should start near zero: {first}");
            assert!(last.abs() < 1e-3, "tail should end near zero: {last}");

            let peak = samples.iter().fold(0.0_f32, |acc, &s| acc.max(s.abs()));
            assert!(
                peak > 0.05 && peak <= CHIME_PEAK_GAIN * 1.25,
                "discreet audible peak expected, got {peak}"
            );
        }
    }

    #[test]
    fn success_and_failure_chimes_are_distinct() {
        let success = synthesize_chime(ChimeKind::Success);
        let failure = synthesize_chime(ChimeKind::Failure);
        assert_ne!(success, failure);
    }
}
