#![deny(warnings)]

use bbe_core::Vec3;
use hound::{SampleFormat, WavReader};
use lewton::inside_ogg::OggStreamReader;
use rtrb::{Consumer, Producer, RingBuffer};
use std::f32::consts::FRAC_PI_4;
use std::fmt;
use std::io::{Cursor, Read, Seek};
use std::sync::Arc;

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

    pub fn frame_count(&self) -> usize {
        self.samples.len() / self.channels as usize
    }

    pub fn duration_seconds(&self) -> f32 {
        self.frame_count() as f32 / self.sample_rate as f32
    }

    fn sample_stereo_linear(&self, frame_pos: f64) -> (f32, f32) {
        let frames = self.frame_count();
        if frames == 0 {
            return (0.0, 0.0);
        }
        let idx0 = (frame_pos.floor() as usize).min(frames - 1);
        let idx1 = (idx0 + 1).min(frames - 1);
        let frac = (frame_pos - idx0 as f64).clamp(0.0, 1.0) as f32;
        if self.channels == 1 {
            let s0 = self.samples[idx0];
            let s1 = self.samples[idx1];
            let s = s0 + (s1 - s0) * frac;
            (s, s)
        } else {
            let l0 = self.samples[idx0 * 2];
            let r0 = self.samples[idx0 * 2 + 1];
            let l1 = self.samples[idx1 * 2];
            let r1 = self.samples[idx1 * 2 + 1];
            (l0 + (l1 - l0) * frac, r0 + (r1 - r0) * frac)
        }
    }
}

pub fn load_wav_bytes(bytes: &[u8]) -> Result<AudioClip, AudioError> {
    load_wav_reader(Cursor::new(bytes))
}

pub fn load_wav_reader<R: Read>(reader: R) -> Result<AudioClip, AudioError> {
    let mut wav = WavReader::new(reader).map_err(|e| AudioError::InvalidWav(e.to_string()))?;
    let spec = wav.spec();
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
    next_voice_id: u64,
}

impl AudioCommandProducer {
    pub fn try_send(&mut self, command: AudioCommand) -> Result<(), AudioError> {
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

struct ActiveVoice {
    id: VoiceId,
    clip: Arc<AudioClip>,
    frame_cursor: f64,
    gain: f32,
    looping: bool,
    spatial: Option<SpatialParams>,
}

pub struct AudioMixer {
    consumer: Consumer<AudioCommand>,
    sample_rate: u32,
    listener: AudioListener,
    master_gain: f32,
    voices: Vec<ActiveVoice>,
}

pub fn create_mixer_channel(
    sample_rate: u32,
    queue_capacity: usize,
) -> (AudioCommandProducer, AudioMixer) {
    assert!(sample_rate > 0);
    assert!(queue_capacity > 0);
    let (producer, consumer) = RingBuffer::new(queue_capacity);
    (
        AudioCommandProducer {
            producer,
            next_voice_id: 1,
        },
        AudioMixer {
            consumer,
            sample_rate,
            listener: AudioListener::default(),
            master_gain: 1.0,
            voices: Vec::with_capacity(32),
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
                    self.voices.retain(|v| v.id != voice_id);
                    if clip.frame_count() > 0 {
                        self.voices.push(ActiveVoice {
                            id: voice_id,
                            clip,
                            frame_cursor: 0.0,
                            gain: gain.max(0.0),
                            looping,
                            spatial,
                        });
                    }
                }
                AudioCommand::Stop { voice_id } => {
                    self.voices.retain(|v| v.id != voice_id);
                }
                AudioCommand::StopAll => {
                    self.voices.clear();
                }
                AudioCommand::SetVoiceGain { voice_id, gain } => {
                    if let Some(voice) = self.voices.iter_mut().find(|v| v.id == voice_id) {
                        voice.gain = gain.max(0.0);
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
                    self.master_gain = gain.max(0.0);
                }
            }
        }
    }

    pub fn mix_interleaved_f32(&mut self, output: &mut [f32]) {
        assert!(output.len() % 2 == 0);
        self.drain_commands();
        output.fill(0.0);

        let frame_count = output.len() / 2;
        if frame_count == 0 || self.voices.is_empty() {
            return;
        }

        let listener = self.listener;
        let mixer_rate = self.sample_rate as f64;
        let master_gain = self.master_gain;

        let mut i = 0;
        while i < self.voices.len() {
            let mut finished = false;
            {
                let voice = &mut self.voices[i];
                let clip_frames = voice.clip.frame_count() as f64;
                let step = voice.clip.sample_rate() as f64 / mixer_rate;
                let (gain_l, gain_r) = match voice.spatial {
                    Some(spatial) => {
                        let (sl, sr) = compute_spatial_gains(&listener, &spatial);
                        (sl * voice.gain * master_gain, sr * voice.gain * master_gain)
                    }
                    None => (voice.gain * master_gain, voice.gain * master_gain),
                };

                for frame_idx in 0..frame_count {
                    if voice.frame_cursor >= clip_frames {
                        if voice.looping {
                            voice.frame_cursor %= clip_frames;
                        } else {
                            finished = true;
                            break;
                        }
                    }
                    let (src_l, src_r) = voice.clip.sample_stereo_linear(voice.frame_cursor);
                    let (mix_l, mix_r) = if voice.spatial.is_some() {
                        let mono = 0.5 * (src_l + src_r);
                        (mono * gain_l, mono * gain_r)
                    } else {
                        (src_l * gain_l, src_r * gain_r)
                    };
                    output[frame_idx * 2] += mix_l;
                    output[frame_idx * 2 + 1] += mix_r;
                    voice.frame_cursor += step;
                }
            }
            if finished {
                self.voices.swap_remove(i);
            } else {
                i += 1;
            }
        }

        for sample in output.iter_mut() {
            *sample = sample.clamp(-1.0, 1.0);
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
}
