use std::f32::consts::TAU;

/// Synthesized in-memory PCM WAV sound effects (zero external asset files).
pub struct SoundBank {
    pub meow: Vec<u8>,
    pub purr: Vec<u8>,
    pub dizzy: Vec<u8>,
}

impl SoundBank {
    pub fn generate() -> Self {
        Self {
            meow: synth_meow_wav(),
            purr: synth_purr_wav(),
            dizzy: synth_dizzy_wav(),
        }
    }
}

fn encode_wav_mono_16bit(sample_rate: u32, samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut out = Vec::with_capacity((44 + data_bytes) as usize);

    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");

    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // Byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // Block align
    out.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample

    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let v = (clamped * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Soft, cute vowel-like cat "mew~" pitch glide.
fn synth_meow_wav() -> Vec<u8> {
    let sr = 22050u32;
    let dur = 0.34f32;
    let n = (sr as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    let mut phase = 0.0f32;

    for i in 0..n {
        let t = i as f32 / sr as f32;
        let u = t / dur; // 0..1

        // Pitch contour: smooth rise "m-ee" then gentle fall "oo-w"
        let f0 = if u < 0.32 {
            let p = u / 0.32;
            540.0 + 260.0 * (p * std::f32::consts::FRAC_PI_2).sin()
        } else {
            let p = (u - 0.32) / 0.68;
            800.0 - 330.0 * (p * p * (3.0 - 2.0 * p))
        };
        let vibrato = 1.0 + 0.012 * (TAU * 7.5 * t).sin();
        phase += TAU * (f0 * vibrato) / sr as f32;

        // Smooth amplitude envelope
        let attack = (u / 0.12).min(1.0);
        let release = ((1.0 - u) / 0.30).min(1.0);
        let env = attack * attack * release;

        // Warm harmonic blend mimicking "ee" -> "oo" formant shift
        let h2_weight = 0.38 * (1.0 - 0.55 * u);
        let h3_weight = 0.16 * (1.0 - 0.80 * u);
        let sig = phase.sin()
            + h2_weight * (2.0 * phase).sin()
            + h3_weight * (3.0 * phase).sin();

        samples.push(sig * env * 0.24);
    }

    encode_wav_mono_16bit(sr, &samples)
}

/// Gentle low warm cat purr rumble.
fn synth_purr_wav() -> Vec<u8> {
    let sr = 22050u32;
    let dur = 0.42f32;
    let n = (sr as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);

    for i in 0..n {
        let t = i as f32 / sr as f32;
        let u = t / dur;
        let env = (u * std::f32::consts::PI).sin().max(0.0).powf(0.8);
        let pulse = 0.5 + 0.5 * (TAU * 25.0 * t).sin();
        let carrier = (TAU * 135.0 * t).sin() + 0.45 * (TAU * 270.0 * t).sin();
        samples.push(carrier * pulse * env * 0.14);
    }

    encode_wav_mono_16bit(sr, &samples)
}

/// Playful comic dizzy descending warble.
fn synth_dizzy_wav() -> Vec<u8> {
    let sr = 22050u32;
    let dur = 0.38f32;
    let n = (sr as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    let mut phase = 0.0f32;

    for i in 0..n {
        let t = i as f32 / sr as f32;
        let u = t / dur;
        let freq = 660.0 - 260.0 * u + 70.0 * (TAU * 14.0 * t).sin();
        phase += TAU * freq / sr as f32;
        let env = (u / 0.08).min(1.0) * ((1.0 - u) / 0.25).min(1.0);
        samples.push(phase.sin() * env * 0.16);
    }

    encode_wav_mono_16bit(sr, &samples)
}
