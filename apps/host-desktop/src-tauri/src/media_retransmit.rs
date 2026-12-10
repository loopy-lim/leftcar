//! Per-session store of recently sent media datagrams for the viewer's
//! selective-retransmit (`NAK`) requests. Mirrors the macOS
//! `MediaRetransmitRing`: at most 32 access units (more than any viewer
//! grace window holds), a 250 ms maximum age and a byte cap. The viewer
//! requests a fragment once per access unit and holds its reorder window for
//! 2×RTT; an answered request heals the hole without a freeze or an IDR.
//!
//! Stored packets are the plaintext `G` datagrams exactly as first sent; the
//! caller seals each copy again (every seal consumes a nonce).
// Windows compiles this module but does not wire it yet; keep it compiled so shared edits type-check there.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use crate::wire::MAX_DATAGRAM;

/// Whole frames retained per side by the macOS ring: 533 ms at 60 fps.
pub(crate) const MAX_ACCESS_UNITS: usize = 32;
/// Older fragments can no longer arrive inside any viewer grace window.
pub(crate) const MAX_AGE: Duration = Duration::from_millis(250);
const MAX_RETAINED_BYTES: usize = 6 * 1024 * 1024;
/// One AU is retransmitted at most this many times: a duplicate or replayed
/// request cannot turn into unbounded amplification.
const MAX_SERVES_PER_UNIT: u8 = 2;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RetransmitStats {
    pub stored_fragments: u64,
    pub served_fragments: u64,
    pub served_bytes: u64,
    pub missed_fragments: u64,
    pub rejected_packets: u64,
    pub evicted_access_units: u64,
}

/// Result of one NAK lookup.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct RetransmitServe {
    /// Plaintext media datagrams to send again, in requested order.
    pub packets: Vec<Vec<u8>>,
    /// Requested indexes the ring could not supply (never stored, expired,
    /// or past the fragment count). The viewer's loss path handles them.
    pub missed: usize,
}

#[derive(Debug)]
struct RetransmitUnit {
    fragments: Vec<Option<Vec<u8>>>,
    created: Instant,
    bytes: usize,
    serves: u8,
}

#[derive(Debug)]
pub(crate) struct RetransmitRing {
    units: HashMap<u16, RetransmitUnit>,
    order: VecDeque<u16>,
    latest: Option<u16>,
    bytes: usize,
    max_age: Duration,
    max_units: usize,
    max_bytes: usize,
    stats: RetransmitStats,
}

impl RetransmitRing {
    pub(crate) fn new() -> Self {
        Self::with_limits(MAX_AGE, MAX_ACCESS_UNITS, MAX_RETAINED_BYTES)
    }

    fn with_limits(max_age: Duration, max_units: usize, max_bytes: usize) -> Self {
        Self {
            units: HashMap::new(),
            order: VecDeque::new(),
            latest: None,
            bytes: 0,
            max_age,
            max_units,
            max_bytes,
            stats: RetransmitStats::default(),
        }
    }

    pub(crate) fn stats(&self) -> RetransmitStats {
        self.stats
    }

    /// `G | index BE | count BE | au_id LE | ...` header of a media datagram.
    fn header(packet: &[u8]) -> Option<(u16, u16, u16)> {
        if packet.len() <= 7 || packet[0] != b'G' || packet.len() > MAX_DATAGRAM {
            return None;
        }
        let index = u16::from_be_bytes([packet[1], packet[2]]);
        let count = u16::from_be_bytes([packet[3], packet[4]]);
        let id = u16::from_le_bytes([packet[5], packet[6]]);
        (count > 0 && index < count).then_some((id, index, count))
    }

    fn remove(&mut self, id: u16) {
        if let Some(unit) = self.units.remove(&id) {
            self.bytes -= unit.bytes;
            self.order.retain(|queued| *queued != id);
            self.stats.evicted_access_units += 1;
        }
    }

    fn expire(&mut self, now: Instant) {
        while let Some(&oldest) = self.order.front() {
            match self.units.get(&oldest) {
                Some(unit) if now.saturating_duration_since(unit.created) >= self.max_age => {
                    self.remove(oldest);
                }
                _ => break,
            }
        }
    }

    fn make_room(&mut self, bytes: usize, new_unit: bool) {
        while self.bytes > self.max_bytes.saturating_sub(bytes)
            || (new_unit && self.units.len() >= self.max_units)
        {
            let Some(oldest) = self.order.front().copied() else {
                break;
            };
            self.remove(oldest);
        }
    }

