use crate::{
    AudioBus, AudioClip, AudioCommandProducer, AudioError, AudioListener, AudioMixer,
    ReverbPreset, SpatialParams, VoiceId, create_mixer_channel, load_ogg_bytes, load_wav_bytes,
};
use std::collections::HashMap;
use std::sync::Arc;

// High-level runtime audio engine managing decoded clips, lock-free commands, and stereo PCM pull.
pub struct AudioEngine {
    producer: AudioCommandProducer,
    mixer: AudioMixer,
    clips: HashMap<u32, Arc<AudioClip>>,
    scratch_f32: Vec<f32>,
}

impl AudioEngine {
    pub fn new(sample_rate: u32, queue_capacity: usize) -> Self {
        let (producer, mixer) = create_mixer_channel(sample_rate, queue_capacity);
        Self {
            producer,
            mixer,
            clips: HashMap::new(),
            scratch_f32: Vec::new(),
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.mixer.sample_rate()
    }

    pub fn register_clip(&mut self, clip_id: u32, clip: Arc<AudioClip>) {
        self.clips.insert(clip_id, clip);
    }

    pub fn load_wav_clip(&mut self, clip_id: u32, bytes: &[u8]) -> Result<(), AudioError> {
        let clip = Arc::new(load_wav_bytes(bytes)?);
        self.clips.insert(clip_id, clip);
        Ok(())
    }

    pub fn load_ogg_clip(&mut self, clip_id: u32, bytes: &[u8]) -> Result<(), AudioError> {
        let clip = Arc::new(load_ogg_bytes(bytes)?);
        self.clips.insert(clip_id, clip);
        Ok(())
    }

    pub fn has_clip(&self, clip_id: u32) -> bool {
        self.clips.contains_key(&clip_id)
    }

    pub fn play_clip(
        &mut self,
        clip_id: u32,
        gain: f32,
        pitch: f32,
        looping: bool,
        bus: AudioBus,
        spatial: Option<SpatialParams>,
    ) -> Result<Option<VoiceId>, AudioError> {
        let Some(clip) = self.clips.get(&clip_id).cloned() else {
            return Ok(None);
        };
        let voice_id = self
            .producer
            .play_on_bus(clip, gain, pitch, looping, bus, spatial)?;
        Ok(Some(voice_id))
    }

    pub fn set_listener(&mut self, listener: AudioListener) -> Result<(), AudioError> {
        self.producer.set_listener(listener)
    }

    pub fn set_reverb_preset(&mut self, preset: ReverbPreset) -> Result<(), AudioError> {
        self.producer.set_reverb_preset(preset)
    }

    pub fn set_voice_occlusion(&mut self, voice_id: VoiceId, occlusion: f32) -> Result<(), AudioError> {
        self.producer.set_voice_occlusion(voice_id, occlusion)
    }

    pub fn stop_all(&mut self) -> Result<(), AudioError> {
        self.producer.stop_all()
    }

    pub fn render_pcm_f32(&mut self, output: &mut [f32]) {
        self.mixer.mix_interleaved_f32(output);
        let _ = self.producer.drain_retired_clips();
    }

    pub fn render_pcm_i16(&mut self, output: &mut [i16]) {
        if self.scratch_f32.len() < output.len() {
            self.scratch_f32.resize(output.len(), 0.0);
        }
        let buf = &mut self.scratch_f32[..output.len()];
        self.mixer.mix_interleaved_f32(buf);
        for (dst, &src) in output.iter_mut().zip(buf.iter()) {
            let clamped = src.clamp(-1.0, 1.0);
            *dst = (clamped * 32767.0).round() as i16;
        }
        let _ = self.producer.drain_retired_clips();
    }

    pub fn active_voice_count(&self) -> usize {
        self.mixer.active_voice_count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bbe_core::Vec3;

    #[test]
    fn audio_engine_renders_stereo_spatial_pcm_i16() {
        let mut engine = AudioEngine::new(48_000, 64);
        let clip = Arc::new(AudioClip::from_pcm_f32(vec![0.5; 256], 48_000, 1).unwrap());
        engine.register_clip(7, clip);
        engine.set_listener(AudioListener::default()).unwrap();
        let voice = engine
            .play_clip(
                7,
                1.0,
                1.0,
                false,
                AudioBus::Sfx,
                Some(SpatialParams::new(Vec3::new(3.0, 0.0, 0.0))),
            )
            .unwrap();
        assert!(voice.is_some());

        let mut pcm = vec![0i16; 64];
        engine.render_pcm_i16(&mut pcm);
        let left_energy: i64 = pcm.iter().step_by(2).map(|&s| (s as i64).abs()).sum();
        let right_energy: i64 = pcm.iter().skip(1).step_by(2).map(|&s| (s as i64).abs()).sum();
        assert!(right_energy > left_energy, "sound on +X should pan right");
    }
}
