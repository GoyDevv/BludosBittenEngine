#![deny(warnings)]

pub mod runtime;
pub use runtime::AudioEngine;

use bbe_core::Vec3;
use hound::{SampleFormat, WavReader};
use lewton::inside_ogg::OggStreamReader;
use rtrb::{Consumer, Producer, RingBuffer};
use std::f32::consts::{FRAC_PI_4, TAU};
use std::fmt;
use std::io::{BufReader, Cursor, Read, Seek};
use std::sync::Arc;

const MAX_WAV_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_ACTIVE_VOICES: usize = 32;
pub const DEFAULT_SPEED_OF_SOUND: f32 = 343.0;

#[inline]
fn sanitize_gain(g: f32) -> f32 {
    if g.is_finite() {
        g.clamp(0.0, 4.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_pitch(p: f32) -> f32 {
    if p.is_finite() {
        p.clamp(0.125, 8.0)
    } else {
        1.0
    }
}

#[inline]
fn sanitize_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[derive(Debug)]
pub enum AudioError {
    InvalidWav(String),
    InvalidOgg(String),
    UnsupportedFormat(String),
    QueueFull,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWav(msg) => write!(f, "invalid WAV audio: {msg}"),
            Self::InvalidOgg(msg) => write!(f, "invalid OGG Vorbis audio: {msg}"),
            Self::UnsupportedFormat(msg) => write!(f, "unsupported audio format: {msg}"),
            Self::QueueFull => write!(f, "audio command queue is full"),
        }
    }
}

impl std::error::Error for AudioError {}

#[derive(Debug, Clone)]
pub struct AudioClip {
    samples: Vec<f32>,
    sample_rate: u32,
    channels: u16,
}

impl AudioClip {
    pub fn from_pcm_f32(
        samples: Vec<f32>,
        sample_rate: u32,
        channels: u16,
    ) -> Result<Self, AudioError> {
        if sample_rate == 0 {
            return Err(AudioError::UnsupportedFormat(
                "sample rate must be > 0".to_string(),
            ));
        }
        if channels == 0 || channels > 2 {
            return Err(AudioError::UnsupportedFormat(format!(
                "only mono and stereo clips are supported, got {channels} channels"
            )));
        }
        if samples.len() % channels as usize != 0 {
            return Err(AudioError::UnsupportedFormat(
                "sample buffer length is not a multiple of channel count".to_string(),
            ));
        }
        Ok(Self {
            samples,
            sample_rate,
            channels,
        })
    }

    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    #[inline]
    pub fn frame_count(&self) -> usize {
        self.samples.len() >> (self.channels as usize - 1)
    }

    pub fn duration_seconds(&self) -> f32 {
        self.frame_count() as f32 / self.sample_rate as f32
    }

    #[inline]
    fn sample_stereo_linear(&self, frame_pos: f64, looping: bool) -> (f32, f32) {
        let frames = self.frame_count();
        if frames == 0 {
            return (0.0, 0.0);
        }
        let mut pos = if frame_pos.is_finite() {
            frame_pos.max(0.0)
        } else {
            0.0
        };
        let frames_f64 = frames as f64;
        if looping && pos >= frames_f64 {
            pos %= frames_f64;
        }
        let base = pos.floor();
        let idx0 = (base as usize).min(frames - 1);
        let idx1 = if looping {
            let next = idx0 + 1;
            if next == frames { 0 } else { next }
        } else {
            (idx0 + 1).min(frames - 1)
        };
        let frac = (pos - base).clamp(0.0, 1.0) as f32;
        if self.channels == 1 {
            let s0 = self.samples[idx0];
            let s1 = self.samples[idx1];
            let s = s0 + (s1 - s0) * frac;
            (s, s)
        } else {
            let i0 = idx0 * 2;
            let i1 = idx1 * 2;
            let l0 = self.samples[i0];
            let r0 = self.samples[i0 + 1];
            let l1 = self.samples[i1];
            let r1 = self.samples[i1 + 1];
            (l0 + (l1 - l0) * frac, r0 + (r1 - r0) * frac)
        }
    }
}

pub fn load_wav_bytes(bytes: &[u8]) -> Result<AudioClip, AudioError> {
    load_wav_reader(Cursor::new(bytes))
}

pub fn load_wav_reader<R: Read>(reader: R) -> Result<AudioClip, AudioError> {
    let limited = BufReader::new(reader.take(MAX_WAV_BYTES));
    let mut wav = WavReader::new(limited).map_err(|e| AudioError::InvalidWav(e.to_string()))?;
    let spec = wav.spec();
    let bytes_per_sample = (u64::from(spec.bits_per_sample).saturating_add(7) / 8).max(1);
    let declared_bytes = u64::from(wav.len()).saturating_mul(bytes_per_sample);
    if declared_bytes > MAX_WAV_BYTES {
        return Err(AudioError::InvalidWav(format!(
            "WAV payload exceeds maximum allowed size of {} bytes",
            MAX_WAV_BYTES
        )));
    }
    let samples: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (SampleFormat::Float, 32) => wav
            .samples::<f32>()
            .collect::<Result<Vec<f32>, _>>()
            .map_err(|e| AudioError::InvalidWav(e.to_string()))?,
        (SampleFormat::Int, 8) => wav
            .samples::<i8>()
            .map(|res| res.map(|s| s as f32 / 128.0))
            .collect::<Result<Vec<f32>, _>>()
            .map_err(|e| AudioError::InvalidWav(e.to_string()))?,
        (SampleFormat::Int, 16) => wav
            .samples::<i16>()
            .map(|res| res.map(|s| s as f32 / 32768.0))
            .collect::<Result<Vec<f32>, _>>()
            .map_err(|e| AudioError::InvalidWav(e.to_string()))?,
        (SampleFormat::Int, 24) => wav
            .samples::<i32>()
            .map(|res| res.map(|s| s as f32 / 8_388_608.0))
            .collect::<Result<Vec<f32>, _>>()
            .map_err(|e| AudioError::InvalidWav(e.to_string()))?,
        (SampleFormat::Int, 32) => wav
            .samples::<i32>()
            .map(|res| res.map(|s| s as f32 / 2_147_483_648.0))
            .collect::<Result<Vec<f32>, _>>()
            .map_err(|e| AudioError::InvalidWav(e.to_string()))?,
        (fmt, bits) => {
            return Err(AudioError::UnsupportedFormat(format!(
                "unsupported WAV format {:?} {}-bit",
                fmt, bits
            )));
        }
    };
    AudioClip::from_pcm_f32(samples, spec.sample_rate, spec.channels)
}

pub fn load_ogg_bytes(bytes: &[u8]) -> Result<AudioClip, AudioError> {
    load_ogg_reader(Cursor::new(bytes))
}

