#![deny(warnings)]

use bbe_core::Vec3;
use hound::{SampleFormat, WavReader};
use lewton::inside_ogg::OggStreamReader;
use rtrb::{Consumer, Producer, RingBuffer};
use std::f32::consts::FRAC_PI_4;
use std::fmt;
use std::io::{BufReader, Cursor, Read, Seek};
use std::sync::Arc;

const MAX_WAV_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_ACTIVE_VOICES: usize = 32;

#[inline]
fn sanitize_gain(g: f32) -> f32 {
    if g.is_finite() {
        g.clamp(0.0, 4.0)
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
            return Err(AudioError::UnsupportedFormat("sample rate must be > 0".to_string()));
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioListener {
    pub position: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
}

impl Default for AudioListener {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            forward: Vec3::NEG_Z,
            up: Vec3::Y,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialParams {
    pub position: Vec3,
    pub ref_distance: f32,
    pub max_distance: f32,
    pub rolloff: f32,
}

impl SpatialParams {
    pub fn new(position: Vec3) -> Self {
        Self {
            position,
            ref_distance: 1.0,
            max_distance: 50.0,
            rolloff: 1.0,
        }
    }
}

pub fn compute_spatial_gains(listener: &AudioListener, source: &SpatialParams) -> (f32, f32) {
    let offset = source.position - listener.position;
    let distance = offset.length();
    let ref_dist = source.ref_distance.max(0.001);
    let max_dist = source.max_distance.max(ref_dist);
    let rolloff = source.rolloff.max(0.0);

    if distance >= max_dist {
        return (0.0, 0.0);
    }

    let clamped_dist = distance.max(ref_dist);
    let attenuation = ref_dist / (ref_dist + rolloff * (clamped_dist - ref_dist));

    let forward = listener.forward.try_normalize().unwrap_or(Vec3::NEG_Z);
    let up = listener.up.try_normalize().unwrap_or(Vec3::Y);
    let right = forward.cross(up).try_normalize().unwrap_or(Vec3::X);

    let pan = if distance > 1e-5 {
        (offset / distance).dot(right).clamp(-1.0, 1.0)
    } else {
        0.0
    };

    let angle = (pan + 1.0) * FRAC_PI_4;
    let left_gain = angle.cos() * attenuation;
    let right_gain = angle.sin() * attenuation;
    (left_gain, right_gain)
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
    Stop {
        voice_id: VoiceId,
    },
    StopAll,
    SetVoiceGain {
        voice_id: VoiceId,
        gain: f32,
    },
    SetVoiceSpatial {
        voice_id: VoiceId,
        spatial: Option<SpatialParams>,
    },
    SetListener(AudioListener),
    SetMasterGain(f32),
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

    pub fn stop(&mut self, voice_id: VoiceId) -> Result<(), AudioError> {
        self.try_send(AudioCommand::Stop { voice_id })
    }

    pub fn stop_all(&mut self) -> Result<(), AudioError> {
        self.try_send(AudioCommand::StopAll)
    }

    pub fn set_voice_gain(&mut self, voice_id: VoiceId, gain: f32) -> Result<(), AudioError> {
        self.try_send(AudioCommand::SetVoiceGain { voice_id, gain })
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
    clip: Arc<AudioClip>,
    frame_cursor: f64,
    gain: f32,
    looping: bool,
    spatial: Option<SpatialParams>,
}

pub struct AudioMixer {
    consumer: Consumer<AudioCommand>,
    retired_clips: Producer<Arc<AudioClip>>,
    sample_rate: u32,
    listener: AudioListener,
    master_gain: f32,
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
            next_voice_order: 1,
            voices: Vec::with_capacity(MAX_ACTIVE_VOICES),
        },
    )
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
                    self.remove_voice_by_id(voice_id);
                    if clip.frame_count() > 0 {
                        if self.voices.len() >= MAX_ACTIVE_VOICES {
                            if let Some((evict_idx, _)) = self
                                .voices
                                .iter()
                                .enumerate()
                                .min_by_key(|(_, v)| v.order)
                            {
                                let evicted = self.voices.swap_remove(evict_idx);
                                self.retire_clip(evicted.clip);
                            }
                        }
                        let order = self.next_voice_order;
                        self.next_voice_order = self.next_voice_order.wrapping_add(1);
                        self.voices.push(ActiveVoice {
                            id: voice_id,
                            order,
                            clip,
                            frame_cursor: 0.0,
                            gain: sanitize_gain(gain),
                            looping,
                            spatial,
                        });
                    } else {
                        self.retire_clip(clip);
                    }
                }
                AudioCommand::Stop { voice_id } => {
                    self.remove_voice_by_id(voice_id);
                }
                AudioCommand::StopAll => {
                    while let Some(removed) = self.voices.pop() {
                        self.retire_clip(removed.clip);
                    }
                }
                AudioCommand::SetVoiceGain { voice_id, gain } => {
                    if let Some(voice) = self.voices.iter_mut().find(|v| v.id == voice_id) {
                        voice.gain = sanitize_gain(gain);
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
            }
        }
    }

    pub fn mix_interleaved_f32(&mut self, output: &mut [f32]) {
        self.drain_commands();
        output.fill(0.0);

        let frames = output.len() / 2;
        if frames == 0 || self.voices.is_empty() {
            return;
        }

        let listener = self.listener;
        let inv_mixer_rate = 1.0 / self.sample_rate as f64;
        let master_gain = self.master_gain;
        let stereo_out = &mut output[..frames * 2];

        let mut i = 0;
        while i < self.voices.len() {
            let mut finished = false;
            {
                let voice = &mut self.voices[i];
                let clip = &voice.clip;
                let clip_frames = clip.frame_count() as f64;
                let step = clip.sample_rate() as f64 * inv_mixer_rate;
                let looping = voice.looping;
                let is_spatial = voice.spatial.is_some();
                let is_mono = clip.channels() == 1;
                let voice_master = voice.gain * master_gain;
                let (raw_gain_l, raw_gain_r) = match voice.spatial {
                    Some(spatial) => {
                        let (sl, sr) = compute_spatial_gains(&listener, &spatial);
                        (sl * voice_master, sr * voice_master)
                    }
                    None => (voice_master, voice_master),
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

                let mut cursor = voice.frame_cursor;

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
                        frame[0] += mono_sum * half_l;
                        frame[1] += mono_sum * half_r;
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
                        frame[0] += src_l * gain_l;
                        frame[1] += src_r * gain_r;
                        cursor += step;
                    }
                }

                voice.frame_cursor = cursor;
            }
            if finished {
                let removed = self.voices.swap_remove(i);
                self.retire_clip(removed.clip);
            } else {
                i += 1;
            }
        }

        for sample in stereo_out.iter_mut() {
            *sample = if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            };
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
