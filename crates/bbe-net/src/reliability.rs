use crate::protocol::{Channel, NetMessage, PacketHeader, PROTOCOL_VERSION};
use std::collections::{HashMap, VecDeque};

/// Sequence-number comparison with 16-bit wrap-around.
pub fn seq_more_recent(s1: u16, s2: u16) -> bool {
    let diff = s1.wrapping_sub(s2);
    diff != 0 && diff < 32768
}

#[derive(Clone, Debug)]
struct PendingReliable {
    seq: u16,
    message: NetMessage,
    sent_at_sec: f64,
    resend_count: u8,
}

/// Per-peer sequence/ack tracking, RTT estimation, and reliable retransmission queue.
#[derive(Clone, Debug)]
pub struct ReliabilityLayer {
    local_seq: u16,
    remote_seq: u16,
    has_remote_seq: bool,
    remote_ack_bits: u32,
    pending_reliable: VecDeque<PendingReliable>,
    sent_times: HashMap<u16, f64>,
    rtt_sec: f64,
    rto_sec: f64,
    packets_sent: u64,
    packets_acked: u64,
}

impl Default for ReliabilityLayer {
    fn default() -> Self {
        Self::new()
    }
}

impl ReliabilityLayer {
    pub fn new() -> Self {
        Self {
            local_seq: 0,
            remote_seq: 0,
            has_remote_seq: false,
            remote_ack_bits: 0,
            pending_reliable: VecDeque::new(),
            sent_times: HashMap::new(),
            rtt_sec: 0.06,
            rto_sec: 0.14,
            packets_sent: 0,
            packets_acked: 0,
        }
    }

    pub fn rtt_ms(&self) -> f32 {
        (self.rtt_sec * 1000.0) as f32
    }

    pub fn pending_reliable_count(&self) -> usize {
        self.pending_reliable.len()
    }

    pub fn next_header(&mut self, channel: Channel, now_sec: f64) -> PacketHeader {
        self.local_seq = self.local_seq.wrapping_add(1);
        let seq = self.local_seq;
        self.sent_times.insert(seq, now_sec);
        if self.sent_times.len() > 256 {
            // Prune oldest entries outside sliding window.
            let cutoff = seq.wrapping_sub(128);
            self.sent_times.retain(|&s, _| seq_more_recent(s, cutoff));
        }
        self.packets_sent += 1;

        PacketHeader {
            version: PROTOCOL_VERSION,
            channel,
            seq,
            ack: self.remote_seq,
            ack_bits: self.remote_ack_bits,
            payload_len: 0,
        }
    }

    pub fn track_reliable(&mut self, seq: u16, message: NetMessage, now_sec: f64) {
        self.pending_reliable.push_back(PendingReliable {
            seq,
            message,
            sent_at_sec: now_sec,
            resend_count: 0,
        });
    }

    /// Processes an incoming packet header. Returns `true` if this packet is fresh (not a duplicate).
    pub fn on_receive(&mut self, header: &PacketHeader, now_sec: f64) -> bool {
        self.process_ack(header.ack, header.ack_bits, now_sec);

        if !self.has_remote_seq {
            self.has_remote_seq = true;
            self.remote_seq = header.seq;
            self.remote_ack_bits = 0;
            return true;
        }

        if header.seq == self.remote_seq {
            return false;
        }

        if seq_more_recent(header.seq, self.remote_seq) {
            let shift = header.seq.wrapping_sub(self.remote_seq) as u32;
            if shift < 32 {
                self.remote_ack_bits = (self.remote_ack_bits << shift) | (1u32 << (shift - 1));
            } else {
                self.remote_ack_bits = 0;
            }
            self.remote_seq = header.seq;
            true
        } else {
            let offset = self.remote_seq.wrapping_sub(header.seq) as u32;
            if offset == 0 || offset > 32 {
                return false;
            }
            let bit = 1u32 << (offset - 1);
            if (self.remote_ack_bits & bit) != 0 {
                return false;
            }
            self.remote_ack_bits |= bit;
            true
        }
    }

    fn process_ack(&mut self, ack: u16, ack_bits: u32, now_sec: f64) {
        self.ack_single(ack, now_sec);
        for bit in 0..32u16 {
            if (ack_bits & (1u32 << bit)) != 0 {
                let seq = ack.wrapping_sub(bit + 1);
                self.ack_single(seq, now_sec);
            }
        }
    }

    fn ack_single(&mut self, seq: u16, now_sec: f64) {
        if let Some(sent_at) = self.sent_times.remove(&seq) {
            let sample = (now_sec - sent_at).clamp(0.001, 2.0);
            self.rtt_sec = self.rtt_sec * 0.85 + sample * 0.15;
            self.rto_sec = (self.rtt_sec * 2.2).clamp(0.08, 1.0);
            self.packets_acked += 1;
        }
        self.pending_reliable.retain(|item| item.seq != seq);
    }

    /// Collects reliable messages whose RTO has elapsed and assigns them fresh sequence headers.
    pub fn collect_retransmissions(&mut self, now_sec: f64) -> Vec<(PacketHeader, NetMessage)> {
        let mut to_resend = Vec::new();
        let count = self.pending_reliable.len();
        for _ in 0..count {
            let Some(mut item) = self.pending_reliable.pop_front() else {
                break;
            };
            let backoff = (1u32 << item.resend_count.min(4)) as f64;
            if now_sec - item.sent_at_sec >= self.rto_sec * backoff {
                let hdr = self.next_header(Channel::ReliableOrdered, now_sec);
                item.seq = hdr.seq;
                item.sent_at_sec = now_sec;
                item.resend_count = item.resend_count.saturating_add(1);
                to_resend.push((hdr, item.message.clone()));
            }
            if item.resend_count < 12 {
                self.pending_reliable.push_back(item);
            }
        }
        to_resend
    }

    pub fn stats(&self) -> (u64, u64) {
        (self.packets_sent, self.packets_acked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ack_bits_clear_pending_reliable_and_reject_duplicates() {
        let mut sender = ReliabilityLayer::new();
        let mut receiver = ReliabilityLayer::new();

        let h1 = sender.next_header(Channel::ReliableOrdered, 1.0);
        sender.track_reliable(h1.seq, NetMessage::Ping { timestamp_ms: 1 }, 1.0);
        assert_eq!(sender.pending_reliable_count(), 1);

        assert!(receiver.on_receive(&h1, 1.02));
        // Duplicate packet must be rejected.
        assert!(!receiver.on_receive(&h1, 1.03));

        // Receiver replies with an ack for h1.
        let reply = receiver.next_header(Channel::UnreliableSequenced, 1.04);
        assert_eq!(reply.ack, h1.seq);
        assert!(sender.on_receive(&reply, 1.06));
        assert_eq!(sender.pending_reliable_count(), 0);
    }

    #[test]
    fn unacked_reliable_packet_retransmits_after_rto() {
        let mut sender = ReliabilityLayer::new();
        let h1 = sender.next_header(Channel::ReliableOrdered, 0.0);
        sender.track_reliable(h1.seq, NetMessage::Ping { timestamp_ms: 99 }, 0.0);

        assert!(sender.collect_retransmissions(0.05).is_empty());
        let resends = sender.collect_retransmissions(0.25);
        assert_eq!(resends.len(), 1);
        assert_ne!(resends[0].0.seq, h1.seq);
    }
}