pub fn load_ogg_reader<R: Read + Seek>(reader: R) -> Result<AudioClip, AudioError> {
    let mut ogg =
        OggStreamReader::new(reader).map_err(|e| AudioError::InvalidOgg(e.to_string()))?;
    let sample_rate = ogg.ident_hdr.audio_sample_rate;
    let channels = ogg.ident_hdr.audio_channels as u16;
    let mut samples = Vec::new();
    while let Some(packet) = ogg
        .read_dec_packet_itl()
        .map_err(|e| AudioError::InvalidOgg(e.to_string()))?
    {
        samples.reserve(packet.len());
        for s in packet {
            samples.push(s as f32 / 32768.0);
        }
    }
    AudioClip::from_pcm_f32(samples, sample_rate, channels)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AudioBus {
    #[default]
    Sfx,
    Music,
    Ambient,
    Voice,
}

impl AudioBus {
    pub const COUNT: usize = 4;

    #[inline]
    pub const fn index(self) -> usize {
        match self {
            Self::Sfx => 0,
            Self::Music => 1,
            Self::Ambient => 2,
            Self::Voice => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RolloffMode {
    #[default]
    Inverse,
    Linear,
    Logarithmic,
}

impl RolloffMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Logarithmic,
            1 => Self::Linear,
            _ => Self::Inverse,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioListener {
    pub position: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub velocity: Vec3,
}

impl Default for AudioListener {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            forward: Vec3::NEG_Z,
            up: Vec3::Y,
            velocity: Vec3::ZERO,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialParams {
    pub position: Vec3,
    pub velocity: Vec3,
    pub ref_distance: f32,
    pub max_distance: f32,
    pub rolloff: f32,
    pub rolloff_mode: RolloffMode,
    pub spatial_blend: f32,
    pub occlusion: f32,
}

impl SpatialParams {
    pub fn new(position: Vec3) -> Self {
        Self {
            position,
            velocity: Vec3::ZERO,
            ref_distance: 1.0,
            max_distance: 50.0,
            rolloff: 1.0,
            rolloff_mode: RolloffMode::Inverse,
            spatial_blend: 1.0,
            occlusion: 0.0,
        }
    }

    pub fn with_velocity(mut self, velocity: Vec3) -> Self {
        self.velocity = velocity;
        self
    }

    pub fn with_rolloff_mode(mut self, mode: RolloffMode) -> Self {
        self.rolloff_mode = mode;
        self
    }

    pub fn with_spatial_blend(mut self, blend: f32) -> Self {
        self.spatial_blend = sanitize_unit(blend);
        self
    }

    pub fn with_occlusion(mut self, occlusion: f32) -> Self {
        self.occlusion = sanitize_unit(occlusion);
        self
    }
}

pub fn compute_spatial_gains(listener: &AudioListener, source: &SpatialParams) -> (f32, f32) {
    let blend = sanitize_unit(source.spatial_blend);
    if blend <= 1e-5 {
        return (1.0, 1.0);
    }

    let offset = source.position - listener.position;
    let distance = offset.length();
    let ref_dist = source.ref_distance.max(0.001);
    let max_dist = source.max_distance.max(ref_dist);
    let rolloff = source.rolloff.max(0.0);

    let attenuation = if distance >= max_dist {
        0.0
    } else {
        let clamped_dist = distance.max(ref_dist);
        match source.rolloff_mode {
            RolloffMode::Inverse => ref_dist / (ref_dist + rolloff * (clamped_dist - ref_dist)),
            RolloffMode::Linear => {
                let span = (max_dist - ref_dist).max(1e-4);
                (1.0 - rolloff * ((clamped_dist - ref_dist) / span)).clamp(0.0, 1.0)
            }
            RolloffMode::Logarithmic => {
                let ratio = (clamped_dist / ref_dist).max(1.0);
                (1.0 / (1.0 + rolloff * ratio.ln())).clamp(0.0, 1.0)
            }
        }
    };

    let occlusion = sanitize_unit(source.occlusion);
    let occlusion_gain = 1.0 - 0.55 * occlusion;
    let effective_atten = attenuation * occlusion_gain;

    let forward = listener.forward.try_normalize().unwrap_or(Vec3::NEG_Z);
    let up = listener.up.try_normalize().unwrap_or(Vec3::Y);
    let right = forward.cross(up).try_normalize().unwrap_or(Vec3::X);

    let pan = if distance > 1e-5 {
        (offset / distance).dot(right).clamp(-1.0, 1.0)
    } else {
        0.0
    };

    let angle = (pan + 1.0) * FRAC_PI_4;
    let spatial_l = angle.cos() * effective_atten;
    let spatial_r = angle.sin() * effective_atten;

    let left_gain = 1.0 + (spatial_l - 1.0) * blend;
    let right_gain = 1.0 + (spatial_r - 1.0) * blend;
    (left_gain, right_gain)
}

pub fn compute_doppler_pitch(
    listener: &AudioListener,
    source: &SpatialParams,
    speed_of_sound: f32,
    doppler_factor: f32,
) -> f32 {
    if !doppler_factor.is_finite() || doppler_factor <= 0.0 || !speed_of_sound.is_finite() {
        return 1.0;
    }
    let blend = sanitize_unit(source.spatial_blend);
    if blend <= 1e-5 {
        return 1.0;
    }
    let offset = source.position - listener.position;
    let dist = offset.length();
    if dist <= 1e-5 {
        return 1.0;
    }
    let dir = offset / dist;
    let c = speed_of_sound.max(10.0);
    let max_v = c * 0.45;
    let v_listener = listener.velocity.dot(dir).clamp(-max_v, max_v);
    let v_source = source.velocity.dot(dir).clamp(-max_v, max_v);
    let raw = (c + v_listener * doppler_factor) / (c + v_source * doppler_factor).max(1.0);
    let shifted = 1.0 + (raw - 1.0) * blend;
    if shifted.is_finite() {
        shifted.clamp(0.5, 2.0)
    } else {
        1.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReverbParams {
    pub wet_mix: f32,
    pub room_size: f32,
    pub damping: f32,
}

impl Default for ReverbParams {
    fn default() -> Self {
        Self {
            wet_mix: 0.0,
            room_size: 0.5,
            damping: 0.4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReverbPreset {
    Off,
    SmallRoom,
    Hall,
    Cave,
    Outdoor,
}

impl ReverbPreset {
    pub fn params(self) -> ReverbParams {
        match self {
            Self::Off => ReverbParams::default(),
            Self::SmallRoom => ReverbParams {
                wet_mix: 0.22,
                room_size: 0.42,
                damping: 0.55,
            },
            Self::Hall => ReverbParams {
                wet_mix: 0.36,
                room_size: 0.72,
                damping: 0.35,
            },
            Self::Cave => ReverbParams {
                wet_mix: 0.52,
                room_size: 0.88,
                damping: 0.22,
            },
            Self::Outdoor => ReverbParams {
                wet_mix: 0.14,
                room_size: 0.58,
                damping: 0.72,
            },
        }
    }
}

struct CombFilter {
    buffer: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(delay_samples: usize) -> Self {
        Self {
            buffer: vec![0.0; delay_samples.max(1)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buffer[self.idx];
        self.filter_store = out * (1.0 - damp) + self.filter_store * damp;
        self.buffer[self.idx] = input + self.filter_store * feedback;
        self.idx += 1;
        if self.idx >= self.buffer.len() {
            self.idx = 0;
        }
        out
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.idx = 0;
        self.filter_store = 0.0;
    }
}

struct AllpassFilter {
    buffer: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(delay_samples: usize) -> Self {
        Self {
            buffer: vec![0.0; delay_samples.max(1)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buffered = self.buffer[self.idx];
        let out = -input + buffered;
        self.buffer[self.idx] = input + buffered * 0.5;
        self.idx += 1;
        if self.idx >= self.buffer.len() {
            self.idx = 0;
        }
        out
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.idx = 0;
    }
}

struct StereoReverbTank {
    combs_l: [CombFilter; 4],
    combs_r: [CombFilter; 4],
    allpass_l: [AllpassFilter; 2],
    allpass_r: [AllpassFilter; 2],
}

impl StereoReverbTank {
    fn new(sample_rate: u32) -> Self {
        let scale = sample_rate as f32 / 44_100.0;
        let scaled = |n: usize| ((n as f32 * scale).round() as usize).max(8);
        let spread = scaled(23);
        Self {
            combs_l: [
                CombFilter::new(scaled(1116)),
                CombFilter::new(scaled(1188)),
                CombFilter::new(scaled(1277)),
                CombFilter::new(scaled(1356)),
            ],
            combs_r: [
                CombFilter::new(scaled(1116) + spread),
                CombFilter::new(scaled(1188) + spread),
                CombFilter::new(scaled(1277) + spread),
                CombFilter::new(scaled(1356) + spread),
            ],
            allpass_l: [
                AllpassFilter::new(scaled(556)),
                AllpassFilter::new(scaled(441)),
            ],
            allpass_r: [
                AllpassFilter::new(scaled(556) + spread),
                AllpassFilter::new(scaled(441) + spread),
            ],
        }
    }

    #[inline]
    fn process_stereo(&mut self, in_l: f32, in_r: f32, params: ReverbParams) -> (f32, f32) {
        let mono = (in_l + in_r) * 0.25;
        let feedback = 0.62 + sanitize_unit(params.room_size) * 0.28;
        let damp = sanitize_unit(params.damping) * 0.65;

        let mut acc_l = 0.0f32;
        let mut acc_r = 0.0f32;
        for c in &mut self.combs_l {
            acc_l += c.process(mono, feedback, damp);
        }
        for c in &mut self.combs_r {
            acc_r += c.process(mono, feedback, damp);
        }
        acc_l *= 0.25;
        acc_r *= 0.25;

        for ap in &mut self.allpass_l {
            acc_l = ap.process(acc_l);
        }
        for ap in &mut self.allpass_r {
            acc_r = ap.process(acc_r);
        }

        let wet = sanitize_unit(params.wet_mix);
        let dry = 1.0 - wet * 0.45;
        (in_l * dry + acc_l * wet, in_r * dry + acc_r * wet)
    }

    fn clear(&mut self) {
        for c in &mut self.combs_l {
            c.clear();
        }
        for c in &mut self.combs_r {
            c.clear();
        }
        for ap in &mut self.allpass_l {
            ap.clear();
        }
        for ap in &mut self.allpass_r {
            ap.clear();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VoiceId(pub u64);

#[derive(Debug, Clone)]
pub enum AudioCommand {
    Play {
        voice_id: VoiceId,
        clip: Arc<AudioClip>,
        gain: f32,
        looping: bool,
        spatial: Option<SpatialParams>,
    },
    PlayAdvanced {
        voice_id: VoiceId,
        clip: Arc<AudioClip>,
        gain: f32,
        pitch: f32,
        looping: bool,
        bus: AudioBus,
        spatial: Option<SpatialParams>,
    },
    Stop {
        voice_id: VoiceId,
    },
    StopAll,
    SetVoiceGain {
        voice_id: VoiceId,
        gain: f32,
    },
    SetVoicePitch {
        voice_id: VoiceId,
        pitch: f32,
    },
    SetVoicePaused {
        voice_id: VoiceId,
        paused: bool,
    },
    SetVoiceOcclusion {
        voice_id: VoiceId,
        occlusion: f32,
    },
    SetVoiceSpatial {
        voice_id: VoiceId,
        spatial: Option<SpatialParams>,
    },
    SetListener(AudioListener),
    SetMasterGain(f32),
    SetBusGain {
        bus: AudioBus,
        gain: f32,
    },
    SetBusMuted {
        bus: AudioBus,
        muted: bool,
    },
    SetDopplerFactor(f32),
    SetReverb(ReverbParams),
    SetSoftLimiter(bool),
    SetVoicePriority {
        voice_id: VoiceId,
        priority: u8,
    },
}

pub struct AudioCommandProducer {
    producer: Producer<AudioCommand>,
    retired_clips: Consumer<Arc<AudioClip>>,
    next_voice_id: u64,
}

impl AudioCommandProducer {
    pub fn drain_retired_clips(&mut self) -> usize {
        let mut drained = 0;
        while let Ok(clip) = self.retired_clips.pop() {
            drop(clip);
            drained += 1;
        }
        drained
    }

    pub fn try_send(&mut self, command: AudioCommand) -> Result<(), AudioError> {
        self.drain_retired_clips();
        self.producer.push(command).map_err(|_| AudioError::QueueFull)
    }

    pub fn play(
        &mut self,
        clip: Arc<AudioClip>,
        gain: f32,
        looping: bool,
        spatial: Option<SpatialParams>,
    ) -> Result<VoiceId, AudioError> {
        let voice_id = VoiceId(self.next_voice_id);
        self.next_voice_id = self.next_voice_id.wrapping_add(1).max(1);
        self.try_send(AudioCommand::Play {
            voice_id,
            clip,
            gain,
            looping,
            spatial,
        })?;
        Ok(voice_id)
    }

    pub fn play_on_bus(
        &mut self,
        clip: Arc<AudioClip>,
        gain: f32,
        pitch: f32,
        looping: bool,
        bus: AudioBus,
        spatial: Option<SpatialParams>,
    ) -> Result<VoiceId, AudioError> {
        let voice_id = VoiceId(self.next_voice_id);
        self.next_voice_id = self.next_voice_id.wrapping_add(1).max(1);
        self.try_send(AudioCommand::PlayAdvanced {
            voice_id,
            clip,
            gain,
            pitch,
            looping,
            bus,
            spatial,
        })?;
        Ok(voice_id)
    }

    pub fn stop(&mut self, voice_id: VoiceId) -> Result<(), AudioError> {
        self.try_send(AudioCommand::Stop { voice_id })
    }

    pub fn stop_all(&mut self) -> Result<(), AudioError> {
        self.try_send(AudioCommand::StopAll)
    }

    pub fn set_voice_gain(&mut self, voice_id: VoiceId, gain: f32) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetVoiceGain { voice_id, gain })
    }

    pub fn set_voice_pitch(&mut self, voice_id: VoiceId, pitch: f32) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetVoicePitch { voice_id, pitch })
    }

    pub fn set_voice_paused(&mut self, voice_id: VoiceId, paused: bool) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetVoicePaused { voice_id, paused })
    }

    pub fn set_voice_occlusion(
        &mut self,
        voice_id: VoiceId,
        occlusion: f32,
    ) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetVoiceOcclusion {
            voice_id,
            occlusion,
        })
    }

    pub fn set_voice_spatial(
        &mut self,
        voice_id: VoiceId,
        spatial: Option<SpatialParams>,
    ) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetVoiceSpatial { voice_id, spatial })
    }

    pub fn set_listener(&mut self, listener: AudioListener) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetListener(listener))
    }

    pub fn set_master_gain(&mut self, gain: f32) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetMasterGain(gain))
    }

    pub fn set_bus_gain(&mut self, bus: AudioBus, gain: f32) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetBusGain { bus, gain })
    }

    pub fn set_bus_muted(&mut self, bus: AudioBus, muted: bool) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetBusMuted { bus, muted })
    }

    pub fn set_doppler_factor(&mut self, factor: f32) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetDopplerFactor(factor))
    }

    pub fn set_reverb(&mut self, reverb: ReverbParams) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetReverb(reverb))
    }

    pub fn set_reverb_preset(&mut self, preset: ReverbPreset) -> Result<(), AudioError> {
        self.set_reverb(preset.params())
    }

    pub fn set_soft_limiter(&mut self, enabled: bool) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetSoftLimiter(enabled))
    }

    pub fn set_voice_priority(&mut self, voice_id: VoiceId, priority: u8) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetVoicePriority { voice_id, priority })
    }

    pub fn slots_available(&self) -> usize {
        self.producer.slots()
    }
}