    /// Remember one media datagram as sent. A repeated fragment index never
    /// refreshes age or replaces bytes: the first send owns the envelope.
    pub(crate) fn store(&mut self, packet: &[u8], now: Instant) {
        let Some((id, index, count)) = Self::header(packet) else {
            self.stats.rejected_packets += 1;
            return;
        };
        self.expire(now);
        if !self.units.contains_key(&id) {
            // Only forward-advancing ids are admitted (wrap-aware), so a
            // re-requested hole from before a restart is never resurrected.
            if let Some(latest) = self.latest {
                let delta = id.wrapping_sub(latest);
                if delta == 0 || delta >= 1 << 15 {
                    self.stats.rejected_packets += 1;
                    return;
                }
            }
            self.latest = Some(id);
            self.make_room(packet.len(), true);
            let unit = RetransmitUnit {
                fragments: vec![None; usize::from(count)],
                created: now,
                bytes: 0,
                serves: 0,
            };
            self.units.insert(id, unit);
            self.order.push_back(id);
        } else {
            // A growing unit may itself be the oldest one under a tight cap.
            self.make_room(packet.len(), false);
        }
        let Some(unit) = self.units.get_mut(&id) else {
            self.stats.rejected_packets += 1;
            return;
        };
        if usize::from(count) != unit.fragments.len() {
            self.remove(id);
            self.stats.rejected_packets += 1;
            return;
        }
        if unit.fragments[usize::from(index)].is_some() {
            return;
        }
        unit.fragments[usize::from(index)] = Some(packet.to_vec());
        unit.bytes += packet.len();
        self.bytes += packet.len();
        self.stats.stored_fragments += 1;
    }

    /// Copies of the requested fragments that are still held, in request
    /// order. Indexes past the fragment count and unknown or expired access
    /// units are counted as misses.
    pub(crate) fn serve(&mut self, au_id: u16, indexes: &[u16], now: Instant) -> RetransmitServe {
        self.expire(now);
        let mut outcome = RetransmitServe::default();
        let Some(unit) = self.units.get_mut(&au_id) else {
            outcome.missed = indexes.len();
            self.stats.missed_fragments += indexes.len() as u64;
            return outcome;
        };
        if unit.serves >= MAX_SERVES_PER_UNIT {
            outcome.missed = indexes.len();
            self.stats.missed_fragments += indexes.len() as u64;
            return outcome;
        }
        unit.serves += 1;
        for &index in indexes {
            match unit
                .fragments
                .get(usize::from(index))
                .and_then(|slot| slot.clone())
            {
                Some(packet) => {
                    self.stats.served_bytes += packet.len() as u64;
                    self.stats.served_fragments += 1;
                    outcome.packets.push(packet);
                }
                None => {
                    outcome.missed += 1;
                    self.stats.missed_fragments += 1;
                }
            }
        }
        outcome
    }
}

impl Default for RetransmitRing {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire;

    fn fragment(au: u16, index: u16, count: u16, payload: u8) -> Vec<u8> {
        let mut packet = vec![b'G'];
        packet.extend_from_slice(&index.to_be_bytes());
        packet.extend_from_slice(&count.to_be_bytes());
        packet.extend_from_slice(&au.to_le_bytes());
        packet.extend_from_slice(b"LT");
        packet.extend_from_slice(&[payload; 9]);
        packet
    }

    fn nack(au: u16, indexes: &[u16]) -> Vec<u8> {
        let mut body = b"NAK".to_vec();
        body.extend_from_slice(&au.to_le_bytes());
        body.push(indexes.len() as u8);
        for index in indexes {
            body.extend_from_slice(&index.to_le_bytes());
        }
        body
    }

    #[test]
    fn stored_fragments_are_served_verbatim_in_request_order() {
        let now = Instant::now();
        let mut ring = RetransmitRing::new();
        let au = wire::media_datagrams_with_limit(9, 500, &[0x55; 5_000], wire::MAX_DATAGRAM);
        assert!(au.len() > 3);
        for packet in &au {
            ring.store(packet, now);
        }
        let (requested_id, indexes) = wire::parse_nack_request(&nack(9, &[2, 0])).unwrap();
        let served = ring.serve(requested_id, &indexes, now);
        assert_eq!(served.missed, 0);
        assert_eq!(served.packets, vec![au[2].clone(), au[0].clone()]);
        assert_eq!(
            ring.stats(),
            RetransmitStats {
                stored_fragments: au.len() as u64,
                served_fragments: 2,
                served_bytes: (au[2].len() + au[0].len()) as u64,
                ..RetransmitStats::default()
            }
        );
    }

