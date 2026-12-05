use leftcar_viewer::media_datagram::*;
use std::{collections::VecDeque, time::Instant};

#[derive(Default)]
pub(crate) struct Assembly {
    parts: FrameReassembler,
    order: CompletedFrameSequencer,
    fec: VecDeque<((u16, u16), FecGroup)>,
    completed: CompletedFecGroups,
    nack: NackRequester,
}
impl Assembly {
    fn group(&mut self, id: u16, base: u16, count: u16, k: u8) -> Option<&mut FecGroup> {
        let key = (id, base);
        if self.completed.contains(&key) || self.parts.recently_completed_contains(id) {
            return None;
        }
        if let Some(i) = self.fec.iter().position(|x| x.0 == key) {
            return Some(&mut self.fec[i].1);
        }
        let group = FecGroup::new(id, k, base, count)?;
        if self.fec.len() == MAX_ACTIVE_FEC_GROUPS {
            self.fec.pop_front();
        }
        self.fec.push_back((key, group));
        Some(&mut self.fec.back_mut()?.1)
    }
    pub fn set_codec(&mut self, codec: viewer_decoder::VideoCodec) {
        self.order.set_codec(codec);
    }
    pub fn incomplete(&self) -> u32 {
        self.parts.incomplete_evictions().min(u64::from(u32::MAX)) as u32
    }
    pub fn packet(&mut self, packet: &[u8], rtt: Option<u64>) -> Vec<ReassembledFrame> {
        self.order.configure_nack_grace(true, rtt);
        let mut ready = Vec::new();
        let (key, restored) = if let Some(f) = parse_fragment(packet) {
            let base = f.index / 8 * 8;
            let k = (f.count - base).min(8) as u8;
            let restored = self
                .group(f.id, base, f.count, k)
                .and_then(|g| g.push_data_and_restore(f));
            self.push(f, &mut ready);
            ((f.id, base), restored)
        } else if let Some(p) = parse_parity(packet) {
            (
                (p.id, p.base),
                self.group(p.id, p.base, p.total, p.k)
                    .and_then(|g| g.push_parity_and_restore(p)),
            )
        } else {
            return ready;
        };
        if let Some(parts) = restored {
            for f in parts {
                self.push(
                    FrameFragment {
                        index: f.index,
                        count: f.count,
                        id: f.id,
                        capture_wall_ms: f.capture_wall_ms,
                        encode_wall_ms: f.encode_wall_ms,
                        send_wall_ms: f.send_wall_ms,
                        payload: &f.payload,
                    },
                    &mut ready,
                );
            }
        }
        if let Some(i) = self
            .fec
            .iter()
            .position(|(k, g)| *k == key && g.is_complete())
        {
            self.fec.remove(i);
            self.completed.remember(key);
        }
        ready
    }
    fn push(&mut self, fragment: FrameFragment<'_>, ready: &mut Vec<ReassembledFrame>) {
        if let Some(f) = self.parts.push(fragment) {
            ready.extend(self.order.push_reassembled(f, &self.parts));
        }
    }
    pub fn tick(
        &mut self,
        rtt: Option<u64>,
        send: impl FnMut(&[u8]),
    ) -> (u64, Vec<ReassembledFrame>) {
        let sent = tick_nack_requester(
            &mut self.nack,
            &mut self.order,
            &self.parts,
            false,
            rtt,
            Instant::now(),
            send,
        )
        .sent_messages;
        (sent, self.order.drain_expired())
    }
}