impl Drop for AudioCommandProducer {
    fn drop(&mut self) {
        self.drain_retired_clips();
    }
}

struct ActiveVoice {
    id: VoiceId,
    order: u64,
    priority: u8,
    clip: Arc<AudioClip>,
    frame_cursor: f64,
    gain: f32,
    pitch: f32,
    looping: bool,
    paused: bool,
    bus: AudioBus,
    spatial: Option<SpatialParams>,
    occlusion_override: f32,
    lpf_l: f32,
    lpf_r: f32,
}

pub struct AudioMixer {
    consumer: Consumer<AudioCommand>,
    retired_clips: Producer<Arc<AudioClip>>,
    sample_rate: u32,
    listener: AudioListener,
    master_gain: f32,
    bus_gains: [f32; AudioBus::COUNT],
    bus_muted: [bool; AudioBus::COUNT],
    doppler_factor: f32,
    reverb_params: ReverbParams,
    reverb_tank: StereoReverbTank,
    soft_limiter: bool,
    next_voice_order: u64,
    voices: Vec<ActiveVoice>,
}

pub fn create_mixer_channel(
    sample_rate: u32,
    queue_capacity: usize,
) -> (AudioCommandProducer, AudioMixer) {
    assert!(sample_rate > 0);
    assert!(queue_capacity > 0);
    let (producer, consumer) = RingBuffer::new(queue_capacity);
    let retired_capacity = queue_capacity.saturating_add(MAX_ACTIVE_VOICES).max(64);
    let (retired_producer, retired_consumer) = RingBuffer::new(retired_capacity);
    (
        AudioCommandProducer {
            producer,
            retired_clips: retired_consumer,
            next_voice_id: 1,
        },
        AudioMixer {
            consumer,
            retired_clips: retired_producer,
            sample_rate,
            listener: AudioListener::default(),
            master_gain: 1.0,
            bus_gains: [1.0; AudioBus::COUNT],
            bus_muted: [false; AudioBus::COUNT],
            doppler_factor: 1.0,
            reverb_params: ReverbParams::default(),
            reverb_tank: StereoReverbTank::new(sample_rate),
            soft_limiter: false,
            next_voice_order: 1,
            voices: Vec::with_capacity(MAX_ACTIVE_VOICES),
        },
    )
}