    #[test]
    fn duplicates_do_not_double_count_and_non_media_is_rejected() {
        let now = Instant::now();
        let mut ring = RetransmitRing::new();
        let packet = fragment(1, 0, 2, 7);
        ring.store(&packet, now);
        ring.store(&packet, now);
        assert_eq!(ring.stats().stored_fragments, 1);
        ring.store(&wire::config_datagram(&[vec![0x67, 1]]).unwrap(), now);
        ring.store(b"NAK", now);
        // index == count is malformed.
        ring.store(&fragment(2, 2, 2, 1), now);
        assert_eq!(ring.stats().rejected_packets, 3);
    }

    #[test]
    fn backwards_or_repeated_access_unit_ids_are_never_readmitted() {
        let now = Instant::now();
        let mut ring = RetransmitRing::new();
        ring.store(&fragment(u16::MAX - 1, 0, 1, 1), now);
        ring.store(&fragment(u16::MAX - 2, 0, 1, 1), now);
        ring.store(&fragment(u16::MAX - 1, 0, 1, 1), now);
        assert_eq!(ring.stats().rejected_packets, 1);
        // Wrapping forward across u16::MAX is a valid new unit.
        ring.store(&fragment(u16::MAX, 0, 1, 1), now);
        ring.store(&fragment(0, 0, 1, 1), now);
        ring.store(&fragment(1, 0, 1, 1), now);
        assert_eq!(ring.stats().rejected_packets, 1);
        assert_eq!(ring.stats().stored_fragments, 4);
        assert_eq!(ring.serve(u16::MAX - 2, &[0], now).missed, 1);
        assert_eq!(ring.serve(0, &[0], now).missed, 0);
        assert_eq!(ring.serve(1, &[0], now).missed, 0);
    }

    #[test]
    fn a_changed_fragment_count_retires_the_unit() {
        let now = Instant::now();
        let mut ring = RetransmitRing::new();
        ring.store(&fragment(3, 0, 2, 1), now);
        ring.store(&fragment(3, 1, 4, 1), now);
        assert_eq!(ring.stats().rejected_packets, 1);
        assert_eq!(ring.stats().evicted_access_units, 1);
        assert_eq!(ring.serve(3, &[0], now).missed, 1);
    }

    #[test]
    fn age_and_unit_limits_evict_the_oldest_first() {
        let now = Instant::now();
        let mut ring = RetransmitRing::with_limits(Duration::from_millis(250), 3, 1 << 20);
        for au in 0..3 {
            ring.store(&fragment(au, 0, 1, au as u8), now);
        }
        ring.store(&fragment(3, 0, 1, 3), now);
        assert_eq!(ring.serve(0, &[0], now).missed, 1, "unit cap evicts AU 0");
        assert_eq!(ring.serve(3, &[0], now).missed, 0);
        assert_eq!(ring.stats().evicted_access_units, 1);
        let later = now + Duration::from_millis(251);
        ring.store(&fragment(4, 0, 1, 4), later);
        assert_eq!(
            ring.serve(1, &[0], later).missed,
            1,
            "250ms age evicts AU 1-3"
        );
        assert_eq!(ring.serve(4, &[0], later).missed, 0);
    }

    #[test]
    fn byte_cap_bounds_retained_memory() {
        let now = Instant::now();
        let mut ring = RetransmitRing::with_limits(Duration::from_secs(10), 32, 100);
        for au in 0..6 {
            ring.store(&fragment(au, 0, 1, au as u8), now);
        }
        // Each packet is 18 bytes: five fit, so storing the sixth evicts AU 0.
        assert_eq!(ring.serve(0, &[0], now).missed, 1);
        assert_eq!(ring.serve(1, &[0], now).missed, 0);
        assert_eq!(ring.serve(5, &[0], now).missed, 0);
    }

    #[test]
    fn a_unit_is_served_at_most_twice_and_misses_are_counted() {
        let now = Instant::now();
        let mut ring = RetransmitRing::new();
        ring.store(&fragment(5, 0, 3, 1), now);
        let first = ring.serve(5, &[0, 1, 7], now);
        assert_eq!(first.packets.len(), 1);
        assert_eq!(first.missed, 2);
        assert_eq!(ring.serve(5, &[0], now).packets.len(), 1);
        let third = ring.serve(5, &[0], now);
        assert!(third.packets.is_empty());
        assert_eq!(third.missed, 1);
        assert_eq!(ring.stats().served_fragments, 2);
        assert_eq!(ring.stats().missed_fragments, 3);
    }
}
