use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const SAMPLE_RATE: u32 = 22050;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfxId {
    Meow1,
    Meow2,
    Meow3,
    Meow4,
    Mew1,
    Mew2,
    Pat,
    Pats,
    Rub,
    Drop,
    Fall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopId {
    Purr = 0,
    Roll = 1,
    Sleep = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCategory {
    Meow = 0,
    Action = 1,
    PurrRoll = 2,
    Sleep = 3,
}

impl AudioCategory {
    pub fn from_index(i: usize) -> Self {
        match i {
            0 => AudioCategory::Meow,
            1 => AudioCategory::Action,
            2 => AudioCategory::PurrRoll,
            _ => AudioCategory::Sleep,
        }
    }
}

/// Complete procedural sound bank matching all interactive events of `cat-cursor-xi.vercel.app`.
pub struct SoundBank {
    pub meow1: Vec<f32>,
    pub meow2: Vec<f32>,
    pub meow3: Vec<f32>,
    pub meow4: Vec<f32>,
    pub mew1: Vec<f32>,
    pub mew2: Vec<f32>,
    pub pat: Vec<f32>,
    pub pats: Vec<f32>,
    pub rub: Vec<f32>,
    pub drop: Vec<f32>,
    pub fall: Vec<f32>,
    pub purr: Vec<f32>,
    pub roll: Vec<f32>,
    pub sleep: Vec<f32>,
}

impl SoundBank {
    pub fn generate() -> Self {
        Self {
            meow1: synth_meow(0.42, 540.0, 820.0, 470.0, 0.28),
            meow2: synth_meow(0.46, 510.0, 860.0, 430.0, 0.27),
            meow3: synth_meow(0.38, 590.0, 890.0, 520.0, 0.27),
            meow4: synth_meow(0.44, 490.0, 770.0, 410.0, 0.28),
            mew1: synth_meow(0.22, 660.0, 880.0, 620.0, 0.21),
            mew2: synth_meow(0.25, 620.0, 810.0, 560.0, 0.20),
            pat: synth_pat(false),
            pats: synth_pat(true),
            rub: synth_rub(),
            drop: synth_drop(),
            fall: synth_fall(),
            purr: synth_purr_loop(),
            roll: synth_roll_loop(),
            sleep: synth_sleep_loop(),
        }
    }

    pub fn sfx(&self, id: SfxId) -> &[f32] {
        match id {
            SfxId::Meow1 => &self.meow1,
            SfxId::Meow2 => &self.meow2,
            SfxId::Meow3 => &self.meow3,
            SfxId::Meow4 => &self.meow4,
            SfxId::Mew1 => &self.mew1,
            SfxId::Mew2 => &self.mew2,
            SfxId::Pat => &self.pat,
            SfxId::Pats => &self.pats,
            SfxId::Rub => &self.rub,
            SfxId::Drop => &self.drop,
            SfxId::Fall => &self.fall,
        }
    }

    pub fn loop_buf(&self, id: LoopId) -> &[f32] {
        match id {
            LoopId::Purr => &self.purr,
            LoopId::Roll => &self.roll,
            LoopId::Sleep => &self.sleep,
        }
    }

    #[cfg(test)]
    pub fn encode_wav_mono_16bit(samples: &[f32]) -> Vec<u8> {
        let data_bytes = (samples.len() * 2) as u32;
        let riff_size = 36 + data_bytes;
        let mut out = Vec::with_capacity((44 + data_bytes) as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_size.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
        out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for &s in samples {
            let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }
}

struct Voice {
    id: SfxId,
    pos: f32,
    rate: f32,
    gain: f32,
}

struct LoopVoice {
    active: bool,
    pos: f32,
    rate: f32,
    gain: f32,
    target_gain: f32,
    fade_speed: f32,
}

impl Default for LoopVoice {
    fn default() -> Self {
        Self {
            active: false,
            pos: 0.0,
            rate: 1.0,
            gain: 0.0,
            target_gain: 0.0,
            fade_speed: 3.0,
        }
    }
}

struct MixerState {
    volume: f32,
    enabled: bool,
    cat_vol: [f32; 4],
    cat_muted: [bool; 4],
    preview_loop: Option<(LoopId, f32, f32, f32)>,
    voices: Vec<Voice>,
    loops: [LoopVoice; 3],
    meow_idx: usize,
    rng: u32,
    start_instant: Instant,
    last_group_play: [f64; 6],
}

#[derive(Clone, Copy)]
enum SfxGroup {
    Meow = 0,
    Pat = 1,
    Pats = 2,
    Rub = 3,
    Drop = 4,
    Fall = 5,
}

impl SfxId {
    fn group(self) -> SfxGroup {
        match self {
            SfxId::Meow1 | SfxId::Meow2 | SfxId::Meow3 | SfxId::Meow4 | SfxId::Mew1 | SfxId::Mew2 => {
                SfxGroup::Meow
            }
            SfxId::Pat => SfxGroup::Pat,
            SfxId::Pats => SfxGroup::Pats,
            SfxId::Rub => SfxGroup::Rub,
            SfxId::Drop => SfxGroup::Drop,
            SfxId::Fall => SfxGroup::Fall,
        }
    }

    fn category(self) -> AudioCategory {
        match self {
            SfxId::Meow1 | SfxId::Meow2 | SfxId::Meow3 | SfxId::Meow4 | SfxId::Mew1 | SfxId::Mew2 => {
                AudioCategory::Meow
            }
            SfxId::Pat | SfxId::Pats | SfxId::Rub | SfxId::Drop | SfxId::Fall => {
                AudioCategory::Action
            }
        }
    }
}

impl LoopId {
    fn category(self) -> AudioCategory {
        match self {
            LoopId::Purr | LoopId::Roll => AudioCategory::PurrRoll,
            LoopId::Sleep => AudioCategory::Sleep,
        }
    }
}

impl MixerState {
    fn now_sec(&self) -> f64 {
        self.start_instant.elapsed().as_secs_f64()
    }

    fn allow_group(&mut self, group: SfxGroup, gap_sec: f64) -> bool {
        let now = self.now_sec();
        let slot = &mut self.last_group_play[group as usize];
        if now - *slot < gap_sec {
            return false;
        }
        *slot = now;
        true
    }

    fn next_rand(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.rng >> 8) as f32) / ((1u32 << 24) as f32)
    }

    fn cat_gain(&self, cat: AudioCategory) -> f32 {
        let i = cat as usize;
        if self.cat_muted[i] {
            0.0
        } else {
            self.cat_vol[i]
        }
    }

    fn mix_into(&mut self, bank: &SoundBank, out: &mut [i16]) {
        if !self.enabled {
            out.fill(0);
            self.voices.clear();
            self.preview_loop = None;
            for lp in &mut self.loops {
                lp.gain = 0.0;
                lp.target_gain = 0.0;
                lp.active = false;
            }
            return;
        }

        let dt = 1.0 / SAMPLE_RATE as f32;
        for sample_slot in out.iter_mut() {
            let mut acc = 0.0f32;

            // One-shot voices
            let mut i = 0;
            while i < self.voices.len() {
                let id = self.voices[i].id;
                let cg = self.cat_gain(id.category());
                let v = &mut self.voices[i];
                let buf = bank.sfx(v.id);
                let idx = v.pos as usize;
                if idx + 1 >= buf.len() {
                    self.voices.swap_remove(i);
                    continue;
                }
                let f = v.pos - idx as f32;
                acc += (buf[idx] + (buf[idx + 1] - buf[idx]) * f) * v.gain * cg;
                v.pos += v.rate;
                i += 1;
            }

            // Short preview burst for looping categories (PurrRoll / Sleep)
            if let Some((lid, mut pos, rate, mut rem)) = self.preview_loop {
                let cg = self.cat_gain(lid.category());
                let buf = bank.loop_buf(lid);
                let len = buf.len() as f32;
                let idx = (pos as usize) % buf.len();
                let nxt = (idx + 1) % buf.len();
                let f = pos - pos.floor();
                let env = (rem / 0.12).min(1.0);
                acc += (buf[idx] + (buf[nxt] - buf[idx]) * f) * env * cg;
                pos = (pos + rate) % len;
                rem -= dt;
                self.preview_loop = if rem > 0.0 {
                    Some((lid, pos, rate, rem))
                } else {
                    None
                };
            }

            // Looping ambient voices (purr, roll, sleep)
            for li in 0..self.loops.len() {
                let lid = match li {
                    0 => LoopId::Purr,
                    1 => LoopId::Roll,
                    _ => LoopId::Sleep,
                };
                let cg = self.cat_gain(lid.category());
                let lp = &mut self.loops[li];
                if !lp.active && lp.gain < 1e-4 {
                    continue;
                }
                let step = lp.fade_speed * dt;
                if lp.gain < lp.target_gain {
                    lp.gain = (lp.gain + step).min(lp.target_gain);
                } else if lp.gain > lp.target_gain {
                    lp.gain = (lp.gain - step).max(lp.target_gain);
                }
                if lp.gain <= 1e-4 && lp.target_gain <= 0.0 {
                    lp.active = false;
                    lp.gain = 0.0;
                    continue;
                }
                let buf = bank.loop_buf(lid);
                let len = buf.len() as f32;
                let idx = (lp.pos as usize) % buf.len();
                let nxt = (idx + 1) % buf.len();
                let f = lp.pos - lp.pos.floor();
                acc += (buf[idx] + (buf[nxt] - buf[idx]) * f) * lp.gain * cg;
                lp.pos = (lp.pos + lp.rate) % len;
            }

            // Soft limiter
            *sample_slot = output_sample(acc, self.volume);
        }
    }
}

/// Polyphonic non-blocking sound engine backed by Win32 `waveOut` (zero external crates).
pub struct AudioEngine {
    state: Arc<Mutex<MixerState>>,
    stop_flag: Arc<AtomicBool>,
    #[cfg(windows)]
    _thread: Option<std::thread::JoinHandle<()>>,
}

impl AudioEngine {
    pub fn new(enabled: bool) -> Self {
        let bank = Arc::new(SoundBank::generate());
        let state = Arc::new(Mutex::new(MixerState {
            volume: 1.0,
            enabled,
            cat_vol: [1.0; 4],
            cat_muted: [false; 4],
            preview_loop: None,
            voices: Vec::with_capacity(12),
            loops: Default::default(),
            meow_idx: 0,
            rng: 0x1234_5678,
            start_instant: Instant::now(),
            last_group_play: [-9.0; 6],
        }));
        let stop_flag = Arc::new(AtomicBool::new(false));

        #[cfg(windows)]
        let thread = {
            let st_clone = Arc::clone(&state);
            let bank_clone = Arc::clone(&bank);
            let stop_clone = Arc::clone(&stop_flag);
            std::thread::Builder::new()
                .name("cat-audio".into())
                .spawn(move || win_audio_thread(st_clone, bank_clone, stop_clone))
                .ok()
        };

        Self {
            state,
            stop_flag,
            #[cfg(windows)]
            _thread: thread,
        }
    }

    pub fn set_volume(&self, percent: u8) {
        if let Ok(mut st) = self.state.lock() {
            st.volume = percent.min(100) as f32 / 100.0;
        }
    }

    pub fn set_category(&self, cat: AudioCategory, percent: u8, muted: bool) {
        if let Ok(mut st) = self.state.lock() {
            let i = cat as usize;
            st.cat_vol[i] = percent.min(100) as f32 / 100.0;
            st.cat_muted[i] = muted;
        }
    }

    pub fn preview_category(&self, cat: AudioCategory, coat_rate: f32) {
        match cat {
            AudioCategory::Meow => self.play_meow(1.0, coat_rate),
            AudioCategory::Action => self.play_pat(true),
            AudioCategory::PurrRoll => {
                if let Ok(mut st) = self.state.lock() {
                    if st.enabled {
                        st.preview_loop = Some((LoopId::Purr, 0.0, coat_rate.clamp(0.6, 1.5), 0.85));
                    }
                }
            }
            AudioCategory::Sleep => {
                if let Ok(mut st) = self.state.lock() {
                    if st.enabled {
                        st.preview_loop = Some((LoopId::Sleep, 0.0, coat_rate.clamp(0.6, 1.5), 1.0));
                    }
                }
            }
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        if let Ok(mut st) = self.state.lock() {
            st.enabled = enabled;
            if !enabled {
                st.voices.clear();
                for lp in &mut st.loops {
                    lp.target_gain = 0.0;
                    lp.fade_speed = 20.0;
                }
            }
        }
    }

    pub fn play_meow(&self, loud: f32, coat_rate: f32) {
        if let Ok(mut st) = self.state.lock() {
            if !st.enabled {
                return;
            }
            let gap = if loud > 0.5 { 0.70 } else { 0.35 };
            if !st.allow_group(SfxGroup::Meow, gap) {
                return;
            }
            let r = st.next_rand();
            let id = if loud > 0.5 {
                let louds = [SfxId::Meow1, SfxId::Meow2, SfxId::Meow3, SfxId::Meow4];
                st.meow_idx = (st.meow_idx + 1 + (r * 2.0) as usize) % louds.len();
                louds[st.meow_idx]
            } else if r > 0.5 {
                SfxId::Mew1
            } else {
                SfxId::Mew2
            };
            let vary = 1.0 + (st.next_rand() - 0.5) * 0.1;
            if st.voices.len() < 12 {
                st.voices.push(Voice {
                    id,
                    pos: 0.0,
                    rate: (coat_rate * vary).clamp(0.6, 1.5),
                    gain: 0.95,
                });
            }
        }
    }

    pub fn play_pat(&self, both: bool) {
        if let Ok(mut st) = self.state.lock() {
            if !st.enabled {
                return;
            }
            let group = if both { SfxGroup::Pats } else { SfxGroup::Pat };
            if !st.allow_group(group, 0.04) {
                return;
            }
            let vary = 1.0 + (st.next_rand() - 0.5) * 0.16;
            if st.voices.len() < 12 {
                st.voices.push(Voice {
                    id: if both { SfxId::Pats } else { SfxId::Pat },
                    pos: 0.0,
                    rate: vary,
                    gain: 0.9,
                });
            }
        }
    }

    pub fn play_one_shot(&self, id: SfxId, rate: f32, vary: f32) {
        if let Ok(mut st) = self.state.lock() {
            if !st.enabled {
                return;
            }
            if !st.allow_group(id.group(), 0.04) {
                return;
            }
            let r = 1.0 + (st.next_rand() - 0.5) * vary;
            if st.voices.len() < 12 {
                st.voices.push(Voice {
                    id,
                    pos: 0.0,
                    rate: (rate * r).clamp(0.6, 1.6),
                    gain: 0.9,
                });
            }
        }
    }

    pub fn stop_sfx(&self, id: SfxId) {
        if let Ok(mut st) = self.state.lock() {
            st.voices.retain(|v| v.id != id);
        }
    }

    #[cfg(test)]
    pub fn active_voice_count(&self) -> usize {
        self.state.lock().map_or(0, |st| st.voices.len())
    }

    pub fn set_loop(&self, id: LoopId, on: bool, rate: f32, fade_in: f32, fade_out: f32) {
        if let Ok(mut st) = self.state.lock() {
            let enabled = st.enabled;
            let lp = &mut st.loops[id as usize];
            lp.rate = rate.clamp(0.6, 1.5);
            if on && enabled {
                if !lp.active && lp.gain < 1e-4 {
                    lp.pos = 0.0;
                }
                lp.active = true;
                lp.target_gain = 1.0;
                lp.fade_speed = 1.0 / fade_in.max(0.05);
            } else {
                lp.target_gain = 0.0;
                lp.fade_speed = 1.0 / fade_out.max(0.05);
            }
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        #[cfg(windows)]
        if let Some(handle) = self._thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(windows)]
fn win_audio_thread(
    state: Arc<Mutex<MixerState>>,
    bank: Arc<SoundBank>,
    stop_flag: Arc<AtomicBool>,
) {
    use std::mem::{size_of, zeroed};
    use std::time::Duration;
    use windows::Win32::Media::Audio::{
        waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader,
        waveOutWrite, CALLBACK_NULL, HWAVEOUT, WAVEFORMATEX, WAVEHDR, WAVE_FORMAT_PCM,
        WAVE_MAPPER, WHDR_DONE,
    };

    const CHUNK_SAMPLES: usize = 512; // ~23 ms latency
    const NUM_BUFS: usize = 3;

    let wf = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };

    let sleep_interruptible = |ms: u64| {
        let mut rem = ms;
        while rem > 0 && !stop_flag.load(Ordering::SeqCst) {
            let slice = rem.min(20);
            std::thread::sleep(Duration::from_millis(slice));
            rem -= slice;
        }
    };

    // Outer loop transparently recovers from missing/unplugged/switched audio devices
    while !stop_flag.load(Ordering::SeqCst) {
        unsafe {
            let mut hwo = HWAVEOUT::default();
            if waveOutOpen(Some(&mut hwo), WAVE_MAPPER, &wf, 0, 0, CALLBACK_NULL) != 0 {
                sleep_interruptible(800);
                continue;
            }

            let mut bufs: Vec<Vec<i16>> = (0..NUM_BUFS).map(|_| vec![0i16; CHUNK_SAMPLES]).collect();
            let mut hdrs: Vec<WAVEHDR> = (0..NUM_BUFS).map(|_| zeroed()).collect();
            let mut write_failed = false;

            for i in 0..NUM_BUFS {
                hdrs[i].lpData = windows::core::PSTR(bufs[i].as_mut_ptr() as *mut u8);
                hdrs[i].dwBufferLength = (CHUNK_SAMPLES * 2) as u32;
                if waveOutPrepareHeader(hwo, &mut hdrs[i], size_of::<WAVEHDR>() as u32) != 0
                    || waveOutWrite(hwo, &mut hdrs[i], size_of::<WAVEHDR>() as u32) != 0
                {
                    write_failed = true;
                    break;
                }
            }

            let mut last_progress = Instant::now();
            while !write_failed && !stop_flag.load(Ordering::SeqCst) {
                let mut progressed = false;
                for i in 0..NUM_BUFS {
                    if stop_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    if (hdrs[i].dwFlags & WHDR_DONE) != 0 {
                        progressed = true;
                        if let Ok(mut st) = state.lock() {
                            st.mix_into(&bank, &mut bufs[i]);
                        }
                        if waveOutWrite(hwo, &mut hdrs[i], size_of::<WAVEHDR>() as u32) != 0 {
                            write_failed = true;
                            break;
                        }
                    }
                }
                if progressed {
                    last_progress = Instant::now();
                } else if last_progress.elapsed() > Duration::from_millis(500) {
                    // Device disconnected / audio service stalled — reopen cleanly
                    write_failed = true;
                    break;
                }
                if !write_failed && !stop_flag.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(8));
                }
            }

            let _ = waveOutReset(hwo);
            for hdr in &mut hdrs {
                let _ = waveOutUnprepareHeader(hwo, hdr, size_of::<WAVEHDR>() as u32);
            }
            let _ = waveOutClose(hwo);

            if write_failed && !stop_flag.load(Ordering::SeqCst) {
                sleep_interruptible(500);
            }
        }
    }
}

// =============================================================================
// Procedural Feline Sound Synthesis (Original Clean-Room DSP)
// =============================================================================

fn noise_hash(i: usize) -> f32 {
    let mut x = (i as u32).wrapping_mul(747796405).wrapping_add(2891336453);
    x = ((x >> ((x >> 28).wrapping_add(4))) ^ x).wrapping_mul(277803737);
    x ^= x >> 22;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// Multi-formant feline meow / mew vocalization with vowel glide ("m-ee-aa-oo-w").
fn synth_meow(dur: f32, f_start: f32, f_peak: f32, f_end: f32, amp: f32) -> Vec<f32> {
    let sr = SAMPLE_RATE as f32;
    let n = (sr * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut f1_y1 = 0.0f32;
    let mut f1_y2 = 0.0f32;
    let mut f2_y1 = 0.0f32;
    let mut f2_y2 = 0.0f32;

    for i in 0..n {
        let t = i as f32 / sr;
        let u = t / dur;
        let f0 = if u < 0.28 {
            let p = u / 0.28;
            f_start + (f_peak - f_start) * (p * FRAC_PI_2).sin()
        } else {
            let p = (u - 0.28) / 0.72;
            f_peak + (f_end - f_peak) * (p * p * (3.0 - 2.0 * p))
        };
        let vib = 1.0 + 0.015 * (TAU * 6.8 * t).sin();
        phase += TAU * (f0 * vib) / sr;

        // Glottal pulse + slight breathiness
        let glottal = (phase.sin()
            + 0.55 * (2.0 * phase).sin()
            + 0.30 * (3.0 * phase).sin()
            + 0.16 * (4.0 * phase).sin()
            + 0.08 * (5.0 * phase).sin())
            + 0.05 * noise_hash(i) * (1.0 - u);

        // Two sweeping vocal-tract formant resonators ("ee" -> "aa" -> "oo")
        let fc1 = 920.0 + 380.0 * (u * PI).sin() - 320.0 * u;
        let fc2 = 2250.0 - 1050.0 * u;

        let biquad_bp = |x: f32, fc: f32, r: f32, y1: &mut f32, y2: &mut f32| -> f32 {
            let w = TAU * fc / sr;
            let y = (1.0 - r) * x + 2.0 * r * w.cos() * *y1 - r * r * *y2;
            *y2 = *y1;
            *y1 = y;
            y
        };

        let form1 = biquad_bp(glottal, fc1, 0.94, &mut f1_y1, &mut f1_y2);
        let form2 = biquad_bp(glottal, fc2, 0.92, &mut f2_y1, &mut f2_y2);

        let attack = (u / 0.10).min(1.0);
        let release = ((1.0 - u) / 0.28).min(1.0);
        let env = attack * attack * release;

        out.push((form1 * 0.72 + form2 * 0.42 + glottal * 0.18) * env * amp);
    }
    out
}

/// Crisp, tactile soft paw tap (`pat` / `pats`) matching the video clicks.
fn synth_pat(double: bool) -> Vec<f32> {
    let sr = SAMPLE_RATE as f32;
    let dur = if double { 0.13 } else { 0.095 };
    let n = (sr * dur) as usize;
    let mut out = vec![0.0f32; n];

    let add_hit = |buf: &mut [f32], offset_s: f32, pitch_k: f32, gain: f32| {
        let start = (offset_s * sr) as usize;
        let hit_n = ((0.085 * sr) as usize).min(buf.len().saturating_sub(start));
        let mut ph = 0.0f32;
        for i in 0..hit_n {
            let t = i as f32 / sr;
            let f = (195.0 + 340.0 * (-t * 62.0).exp()) * pitch_k;
            ph += TAU * f / sr;
            let thump = ph.sin() * (-t * 48.0).exp();
            let click = noise_hash(i + start) * (-t * 170.0).exp() * 0.26;
            let env = (t / 0.002).min(1.0);
            buf[start + i] += (thump * 0.85 + click) * env * gain;
        }
    };

    if double {
        add_hit(&mut out, 0.0, 0.92, 0.42);
        add_hit(&mut out, 0.022, 1.08, 0.38);
    } else {
        add_hit(&mut out, 0.0, 1.0, 0.44);
    }
    out
}

/// Soft plush grab sound (`rub`).
fn synth_rub() -> Vec<f32> {
    let sr = SAMPLE_RATE as f32;
    let n = (sr * 0.12) as usize;
    let mut out = Vec::with_capacity(n);
    let mut lp = 0.0f32;
    for i in 0..n {
        let u = i as f32 / n as f32;
        let env = (u * PI).sin().powf(1.2);
        let raw = noise_hash(i + 77) * 0.35 + (TAU * (240.0 + 90.0 * u) * i as f32 / sr).sin() * 0.25;
        lp += (raw - lp) * 0.22;
        out.push(lp * env * 0.35);
    }
    out
}

/// Soft release pop (`drop`).
fn synth_drop() -> Vec<f32> {
    let sr = SAMPLE_RATE as f32;
    let n = (sr * 0.10) as usize;
    let mut out = Vec::with_capacity(n);
    let mut ph = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr;
        let f = 220.0 + 210.0 * (-t * 36.0).exp();
        ph += TAU * f / sr;
        let env = (t / 0.004).min(1.0) * (-t * 34.0).exp();
        out.push(ph.sin() * env * 0.32);
    }
    out
}

/// Playful spin-and-tumble sound (`fall`) synced to SpinFall's 3.6s timeline
/// (3 spins 0.18..1.44s -> stagger -> floor topple hit at q=0.57 = 2.05s -> bounce at 2.20s).
fn synth_fall() -> Vec<f32> {
    let sr = SAMPLE_RATE as f32;
    let dur = 2.48f32;
    let n = (sr * dur) as usize;
    let mut out = vec![0.0f32; n];
    let mut ph = 0.0f32;
    let mut thud_ph = 0.0f32;
    let mut bounce_ph = 0.0f32;

    for (i, sample) in out.iter_mut().enumerate() {
        let t = i as f32 / sr;
        // 0.10..1.98s: dizzy warble sweep across spins and stagger
        if (0.10..1.98).contains(&t) {
            let u = (t - 0.10) / 1.88;
            let f = 600.0 - 250.0 * u + 72.0 * (TAU * 9.5 * t).sin() * (1.0 - 0.45 * u);
            ph += TAU * f / sr;
            let env = (u / 0.08).min(1.0) * ((1.0 - u) / 0.18).min(1.0);
            *sample += ph.sin() * env * 0.14;
        }
        // ~2.03s (q=0.57 floor hit): integrated-phase plump tumble thud
        if (2.03..2.36).contains(&t) {
            let lt = t - 2.03;
            let tf = 138.0 * (-lt * 15.0).exp() + 56.0;
            thud_ph += TAU * tf / sr;
            let attack = (lt / 0.004).min(1.0);
            let thud = thud_ph.sin() * (-lt * 16.0).exp() * attack;
            let fluff = noise_hash(i + 3100) * (-lt * 45.0).exp() * 0.08;
            *sample += thud * 0.34 + fluff;
        }
        // ~2.20s (q=0.61 soft settle bounce)
        if (2.20..2.44).contains(&t) {
            let lt = t - 2.20;
            let tf = 105.0 * (-lt * 18.0).exp() + 62.0;
            bounce_ph += TAU * tf / sr;
            let attack = (lt / 0.005).min(1.0);
            *sample += bounce_ph.sin() * (-lt * 22.0).exp() * attack * 0.14;
        }
    }
    out
}

/// Fold an `n + xfade` generated signal into an exact `n`-sample click-free seamless loop.
fn fold_seamless_loop(buf: &mut Vec<f32>, n: usize) {
    let k = buf.len().saturating_sub(n).min(n / 4);
    for i in 0..k {
        let u = i as f32 / k as f32;
        let w = 0.5 - 0.5 * (u * PI).cos();
        buf[i] = buf[i] * w + buf[n + i] * (1.0 - w);
    }
    buf.truncate(n);
}

/// Seamless warm 26 Hz feline purr loop (2.0s exact integer harmonic cycle).
fn synth_purr_loop() -> Vec<f32> {
    let sr = SAMPLE_RATE as f32;
    let dur = 2.0f32;
    let n = (sr * dur) as usize;
    let xfade = 512usize;
    let mut out = Vec::with_capacity(n + xfade);
    let mut lp = 0.0f32;
    for i in 0..(n + xfade) {
        let t = i as f32 / sr;
        let breath = 0.62 + 0.38 * (TAU * 0.5 * t).sin();
        let trill = 0.5 + 0.5 * (TAU * 26.0 * t).sin();
        let tone = (TAU * 52.0 * t).sin() * 0.55
            + (TAU * 104.0 * t).sin() * 0.35
            + (TAU * 156.0 * t).sin() * 0.18
            + noise_hash(i + 500) * 0.12;
        lp += (tone - lp) * 0.18;
        out.push(lp * (0.25 + 0.75 * trill) * breath * 0.32);
    }
    fold_seamless_loop(&mut out, n);
    out
}

/// Soft seamless tumbling whoosh loop for Scroll/Roll (0.48s exact integer harmonic cycle).
fn synth_roll_loop() -> Vec<f32> {
    let sr = SAMPLE_RATE as f32;
    let dur = 0.48f32;
    let n = (sr * dur) as usize;
    let xfade = 384usize;
    let mut out = Vec::with_capacity(n + xfade);
    let mut lp = 0.0f32;
    // 125.0 Hz * 0.48s = 60 exact cycles -> phase-continuous across loop wrap
    for i in 0..(n + xfade) {
        let t = i as f32 / sr;
        let swell = 0.45 + 0.55 * (TAU * (1.0 / dur) * t).sin().abs();
        let raw = noise_hash(i + 1200) * 0.55 + (TAU * 125.0 * t).sin() * 0.25;
        lp += (raw - lp) * 0.14;
        out.push(lp * swell * 0.22);
    }
    fold_seamless_loop(&mut out, n);
    out
}

/// Ultra-gentle sleeping breathing purr loop (3.6s matching Sleep clip duration, integer harmonics).
fn synth_sleep_loop() -> Vec<f32> {
    let sr = SAMPLE_RATE as f32;
    let dur = 3.6f32;
    let n = (sr * dur) as usize;
    let xfade = 512usize;
    let mut out = Vec::with_capacity(n + xfade);
    let mut lp = 0.0f32;
    // 22.5 Hz * 3.6s = 81 cycles, 67.5 Hz * 3.6s = 243 cycles
    for i in 0..(n + xfade) {
        let t = i as f32 / sr;
        let inhale = (0.5 - 0.5 * (TAU * t / dur).cos()).powf(1.4);
        let trill = 0.5 + 0.5 * (TAU * 22.5 * t).sin();
        let raw = (TAU * 67.5 * t).sin() * 0.45 + noise_hash(i + 2500) * 0.14;
        lp += (raw - lp) * 0.10;
        out.push(lp * (0.4 + 0.6 * trill) * inhale * 0.16);
    }
    fold_seamless_loop(&mut out, n);
    out
}

fn output_sample(acc: f32, volume: f32) -> i16 {
    let limited = (acc * 1.15).tanh();
    (limited.clamp(-1.0, 1.0) * volume * 32767.0) as i16
}

#[test]
fn volume_is_post_limiter_and_does_not_change_unity() {
    for i in -100..=100 {
        let x = i as f32 / 10.;
        let old = ((x * 1.15).tanh().clamp(-1.,1.) * 32767.0) as i16;
        assert_eq!(output_sample(x,1.),old);
        assert_eq!(output_sample(x,0.),0);
        assert_eq!(output_sample(x,0.5),old/2);
    }
}

#[test]
fn per_category_volume_and_mute_isolate_channels() {
    let bank = SoundBank::generate();
    let mut mixer = MixerState {
        volume: 1.0,
        enabled: true,
        cat_vol: [1.0, 0.5, 1.0, 0.35],
        cat_muted: [true, false, false, true],
        preview_loop: None,
        voices: vec![Voice {
            id: SfxId::Meow1,
            pos: 0.0,
            rate: 1.0,
            gain: 0.95,
        }],
        loops: Default::default(),
        meow_idx: 0,
        rng: 1,
        start_instant: Instant::now(),
        last_group_play: [-9.0; 6],
    };
    let mut buf = vec![0i16; 512];
    mixer.mix_into(&bank, &mut buf);
    assert!(buf.iter().all(|&s| s == 0), "muted Meow channel must produce silence");

    // Unmuted Action channel still produces non-zero audio.
    mixer.voices.push(Voice {
        id: SfxId::Pat,
        pos: 0.0,
        rate: 1.0,
        gain: 0.9,
    });
    mixer.mix_into(&bank, &mut buf);
    assert!(buf.iter().any(|&s| s != 0), "active Action channel must render audio");
}