#[inline]
fn one_pole_alpha(cutoff_hz: f32, sample_rate: f32) -> f32 {
    let clamped_hz = cutoff_hz.clamp(80.0, sample_rate * 0.45);
    let dt = 1.0 / sample_rate.max(1.0);
    let rc = 1.0 / (TAU * clamped_hz);
    (dt / (rc + dt)).clamp(0.001, 1.0)
}

impl AudioMixer {
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn active_voice_count(&self) -> usize {
        self.voices.len()
    }

    pub fn listener(&self) -> AudioListener {
        self.listener
    }

    pub fn master_gain(&self) -> f32 {
        self.master_gain
    }

    pub fn bus_gain(&self, bus: AudioBus) -> f32 {
        self.bus_gains[bus.index()]
    }

    pub fn is_bus_muted(&self, bus: AudioBus) -> bool {
        self.bus_muted[bus.index()]
    }

    pub fn reverb_params(&self) -> ReverbParams {
        self.reverb_params
    }

    fn retire_clip(&mut self, clip: Arc<AudioClip>) {
        let _ = self.retired_clips.push(clip);
    }

    fn remove_voice_by_id(&mut self, voice_id: VoiceId) {
        let mut i = 0;
        while i < self.voices.len() {
            if self.voices[i].id == voice_id {
                let removed = self.voices.swap_remove(i);
                self.retire_clip(removed.clip);
            } else {
                i += 1;
            }
        }
    }

