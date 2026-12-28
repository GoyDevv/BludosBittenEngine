use crate::protocol::{PeerId, VoicePacket};
use bbe_audio::{AudioBus, AudioClip, AudioEngine, AudioError, RolloffMode, SpatialParams, VoiceId};
use bbe_core::Vec3;
use std::collections::HashMap;
use std::sync::Arc;

/// Encodes a 16-bit linear PCM sample into an 8-bit ITU-T G.711 mu-law byte.
pub fn encode_ulaw_sample(sample: i16) -> u8 {
    const BIAS: i32 = 0x84;
    const CLIP: i32 = 32635;

    let mut s = sample as i32;
    let sign = if s < 0 {
        s = -s;
        0x80u8
    } else {
        0x00u8
    };
    if s > CLIP {
        s = CLIP;
    }
    s += BIAS;

    let mut exponent = 7u8;
    let mut mask = 0x4000;
    while exponent > 0 && (s & mask) == 0 {
        exponent -= 1;
        mask >>= 1;
    }
    let mantissa = ((s >> (exponent + 3)) & 0x0F) as u8;
    !(sign | (exponent << 4) | mantissa)
}

/// Decodes an 8-bit ITU-T G.711 mu-law byte back into a 16-bit linear PCM sample.
pub fn decode_ulaw_sample(byte: u8) -> i16 {
    const BIAS: i32 = 0x84;
    let inv = !byte;
    let sign = inv & 0x80;
    let exponent = ((inv >> 4) & 0x07) as i32;
    let mantissa = (inv & 0x0F) as i32;
    let mut t = ((mantissa << 3) + BIAS) << exponent;
    t -= BIAS;
    let sample = if sign != 0 { -t } else { t };
    sample.clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

pub fn encode_ulaw_frame(pcm: &[i16]) -> Vec<u8> {
    pcm.iter().map(|&s| encode_ulaw_sample(s)).collect()
}

pub fn decode_ulaw_to_f32(ulaw: &[u8]) -> Vec<f32> {
    ulaw.iter()
        .map(|&b| (decode_ulaw_sample(b) as f32) / 32768.0)
        .collect()
}

/// Bridges incoming co-op `VoicePacket`s into `bbe_audio::AudioEngine` on `AudioBus::Voice`
/// with 3D proximity attenuation and wall/loft occlusion.
pub struct ProximityVoiceBridge {
    next_clip_id: u32,
    last_seq_by_peer: HashMap<PeerId, u16>,
    packets_played: u64,
}

impl Default for ProximityVoiceBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl ProximityVoiceBridge {
    pub fn new() -> Self {
        Self {
            // Reserve high clip IDs so voice chunks never collide with static game SFX IDs.
            next_clip_id: 0x8000_0000,
            last_seq_by_peer: HashMap::new(),
            packets_played: 0,
        }
    }

    pub fn build_voice_packet(
        speaker: PeerId,
        sequence: u16,
        sample_rate: u32,
        mono_pcm_i16: &[i16],
        world_pos: [f32; 3],
        max_distance: f32,
        occlusion: f32,
    ) -> VoicePacket {
        VoicePacket {
            speaker,
            sequence,
            sample_rate,
            ulaw_samples: encode_ulaw_frame(mono_pcm_i16),
            world_pos,
            max_distance: max_distance.max(1.0),
            occlusion: occlusion.clamp(0.0, 1.0),
        }
    }

    /// Decodes a `VoicePacket` and schedules it on `AudioBus::Voice` at the speaker's 3D location.
    pub fn ingest_voice_packet(
        &mut self,
        engine: &mut AudioEngine,
        packet: &VoicePacket,
    ) -> Result<Option<VoiceId>, AudioError> {
        if packet.ulaw_samples.is_empty() || packet.sample_rate == 0 {
            return Ok(None);
        }
        if let Some(&prev_seq) = self.last_seq_by_peer.get(&packet.speaker) {
            if packet.sequence == prev_seq {
                return Ok(None);
            }
        }
        self.last_seq_by_peer.insert(packet.speaker, packet.sequence);

        let pcm_f32 = decode_ulaw_to_f32(&packet.ulaw_samples);
        let clip = Arc::new(AudioClip::from_pcm_f32(pcm_f32, packet.sample_rate, 1)?);

        let clip_id = self.next_clip_id;
        self.next_clip_id = self.next_clip_id.wrapping_add(1).max(0x8000_0000);
        engine.register_clip(clip_id, clip);

        let mut spatial = SpatialParams::new(Vec3::from_array(packet.world_pos))
            .with_rolloff_mode(RolloffMode::Logarithmic)
            .with_spatial_blend(1.0);
        spatial.ref_distance = 1.5;
        spatial.max_distance = packet.max_distance.max(2.0);

        let voice_id = engine.play_clip(
            clip_id,
            1.0,
            1.0,
            false,
            AudioBus::Voice,
            Some(spatial),
        )?;
        if let Some(vid) = voice_id {
            if packet.occlusion > 0.0 {
                engine.set_voice_occlusion(vid, packet.occlusion.clamp(0.0, 1.0))?;
            }
            self.packets_played += 1;
        }
        Ok(voice_id)
    }

    pub fn packets_played(&self) -> u64 {
        self.packets_played
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bbe_audio::AudioListener;

    #[test]
    fn ulaw_roundtrip_preserves_signal_polarity_and_dynamic_range() {
        let samples: Vec<i16> = vec![-24000, -8000, -512, 0, 512, 8000, 24000];
        let encoded = encode_ulaw_frame(&samples);
        assert_eq!(encoded.len(), samples.len());
        let decoded = decode_ulaw_to_f32(&encoded);
        for (&orig, &dec) in samples.iter().zip(decoded.iter()) {
            let expected = orig as f32 / 32768.0;
            assert!(
                (dec - expected).abs() < 0.04,
                "orig={orig}, expected={expected}, dec={dec}"
            );
        }
    }

    #[test]
    fn proximity_voice_bridge_spatializes_into_audio_engine() {
        let mut engine = AudioEngine::new(48_000, 64);
        engine.set_listener(AudioListener::default()).unwrap();
        let mut bridge = ProximityVoiceBridge::new();

        let tone: Vec<i16> = (0..480)
            .map(|i| (((i as f32 * 0.1).sin()) * 16000.0) as i16)
            .collect();
        let packet = ProximityVoiceBridge::build_voice_packet(
            PeerId(2),
            1,
            48_000,
            &tone,
            [4.0, 0.0, 0.0],
            18.0,
            0.25,
        );

        let voice = bridge.ingest_voice_packet(&mut engine, &packet).unwrap();
        assert!(voice.is_some());
        assert_eq!(bridge.packets_played(), 1);

        let mut pcm = vec![0i16; 128];
        engine.render_pcm_i16(&mut pcm);
        let left_energy: i64 = pcm.iter().step_by(2).map(|&s| (s as i64).abs()).sum();
        let right_energy: i64 = pcm.iter().skip(1).step_by(2).map(|&s| (s as i64).abs()).sum();
        assert!(right_energy > left_energy, "speaker on +X should pan right");
    }
}