    fn push_voice(
        &mut self,
        voice_id: VoiceId,
        clip: Arc<AudioClip>,
        gain: f32,
        pitch: f32,
        looping: bool,
        bus: AudioBus,
        spatial: Option<SpatialParams>,
    ) {
        self.remove_voice_by_id(voice_id);
        if clip.frame_count() > 0 {
            if self.voices.len() >= MAX_ACTIVE_VOICES {
                if let Some((evict_idx, _)) = self
                    .voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| (v.priority, v.order))
                {
                    let evicted = self.voices.swap_remove(evict_idx);
                    self.retire_clip(evicted.clip);
                }
            }
            let order = self.next_voice_order;
            self.next_voice_order = self.next_voice_order.wrapping_add(1);
            let default_priority = match bus {
                AudioBus::Music | AudioBus::Ambient => 192,
                AudioBus::Voice => 160,
                AudioBus::Sfx => 64,
            };
            self.voices.push(ActiveVoice {
                id: voice_id,
                order,
                priority: default_priority,
                clip,
                frame_cursor: 0.0,
                gain: sanitize_gain(gain),
                pitch: sanitize_pitch(pitch),
                looping,
                paused: false,
                bus,
                spatial,
                occlusion_override: 0.0,
                lpf_l: 0.0,
                lpf_r: 0.0,
            });
        } else {
            self.retire_clip(clip);
        }
    }

    fn drain_commands(&mut self) {
        while let Ok(cmd) = self.consumer.pop() {
            match cmd {
                AudioCommand::Play {
                    voice_id,
                    clip,
                    gain,
                    looping,
                    spatial,
                } => {
                    self.push_voice(voice_id, clip, gain, 1.0, looping, AudioBus::Sfx, spatial);
                }
                AudioCommand::PlayAdvanced {
                    voice_id,
                    clip,
                    gain,
                    pitch,
                    looping,
                    bus,
                    spatial,
                } => {
                    self.push_voice(voice_id, clip, gain, pitch, looping, bus, spatial);
                }
                AudioCommand::Stop { voice_id } => {
                    self.remove_voice_by_id(voice_id);
                }
                AudioCommand::StopAll => {
                    while let Some(removed) = self.voices.pop() {
                        self.retire_clip(removed.clip);
                    }
                    self.reverb_tank.clear();
                }
                AudioCommand::SetVoiceGain { voice_id, gain } => {
                    if let Some(voice) = self.voices.iter_mut().find(|v| v.id == voice_id) {
                        voice.gain = sanitize_gain(gain);
                    }
                }
                AudioCommand::SetVoicePitch { voice_id, pitch } => {
                    if let Some(voice) = self.voices.iter_mut().find(|v| v.id == voice_id) {
                        voice.pitch = sanitize_pitch(pitch);
                    }
                }
                AudioCommand::SetVoicePaused { voice_id, paused } => {
                    if let Some(voice) = self.voices.iter_mut().find(|v| v.id == voice_id) {
                        voice.paused = paused;
                    }
                }
                AudioCommand::SetVoiceOcclusion {
                    voice_id,
                    occlusion,
                } => {
                    if let Some(voice) = self.voices.iter_mut().find(|v| v.id == voice_id) {
                        voice.occlusion_override = sanitize_unit(occlusion);
                    }
                }
                AudioCommand::SetVoiceSpatial { voice_id, spatial } => {
                    if let Some(voice) = self.voices.iter_mut().find(|v| v.id == voice_id) {
                        voice.spatial = spatial;
                    }
                }
                AudioCommand::SetListener(listener) => {
                    self.listener = listener;
                }
                AudioCommand::SetMasterGain(gain) => {
                    self.master_gain = sanitize_gain(gain);
                }
                AudioCommand::SetBusGain { bus, gain } => {
                    self.bus_gains[bus.index()] = sanitize_gain(gain);
                }
                AudioCommand::SetBusMuted { bus, muted } => {
                    self.bus_muted[bus.index()] = muted;
                }
                AudioCommand::SetDopplerFactor(factor) => {
                    self.doppler_factor = if factor.is_finite() {
                        factor.clamp(0.0, 4.0)
                    } else {
                        0.0
                    };
                }
                AudioCommand::SetReverb(reverb) => {
                    let prev_wet = self.reverb_params.wet_mix;
                    self.reverb_params = ReverbParams {
                        wet_mix: sanitize_unit(reverb.wet_mix),
                        room_size: sanitize_unit(reverb.room_size),
                        damping: sanitize_unit(reverb.damping),
                    };
                    if self.reverb_params.wet_mix <= 1e-5 && prev_wet > 1e-5 {
                        self.reverb_tank.clear();
                    }
                }
                AudioCommand::SetSoftLimiter(enabled) => {
                    self.soft_limiter = enabled;
                }
                AudioCommand::SetVoicePriority { voice_id, priority } => {
                    if let Some(voice) = self.voices.iter_mut().find(|v| v.id == voice_id) {
                        voice.priority = priority;
                    }
                }
            }
        }
    }

    pub fn mix_interleaved_f32(&mut self, output: &mut [f32]) {
        self.drain_commands();
        output.fill(0.0);

        let frames = output.len() / 2;
        if frames == 0 {
            if output.len() % 2 == 1 {
                output[0] = 0.0;
            }
            return;
        }

        let reverb_active = self.reverb_params.wet_mix > 1e-4;
        if self.voices.is_empty() && !reverb_active {
            return;
        }

        let listener = self.listener;
        let sample_rate_f32 = self.sample_rate as f32;
        let inv_mixer_rate = 1.0 / self.sample_rate as f64;
        let master_gain = self.master_gain;
        let doppler_factor = self.doppler_factor;
        let bus_gains = self.bus_gains;
        let bus_muted = self.bus_muted;
        let stereo_out = &mut output[..frames * 2];

        let mut i = 0;
        while i < self.voices.len() {
            if self.voices[i].paused {
                i += 1;
                continue;
            }
            let mut finished = false;
            {
                let voice = &mut self.voices[i];
                let bus_idx = voice.bus.index();
                let bus_gain = if bus_muted[bus_idx] {
                    0.0
                } else {
                    bus_gains[bus_idx]
                };
                let clip = &voice.clip;
                let clip_frames = clip.frame_count() as f64;
                let doppler = match voice.spatial {
                    Some(spatial) => compute_doppler_pitch(
                        &listener,
                        &spatial,
                        DEFAULT_SPEED_OF_SOUND,
                        doppler_factor,
                    ),
                    None => 1.0,
                };
                let effective_pitch = (voice.pitch * doppler) as f64;
                let step = clip.sample_rate() as f64 * inv_mixer_rate * effective_pitch;
                let looping = voice.looping;
                let is_spatial = voice.spatial.is_some();
                let is_mono = clip.channels() == 1;
                let voice_master = voice.gain * bus_gain * master_gain;
                let (raw_gain_l, raw_gain_r, occlusion) = match voice.spatial {
                    Some(spatial) => {
                        let (sl, sr) = compute_spatial_gains(&listener, &spatial);
                        let occ = spatial.occlusion.max(voice.occlusion_override);
                        (sl * voice_master, sr * voice_master, sanitize_unit(occ))
                    }
                    None => (voice_master, voice_master, sanitize_unit(voice.occlusion_override)),
                };
                let gain_l = if raw_gain_l.is_finite() {
                    raw_gain_l
                } else {
                    0.0
                };
                let gain_r = if raw_gain_r.is_finite() {
                    raw_gain_r
                } else {
                    0.0
                };

                let use_lpf = occlusion > 1e-4;
                let lpf_alpha = if use_lpf {
                    let cutoff_hz = 18_000.0 * (1.0 - occlusion).powi(2) + 550.0;
                    one_pole_alpha(cutoff_hz, sample_rate_f32)
                } else {
                    1.0
                };

                let mut cursor = voice.frame_cursor;
                let mut lpf_l = voice.lpf_l;
                let mut lpf_r = voice.lpf_r;

                if is_spatial && !is_mono {
                    let half_l = 0.5 * gain_l;
                    let half_r = 0.5 * gain_r;
                    for frame in stereo_out.chunks_exact_mut(2) {
                        if cursor >= clip_frames {
                            if looping {
                                cursor -= clip_frames;
                                if cursor >= clip_frames {
                                    cursor %= clip_frames;
                                }
                            } else {
                                finished = true;
                                break;
                            }
                        }
                        let (src_l, src_r) = clip.sample_stereo_linear(cursor, looping);
                        let mono_sum = src_l + src_r;
                        let (out_l, out_r) = if use_lpf {
                            lpf_l += lpf_alpha * (mono_sum * half_l - lpf_l);
                            lpf_r += lpf_alpha * (mono_sum * half_r - lpf_r);
                            (lpf_l, lpf_r)
                        } else {
                            (mono_sum * half_l, mono_sum * half_r)
                        };
                        frame[0] += out_l;
                        frame[1] += out_r;
                        cursor += step;
                    }
                } else {
                    for frame in stereo_out.chunks_exact_mut(2) {
                        if cursor >= clip_frames {
                            if looping {
                                cursor -= clip_frames;
                                if cursor >= clip_frames {
                                    cursor %= clip_frames;
                                }
                            } else {
                                finished = true;
                                break;
                            }
                        }
                        let (src_l, src_r) = clip.sample_stereo_linear(cursor, looping);
                        let (out_l, out_r) = if use_lpf {
                            lpf_l += lpf_alpha * (src_l * gain_l - lpf_l);
                            lpf_r += lpf_alpha * (src_r * gain_r - lpf_r);
                            (lpf_l, lpf_r)
                        } else {
                            (src_l * gain_l, src_r * gain_r)
                        };
                        frame[0] += out_l;
                        frame[1] += out_r;
                        cursor += step;
                    }
                }

                voice.frame_cursor = cursor;
                voice.lpf_l = lpf_l;
                voice.lpf_r = lpf_r;
            }
            if finished {
                let removed = self.voices.swap_remove(i);
                self.retire_clip(removed.clip);
            } else {
                i += 1;
            }
        }

        if reverb_active {
            let params = self.reverb_params;
            for frame in stereo_out.chunks_exact_mut(2) {
                let (rl, rr) = self.reverb_tank.process_stereo(frame[0], frame[1], params);
                frame[0] = rl;
                frame[1] = rr;
            }
        }

        if self.soft_limiter {
            for sample in stereo_out.iter_mut() {
                *sample = if sample.is_finite() {
                    let s = *sample;
                    if s.abs() <= 0.85 {
                        s
                    } else {
                        let sign = s.signum();
                        let excess = s.abs() - 0.85;
                        (sign * (0.85 + 0.15 * (excess / 0.15).tanh())).clamp(-1.0, 1.0)
                    }
                } else {
                    0.0
                };
            }
        } else {
            for sample in stereo_out.iter_mut() {
                *sample = if sample.is_finite() {
                    sample.clamp(-1.0, 1.0)
                } else {
                    0.0
                };
            }
        }
        if output.len() % 2 == 1 {
            output[frames * 2] = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hound::{WavSpec, WavWriter};

    fn make_wav_i16_bytes(samples: &[i16], sample_rate: u32, channels: u16) -> Vec<u8> {
        let spec = WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = WavWriter::new(&mut cursor, spec).unwrap();
            for &s in samples {
                writer.write_sample(s).unwrap();
            }
            writer.finalize().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn wav_decode_preserves_pcm_samples_and_metadata() {
        let input = [0i16, 16384, -16384, 32767, -32768];
        let bytes = make_wav_i16_bytes(&input, 48_000, 1);
        let clip = load_wav_bytes(&bytes).expect("WAV decode failed");

        assert_eq!(clip.sample_rate(), 48_000);
        assert_eq!(clip.channels(), 1);
        assert_eq!(clip.frame_count(), 5);
        assert!((clip.samples()[0] - 0.0).abs() < 1e-5);
        assert!((clip.samples()[1] - 0.5).abs() < 1e-4);
        assert!((clip.samples()[2] + 0.5).abs() < 1e-4);
        assert!((clip.samples()[3] - (32767.0 / 32768.0)).abs() < 1e-4);
        assert!((clip.samples()[4] + 1.0).abs() < 1e-5);
    }

    #[test]
    fn ogg_decoder_rejects_invalid_stream_cleanly() {
        let err = load_ogg_bytes(b"not-an-ogg-stream").unwrap_err();
        assert!(matches!(err, AudioError::InvalidOgg(_)));
    }

    #[test]
    fn spatial_panning_and_inverse_distance_attenuation() {
        let listener = AudioListener::default();

        let (left_l, left_r) =
            compute_spatial_gains(&listener, &SpatialParams::new(Vec3::new(-4.0, 0.0, 0.0)));
        assert!(left_l > 0.24 && left_l < 0.26);
        assert!(left_r < 1e-5);

        let (right_l, right_r) =
            compute_spatial_gains(&listener, &SpatialParams::new(Vec3::new(4.0, 0.0, 0.0)));
        assert!(right_l < 1e-5);
        assert!(right_r > 0.24 && right_r < 0.26);

        let (near_l, near_r) =
            compute_spatial_gains(&listener, &SpatialParams::new(Vec3::new(0.0, 0.0, -1.0)));
        let (far_l, far_r) =
            compute_spatial_gains(&listener, &SpatialParams::new(Vec3::new(0.0, 0.0, -5.0)));
        assert!((near_l - near_r).abs() < 1e-5);
        assert!((far_l - far_r).abs() < 1e-5);
        assert!(near_l > far_l * 4.0);
    }

    #[test]
    fn rolloff_modes_and_spatial_blend_behave_as_expected() {
        let listener = AudioListener::default();
        let mut linear = SpatialParams::new(Vec3::new(0.0, 0.0, -25.5))
            .with_rolloff_mode(RolloffMode::Linear);
        linear.ref_distance = 1.0;
        linear.max_distance = 50.0;
        let (ll, lr) = compute_spatial_gains(&listener, &linear);
        assert!((ll - lr).abs() < 1e-5);
        assert!(ll > 0.30 && ll < 0.42);

        let log_src = SpatialParams::new(Vec3::new(0.0, 0.0, -10.0))
            .with_rolloff_mode(RolloffMode::Logarithmic);
        let inv_src = SpatialParams::new(Vec3::new(0.0, 0.0, -10.0))
            .with_rolloff_mode(RolloffMode::Inverse);
        let (log_l, _) = compute_spatial_gains(&listener, &log_src);
        let (inv_l, _) = compute_spatial_gains(&listener, &inv_src);
        assert!(log_l > inv_l);

        let blend_zero = SpatialParams::new(Vec3::new(40.0, 0.0, 0.0)).with_spatial_blend(0.0);
        let (b0_l, b0_r) = compute_spatial_gains(&listener, &blend_zero);
        assert!((b0_l - 1.0).abs() < 1e-5);
        assert!((b0_r - 1.0).abs() < 1e-5);
    }

    #[test]
    fn doppler_shift_raises_pitch_approaching_and_lowers_receding() {
        let listener = AudioListener::default();
        let approaching = SpatialParams::new(Vec3::new(0.0, 0.0, -20.0))
            .with_velocity(Vec3::new(0.0, 0.0, 34.3));
        let receding = SpatialParams::new(Vec3::new(0.0, 0.0, -20.0))
            .with_velocity(Vec3::new(0.0, 0.0, -34.3));
        let stationary = SpatialParams::new(Vec3::new(0.0, 0.0, -20.0));

        let p_app = compute_doppler_pitch(&listener, &approaching, DEFAULT_SPEED_OF_SOUND, 1.0);
        let p_rec = compute_doppler_pitch(&listener, &receding, DEFAULT_SPEED_OF_SOUND, 1.0);
        let p_sta = compute_doppler_pitch(&listener, &stationary, DEFAULT_SPEED_OF_SOUND, 1.0);

        assert!(p_app > 1.08 && p_app < 1.15);
        assert!(p_rec < 0.93 && p_rec > 0.88);
        assert!((p_sta - 1.0).abs() < 1e-5);
    }

    #[test]
    fn bus_gains_mute_and_voice_pause_isolate_channels() {
        let (mut producer, mut mixer) = create_mixer_channel(48_000, 32);
        let clip = Arc::new(
            AudioClip::from_pcm_f32(vec![0.4; 64], 48_000, 1).expect("valid mono clip"),
        );

        let sfx = producer
            .play_on_bus(Arc::clone(&clip), 1.0, 1.0, true, AudioBus::Sfx, None)
            .expect("play sfx");
        let _music = producer
            .play_on_bus(Arc::clone(&clip), 1.0, 1.0, true, AudioBus::Music, None)
            .expect("play music");

        producer
            .set_bus_gain(AudioBus::Music, 0.5)
            .expect("set music gain");
        let mut out = vec![0.0f32; 16];
        mixer.mix_interleaved_f32(&mut out);
        assert!((out[0] - 0.6).abs() < 1e-4);

        producer
            .set_bus_muted(AudioBus::Music, true)
            .expect("mute music");
        mixer.mix_interleaved_f32(&mut out);
        assert!((out[0] - 0.4).abs() < 1e-4);

        producer.set_voice_paused(sfx, true).expect("pause sfx");
        mixer.mix_interleaved_f32(&mut out);
        assert!(out.iter().all(|&s| s.abs() < 1e-6));

        producer.set_voice_paused(sfx, false).expect("resume sfx");
        mixer.mix_interleaved_f32(&mut out);
        assert!((out[0] - 0.4).abs() < 1e-4);
    }

    #[test]
    fn occlusion_low_pass_attenuates_high_frequencies_more_than_low() {
        let sr = 48_000u32;
        let n = 1024usize;
        let low_tone: Vec<f32> = (0..n)
            .map(|i| (TAU * 220.0 * i as f32 / sr as f32).sin() * 0.5)
            .collect();
        let high_tone: Vec<f32> = (0..n)
            .map(|i| (TAU * 8_000.0 * i as f32 / sr as f32).sin() * 0.5)
            .collect();

        let measure_rms = |samples: Vec<f32>| -> f32 {
            let (mut producer, mut mixer) = create_mixer_channel(sr, 16);
            let clip = Arc::new(AudioClip::from_pcm_f32(samples, sr, 1).unwrap());
            let v = producer.play(clip, 1.0, false, None).unwrap();
            producer.set_voice_occlusion(v, 0.92).unwrap();
            let mut out = vec![0.0f32; n * 2];
            mixer.mix_interleaved_f32(&mut out);
            let sum_sq: f32 = out.chunks_exact(2).skip(256).map(|f| f[0] * f[0]).sum();
            (sum_sq / (n - 256) as f32).sqrt()
        };

        let low_rms = measure_rms(low_tone);
        let high_rms = measure_rms(high_tone);
        assert!(low_rms > high_rms * 3.0);
    }

    #[test]
    fn reverb_produces_decaying_stereo_tail_after_dry_impulse() {
        let (mut producer, mut mixer) = create_mixer_channel(48_000, 16);
        let mut impulse = vec![0.0f32; 64];
        impulse[0] = 0.9;
        let clip = Arc::new(AudioClip::from_pcm_f32(impulse, 48_000, 1).unwrap());
        producer.set_reverb_preset(ReverbPreset::Hall).unwrap();
        producer.play(clip, 1.0, false, None).unwrap();

        let mut buf = vec![0.0f32; 2048 * 2];
        mixer.mix_interleaved_f32(&mut buf);
        assert_eq!(mixer.active_voice_count(), 0);

        let mut tail = vec![0.0f32; 2048 * 2];
        mixer.mix_interleaved_f32(&mut tail);
        let tail_energy: f32 = tail.iter().map(|s| s * s).sum();
        assert!(tail_energy > 1e-4);
    }

    #[test]
    fn soft_limiter_keeps_loud_sum_smooth_and_bounded() {
        let (mut producer, mut mixer) = create_mixer_channel(48_000, 16);
        let clip = Arc::new(AudioClip::from_pcm_f32(vec![0.8; 32], 48_000, 1).unwrap());
        producer.set_soft_limiter(true).unwrap();
        producer.play(Arc::clone(&clip), 1.5, true, None).unwrap();
        producer.play(Arc::clone(&clip), 1.5, true, None).unwrap();

        let mut out = vec![0.0f32; 16];
        mixer.mix_interleaved_f32(&mut out);
        for &s in &out {
            assert!(s > 0.95 && s <= 1.0);
        }
    }

    #[test]
    fn lock_free_command_enqueue_and_realtime_mix() {
        let (mut producer, mut mixer) = create_mixer_channel(48_000, 16);
        let clip = Arc::new(
            AudioClip::from_pcm_f32(vec![0.5; 128], 48_000, 1).expect("valid mono clip"),
        );

        let voice = producer
            .play(
                Arc::clone(&clip),
                1.0,
                true,
                Some(SpatialParams::new(Vec3::new(1.0, 0.0, 0.0))),
            )
            .expect("enqueue play");

        let mut out = vec![0.0f32; 64];
        mixer.mix_interleaved_f32(&mut out);
        assert_eq!(mixer.active_voice_count(), 1);
        assert!(out[0].abs() < 1e-5);
        assert!((out[1] - 0.5).abs() < 1e-4);

        producer
            .set_voice_spatial(voice, Some(SpatialParams::new(Vec3::new(-1.0, 0.0, 0.0))))
            .expect("enqueue pan left");
        mixer.mix_interleaved_f32(&mut out);
        assert!((out[0] - 0.5).abs() < 1e-4);
        assert!(out[1].abs() < 1e-5);

        producer.stop(voice).expect("enqueue stop");
        mixer.mix_interleaved_f32(&mut out);
        assert_eq!(mixer.active_voice_count(), 0);
        assert!(out.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn odd_length_output_buffer_is_truncated_safely() {
        let (mut producer, mut mixer) = create_mixer_channel(48_000, 8);
        let clip = Arc::new(
            AudioClip::from_pcm_f32(vec![0.5; 16], 48_000, 1).expect("valid mono clip"),
        );
        producer
            .play(Arc::clone(&clip), 1.0, true, None)
            .expect("enqueue play");

        let mut out = vec![99.0f32; 5];
        mixer.mix_interleaved_f32(&mut out);
        for &sample in &out[..4] {
            assert!((sample - 0.5).abs() < 1e-5);
        }
        assert_eq!(out[4], 0.0);

        let mut single = vec![42.0f32; 1];
        mixer.mix_interleaved_f32(&mut single);
        assert_eq!(single[0], 0.0);
    }

    #[test]
    fn non_finite_gains_are_sanitized() {
        let (mut producer, mut mixer) = create_mixer_channel(48_000, 16);
        let clip = Arc::new(
            AudioClip::from_pcm_f32(vec![0.2; 32], 48_000, 1).expect("valid mono clip"),
        );

        let voice = producer
            .play(Arc::clone(&clip), f32::NAN, true, None)
            .expect("enqueue play with NaN");
        let mut out = vec![1.0f32; 8];
        mixer.mix_interleaved_f32(&mut out);
        assert!(out.iter().all(|&s| s == 0.0));

        producer
            .set_voice_gain(voice, f32::INFINITY)
            .expect("enqueue +Inf voice gain");
        mixer.mix_interleaved_f32(&mut out);
        assert!(out.iter().all(|&s| s == 0.0));

        producer
            .set_voice_gain(voice, f32::NEG_INFINITY)
            .expect("enqueue -Inf voice gain");
        mixer.mix_interleaved_f32(&mut out);
        assert!(out.iter().all(|&s| s == 0.0));

        producer
            .set_voice_gain(voice, 10.0)
            .expect("enqueue clamped voice gain");
        mixer.mix_interleaved_f32(&mut out);
        assert!(out.iter().all(|&s| (s - 0.8).abs() < 1e-5));

        producer
            .set_master_gain(f32::NAN)
            .expect("enqueue NaN master gain");
        mixer.mix_interleaved_f32(&mut out);
        assert_eq!(mixer.master_gain(), 0.0);
        assert!(out.iter().all(|&s| s == 0.0));

        producer
            .set_master_gain(f32::INFINITY)
            .expect("enqueue +Inf master gain");
        mixer.mix_interleaved_f32(&mut out);
        assert_eq!(mixer.master_gain(), 0.0);
        assert!(out.iter().all(|&s| s == 0.0));

        producer
            .set_master_gain(10.0)
            .expect("enqueue clamped master gain");
        mixer.mix_interleaved_f32(&mut out);
        assert_eq!(mixer.master_gain(), 4.0);
        assert!(out.iter().all(|&s| s.is_finite() && (s - 1.0).abs() < 1e-5));
    }

    #[test]
    fn looping_wrap_interpolates_last_frame_to_first() {
        let mono = AudioClip::from_pcm_f32(vec![1.0, 0.0, 0.0, 0.0], 48_000, 1)
            .expect("valid mono clip");
        let (loop_l, loop_r) = mono.sample_stereo_linear(3.5, true);
        assert!((loop_l - 0.5).abs() < 1e-5);
        assert!((loop_r - 0.5).abs() < 1e-5);

        let (clamp_l, clamp_r) = mono.sample_stereo_linear(3.5, false);
        assert!(clamp_l.abs() < 1e-5);
        assert!(clamp_r.abs() < 1e-5);

        let stereo = AudioClip::from_pcm_f32(vec![1.0, -1.0, 0.0, 0.0], 48_000, 2)
            .expect("valid stereo clip");
        let (sl, sr) = stereo.sample_stereo_linear(1.25, true);
        assert!((sl - 0.25).abs() < 1e-5);
        assert!((sr + 0.25).abs() < 1e-5);

        let (mut producer, mut mixer) = create_mixer_channel(48_000, 8);
        let half_rate = Arc::new(
            AudioClip::from_pcm_f32(vec![1.0, 0.0], 24_000, 1).expect("valid half-rate clip"),
        );
        producer
            .play(half_rate, 1.0, true, None)
            .expect("enqueue looping voice");
        let mut out = vec![0.0f32; 8];
        mixer.mix_interleaved_f32(&mut out);
        assert!((out[0] - 1.0).abs() < 1e-5);
        assert!((out[2] - 0.5).abs() < 1e-5);
        assert!(out[4].abs() < 1e-5);
        assert!((out[6] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn voice_cap_enforces_max_active_voices_without_reallocation() {
        let (mut producer, mut mixer) = create_mixer_channel(48_000, 64);
        let clip = Arc::new(
            AudioClip::from_pcm_f32(vec![0.1; 32], 48_000, 1).expect("valid mono clip"),
        );

        let mut ids = Vec::new();
        for _ in 0..(MAX_ACTIVE_VOICES + 8) {
            let id = producer
                .play(Arc::clone(&clip), 0.1, true, None)
                .expect("enqueue play");
            ids.push(id);
        }

        let mut out = vec![0.0f32; 8];
        mixer.mix_interleaved_f32(&mut out);

        assert_eq!(mixer.active_voice_count(), MAX_ACTIVE_VOICES);
        assert_eq!(mixer.voices.capacity(), MAX_ACTIVE_VOICES);
        for evicted_id in &ids[..8] {
            assert!(!mixer.voices.iter().any(|v| v.id == *evicted_id));
        }
        for kept_id in &ids[8..] {
            assert!(mixer.voices.iter().any(|v| v.id == *kept_id));
        }
        assert_eq!(producer.drain_retired_clips(), 8);
    }

    #[test]
    fn retired_clips_are_deferred_off_audio_thread() {
        let (mut producer, mut mixer) = create_mixer_channel(48_000, 16);
        let clip1 = Arc::new(
            AudioClip::from_pcm_f32(vec![0.5; 4], 48_000, 1).expect("valid mono clip"),
        );
        let weak1 = Arc::downgrade(&clip1);
        producer
            .play(clip1, 1.0, false, None)
            .expect("enqueue play");

        let mut out = vec![0.0f32; 16];
        mixer.mix_interleaved_f32(&mut out);
        assert_eq!(mixer.active_voice_count(), 0);
        assert_eq!(weak1.strong_count(), 1);

        assert_eq!(producer.drain_retired_clips(), 1);
        assert_eq!(weak1.strong_count(), 0);

        let clip2 = Arc::new(
            AudioClip::from_pcm_f32(vec![0.5; 16], 48_000, 1).expect("valid mono clip"),
        );
        let weak2 = Arc::downgrade(&clip2);
        producer
            .play(clip2, 1.0, true, None)
            .expect("enqueue looping play");
        mixer.mix_interleaved_f32(&mut out[..4]);
        producer.stop_all().expect("enqueue stop_all");
        mixer.mix_interleaved_f32(&mut out[..4]);
        assert_eq!(mixer.active_voice_count(), 0);
        assert_eq!(weak2.strong_count(), 1);

        producer.set_master_gain(1.0).expect("enqueue control cmd");
        assert_eq!(weak2.strong_count(), 0);
    }
}
