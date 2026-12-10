//! Platform-neutral Leftcar UDP media and remote-input wire helpers.
//!
//! Both native host implementations use the same MTU, timestamps, nonce
//! authentication and reliable input sequencing. Keeping those rules here
//! prevents a Windows host from subtly diverging from the macOS shim.

pub const MAX_DATAGRAM: usize = 1_400;
pub const REMOTE_DATAGRAM: usize = 1_200;

/// Plaintext budget; leaves room for AEAD and IPv6/UDP within a 1280 MTU.
/// Match the macOS sender. Unknown routes use the conservative budget.
pub fn media_plaintext_limit(peer: Option<std::net::IpAddr>) -> usize {
    match peer {
        Some(std::net::IpAddr::V4(ip))
            if ip.is_private() || ip.is_loopback() || ip.is_link_local() =>
        {
            MAX_DATAGRAM
        }
        _ => REMOTE_DATAGRAM,
    }
}
/// Legacy `LT` frame header length.
pub const FRAME_HEADER_V1_LEN: usize = 17;
/// Current `L2` frame header length.
pub const FRAME_HEADER_V2_LEN: usize = 33;
const MEDIA_HEADER: usize = FRAME_HEADER_V1_LEN;
// Keep the legacy host inside the Android receiver's V2 payload stride. This
// lets both wire versions share one bounded contiguous reassembly layout.
pub const MAX_MEDIA_PAYLOAD: usize = MAX_DATAGRAM - FRAME_HEADER_V2_LEN;
pub const PARITY_HEADER: usize = 19;

/// Seal exactly one existing media packet; TCP prefixes the sealed length.
pub fn seal_media_packet(
    tx: &secure_channel::DatagramSealer,
    packet: &[u8],
    tcp: bool,
) -> std::io::Result<Vec<u8>> {
    if packet.is_empty() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let sealed = tx
        .seal(packet)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    if tcp {
        Ok([&(sealed.len() as u32).to_be_bytes()[..], &sealed].concat())
    } else {
        Ok(sealed)
    }
}
/// Preserve callers' plaintext completeness contract without hiding short
/// encrypted submissions. A local success is not delivery acknowledgement.
pub fn complete_plaintext_send(
    plaintext: usize,
    wire: usize,
    submitted: usize,
) -> std::io::Result<usize> {
    if submitted != wire {
        return Err(std::io::Error::new(
            std::io::ErrorKind::WriteZero,
            format!("partial sealed media submission: {submitted}/{wire}"),
        ));
    }
    Ok(plaintext)
}

#[derive(Debug, Clone, PartialEq)]
pub enum InputEvent {
    PointerMove {
        x: u16,
        y: u16,
        buttons: u32,
        /// 스타일러스 압력(0.0-1.0). 없으면 None — 와이어 길이로 구분한다
        /// (18/22바이트 move, 20/24바이트 button).
        pressure: Option<f32>,
    },
    PointerButton {
        x: u16,
        y: u16,
        button: u8,
        down: bool,
        buttons: u32,
        pressure: Option<f32>,
    },
    Scroll {
        horizontal_milli: i32,
        vertical_milli: i32,
    },
    Key {
        key_code: u16,
        scan_code: u16,
        meta_state: u32,
        down: bool,
        repeat: u16,
    },
    /// Committed IME text: raw UTF-8 after the 10-byte header, length implied
    /// by the datagram size. Senders must keep one event inside the control
    /// socket's 512-byte receive buffer.
    Text {
        text: String,
    },
    ReleaseAll,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InputDecision {
    Ignore,
    Apply(InputEvent),
    ApplyAndAck { sequence: u32, event: InputEvent },
    AckDuplicate(u32),
}

#[derive(Default)]
pub struct InputSequencer {
    last_reliable: u32,
    last_pointer: u32,
}

impl InputSequencer {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn accept(&mut self, message: &[u8]) -> InputDecision {
        if message.len() < 10 || &message[..4] != b"LCI1" {
            return InputDecision::Ignore;
        }
        let sequence = u32::from_be_bytes(message[4..8].try_into().unwrap());
        let kind = message[8];
        let reliable = message[9] & 1 == 1;

        if !reliable {
            if kind != 1 || !is_newer(sequence, self.last_pointer) {
                return InputDecision::Ignore;
            }
            // 18바이트 = 압력 없음(구형 뷰어), 22바이트 = 스타일러스 압력.
            let pressure = match message.len() {
                18 => None,
                22 => Some(read_f32(message, 18)),
                _ => return InputDecision::Ignore,
            };
            self.last_pointer = sequence;
            return InputDecision::Apply(InputEvent::PointerMove {
                x: read_u16(message, 10),
                y: read_u16(message, 12),
                buttons: read_u32(message, 14),
                pressure,
            });
        }

        if sequence == self.last_reliable {
            return InputDecision::AckDuplicate(sequence);
        }
        // ReleaseAll is a fail-safe and may jump over one lost transition.
        if kind == 5 {
            if message.len() != 10 || !is_newer(sequence, self.last_reliable) {
                return InputDecision::Ignore;
            }
            self.last_reliable = sequence;
            return InputDecision::ApplyAndAck {
                sequence,
                event: InputEvent::ReleaseAll,
            };
        }
        if sequence != self.last_reliable.wrapping_add(1) {
            return InputDecision::Ignore;
        }
        let event = match kind {
            2 => {
                // 20바이트 = 압력 없음(구형 뷰어), 24바이트 = 스타일러스 압력.
                let pressure = match message.len() {
                    20 => None,
                    24 => Some(read_f32(message, 20)),
                    _ => return InputDecision::Ignore,
                };
                InputEvent::PointerButton {
                    x: read_u16(message, 10),
                    y: read_u16(message, 12),
                    button: message[14],
                    down: message[15] != 0,
                    buttons: read_u32(message, 16),
                    pressure,
                }
            }
            3 if message.len() == 18 => InputEvent::Scroll {
                horizontal_milli: read_i32(message, 10),
                vertical_milli: read_i32(message, 14),
            },
            4 if message.len() == 21 => InputEvent::Key {
                key_code: read_u16(message, 10),
                scan_code: read_u16(message, 12),
                meta_state: read_u32(message, 14),
                down: message[18] != 0,
                repeat: read_u16(message, 19),
            },
            // IME text: variable-length UTF-8 payload. Malformed bytes come
            // only from a hostile or broken viewer, so they are dropped
            // without an ack exactly like a wrong-length key event.
            6 if message.len() > 10 => {
                let Ok(text) = std::str::from_utf8(&message[10..]) else {
                    return InputDecision::Ignore;
                };
                InputEvent::Text {
                    text: text.to_owned(),
                }
            }
            _ => return InputDecision::Ignore,
        };
        self.last_reliable = sequence;
        InputDecision::ApplyAndAck { sequence, event }
    }
}

fn is_newer(candidate: u32, previous: u32) -> bool {
    candidate.wrapping_sub(previous) as i32 > 0
}

fn read_u16(data: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes(data[offset..offset + 2].try_into().unwrap())
}

fn read_u32(data: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(data[offset..offset + 4].try_into().unwrap())
}

fn read_f32(message: &[u8], at: usize) -> f32 {
    f32::from_bits(read_u32(message, at))
}

fn read_i32(data: &[u8], offset: usize) -> i32 {
    i32::from_be_bytes(data[offset..offset + 4].try_into().unwrap())
}

/// `LCH1 ‖ nonce` challenge body. It is sent AEAD-sealed (media-path key);
/// the random nonce gives the reachability proof freshness, and possession of
/// the key — not the nonce — is what authenticates every later datagram.
pub fn challenge(nonce: &[u8]) -> Vec<u8> {
    [b"LCH1".as_slice(), nonce].concat()
}

/// Reliable-input acknowledgement. The sealed frame authenticates it; there
/// is no plaintext token suffix.
pub fn input_ack(sequence: u32, enabled: bool) -> Vec<u8> {
    let mut ack = Vec::with_capacity(9);
    ack.extend_from_slice(b"LCA1");
    ack.extend_from_slice(&sequence.to_be_bytes());
    ack.push(u8::from(enabled));
    ack
}

/// Host → viewer termination reason codes (LCT1). These mirror
/// `TERMINATION_REASON_*` in the Android viewer's input_protocol.rs; keep the
/// two lists in sync.
pub const TERMINATION_HEALTH: u8 = 1;
pub const TERMINATION_FORCED: u8 = 2;
pub const TERMINATION_STOPPED: u8 = 3;

/// Authenticated session-termination notice. The viewer stops rendering and
/// closes its window when it receives one instead of timing out on its own.
pub fn termination(reason: u8) -> Vec<u8> {
    let mut notice = Vec::with_capacity(5);
    notice.extend_from_slice(b"LCT1");
    notice.push(reason);
    notice
}

/// Fragment an Annex-B H.264 access unit using the exact Android viewer wire
/// envelope: `G | fragment index/count | AU id LE | LT | wall ms | payload`.
pub fn media_datagrams(au_id: u16, host_wall_ms: u64, annex_b: &[u8]) -> Vec<Vec<u8>> {
    media_datagrams_with_limit(au_id, host_wall_ms, annex_b, MAX_DATAGRAM)
}

pub fn media_datagrams_with_limit(
    au_id: u16,
    host_wall_ms: u64,
    annex_b: &[u8],
    plaintext_limit: usize,
) -> Vec<Vec<u8>> {
    let payload_limit = plaintext_limit.clamp(REMOTE_DATAGRAM, MAX_DATAGRAM) - FRAME_HEADER_V2_LEN;
    let count = annex_b.len().div_ceil(payload_limit).max(1);
    if count > u16::MAX as usize {
        return Vec::new();
    }
    (0..count)
        .map(|index| {
            let start = index * payload_limit;
            let end = annex_b.len().min(start + payload_limit);
            let mut datagram = Vec::with_capacity(MEDIA_HEADER + end - start);
            datagram.push(b'G');
            datagram.extend_from_slice(&(index as u16).to_be_bytes());
            datagram.extend_from_slice(&(count as u16).to_be_bytes());
            datagram.extend_from_slice(&au_id.to_le_bytes());
            datagram.extend_from_slice(b"LT");
            datagram.extend_from_slice(&host_wall_ms.to_be_bytes());
            datagram.extend_from_slice(&annex_b[start..end]);
            datagram
        })
        .collect()
}

/// Parity envelope: `P | AU id LE | k | parity index | base BE | total BE |
/// LT | wall ms BE | fixed-width RS shard`. `base` identifies the first
/// fragment covered by a bounded group within a larger access unit.
pub fn parity_datagrams_for_group(
    au_id: u16,
    k: u8,
    base: u16,
    total_fragments: u16,
    host_wall_ms: u64,
    parity_shards: &[Vec<u8>],
) -> Vec<Vec<u8>> {
    parity_shards
        .iter()
        .enumerate()
        .filter_map(|(index, shard)| {
            let mut datagram = Vec::with_capacity(PARITY_HEADER + shard.len());
            datagram.push(b'P');
            datagram.extend_from_slice(&au_id.to_le_bytes());
            datagram.push(k);
            datagram.push(u8::try_from(index).ok()?);
            datagram.extend_from_slice(&base.to_be_bytes());
            datagram.extend_from_slice(&total_fragments.to_be_bytes());
            datagram.extend_from_slice(b"LT");
            datagram.extend_from_slice(&host_wall_ms.to_be_bytes());
            datagram.extend_from_slice(shard);
            (datagram.len() <= MAX_DATAGRAM).then_some(datagram)
        })
        .collect()
}

pub fn config_datagram(parameter_sets: &[Vec<u8>]) -> Option<Vec<u8>> {
    if parameter_sets.is_empty() {
        return None;
    }
    let mut out = Vec::from(b"CFG".as_slice());
    for parameter_set in parameter_sets {
        let length = u32::try_from(parameter_set.len().checked_add(4)?).ok()?;
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(parameter_set);
    }
    Some(out)
}

/// Codec of one media session. The id is the `CF2` tag the viewer decodes;
/// the legacy `CFG` packet is always H.264.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    Hevc,
}

impl VideoCodec {
    pub const fn id(self) -> u8 {
        match self {
            Self::H264 => 1,
            Self::Hevc => 2,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::Hevc => "hevc",
        }
    }

    /// Parameter sets in codec order (SPS/PPS, or VPS/SPS/PPS), without
    /// start codes, exactly as the configuration datagram carries them.
    pub fn parameter_sets(self, annex_b: &[u8]) -> Vec<Vec<u8>> {
        annex_b_nals(annex_b)
            .filter(|nal| self.is_parameter_set(nal))
            .map(<[u8]>::to_vec)
            .collect()
    }

    fn is_parameter_set(self, nal: &[u8]) -> bool {
        match self {
            Self::H264 => nal
                .first()
                .is_some_and(|byte| byte & 0x1f == 7 || byte & 0x1f == 8),
            Self::Hevc => hevc_nal_type(nal).is_some_and(|kind| matches!(kind, 32..=34)),
        }
    }

    /// True when the access unit decodes without any earlier reference
    /// (H.264 IDR, HEVC IRAP). An all-intra P/I picture is not random access:
    /// the viewer gates recovery on this same test.
    pub fn random_access(self, annex_b: &[u8]) -> bool {
        annex_b_nals(annex_b).any(|nal| match self {
            Self::H264 => nal.first().is_some_and(|byte| byte & 0x1f == 5),
            Self::Hevc => hevc_nal_type(nal).is_some_and(|kind| matches!(kind, 19..=21)),
        })
    }
}

/// HEVC NAL type: bits 1..6 of the two-byte NAL header.
fn hevc_nal_type(nal: &[u8]) -> Option<u8> {
    nal.first().map(|byte| (byte >> 1) & 0x3f)
}

/// Legacy H.264 `CFG` for H.264 (older viewers and the Windows path), the
/// codec-tagged `CF2 | id` packet for anything else.
pub fn codec_config_datagram(codec: VideoCodec, parameter_sets: &[Vec<u8>]) -> Option<Vec<u8>> {
    match codec {
        VideoCodec::H264 => config_datagram(parameter_sets),
        VideoCodec::Hevc => {
            if parameter_sets.is_empty() {
                return None;
            }
            let mut out = config_datagram(parameter_sets)?;
            out.splice(..3, [b'C', b'F', b'2', codec.id()]);
            Some(out)
        }
    }
}

/// `LSI1 | flags`: host → viewer session capabilities sent after the codec
/// configuration. Viewers that predate it ignore the unknown prefix.
pub const SESSION_INFO_INTRA_REFRESH: u8 = 1;

pub fn session_info_datagram(flags: u8) -> Vec<u8> {
    vec![b'L', b'S', b'I', b'1', flags]
}

/// `NAK | au_id LE | count | count × fragment_index LE` — the viewer's
/// selective-retransmit request. Malformed or oversized bodies are `None`
/// and must be skipped silently.
pub const MAX_NACK_FRAGMENTS: usize = 20;

pub fn parse_nack_request(body: &[u8]) -> Option<(u16, Vec<u16>)> {
    if body.len() < 6 || &body[..3] != b"NAK" {
        return None;
    }
    let au_id = u16::from_le_bytes(body[3..5].try_into().ok()?);
    let count = usize::from(body[5]);
    if count == 0 || count > MAX_NACK_FRAGMENTS || body.len() < 6 + 2 * count {
        return None;
    }
    let indexes = (0..count)
        .map(|index| u16::from_le_bytes(body[6 + 2 * index..8 + 2 * index].try_into().unwrap()))
        .collect();
    Some((au_id, indexes))
}

/// Annex-B access unit from any encoder: H.264 (possibly AVCC from the
/// Windows transform) or HEVC (already Annex-B).
pub fn normalize_annexb(sample: &[u8]) -> Option<Vec<u8>> {
    normalize_h264(sample)
}

/// Accept either Annex-B or four-byte AVCC length-prefixed H.264 from a Media
/// Foundation transform and normalize it for the Android MediaCodec path.
pub fn normalize_h264(sample: &[u8]) -> Option<Vec<u8>> {
    if sample.starts_with(&[0, 0, 0, 1]) || sample.starts_with(&[0, 0, 1]) {
        return Some(sample.to_vec());
    }
    let mut offset = 0usize;
    let mut out = Vec::with_capacity(sample.len() + 16);
    while offset < sample.len() {
        if sample.len() - offset < 4 {
            return None;
        }
        let length = u32::from_be_bytes(sample[offset..offset + 4].try_into().unwrap()) as usize;
        offset += 4;
        if length == 0 || offset.checked_add(length)? > sample.len() {
            return None;
        }
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&sample[offset..offset + length]);
        offset += length;
    }
    (!out.is_empty()).then_some(out)
}

pub fn h264_parameter_sets(annex_b: &[u8]) -> Vec<Vec<u8>> {
    VideoCodec::H264.parameter_sets(annex_b)
}

pub fn avcc_parameter_sets(bytes: &[u8]) -> Option<Vec<Vec<u8>>> {
    if bytes.len() < 7 || bytes[0] != 1 {
        return None;
    }
    let mut offset = 6;
    let sps_count = bytes[5] & 0x1f;
    let mut output = Vec::new();
    for _ in 0..sps_count {
        let length = usize::from(u16::from_be_bytes(
            bytes.get(offset..offset + 2)?.try_into().ok()?,
        ));
        offset += 2;
        output.push(bytes.get(offset..offset + length)?.to_vec());
        offset += length;
    }
    let pps_count = *bytes.get(offset)?;
    offset += 1;
    for _ in 0..pps_count {
        let length = usize::from(u16::from_be_bytes(
            bytes.get(offset..offset + 2)?.try_into().ok()?,
        ));
        offset += 2;
        output.push(bytes.get(offset..offset + length)?.to_vec());
        offset += length;
    }
    (!output.is_empty()).then_some(output)
}

fn annex_b_nals(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut starts = Vec::new();
    let mut offset = 0;
    while offset + 3 <= data.len() {
        let prefix = if data[offset..].starts_with(&[0, 0, 0, 1]) {
            4
        } else if data[offset..].starts_with(&[0, 0, 1]) {
            3
        } else {
            offset += 1;
            continue;
        };
        starts.push((offset, prefix));
        offset += prefix;
    }
    let nals = starts
        .iter()
        .enumerate()
        .filter_map(|(index, (start, prefix))| {
            let end = if index + 1 < starts.len() {
                starts[index + 1].0
            } else {
                data.len()
            };
            (start + prefix < end).then_some(&data[start + prefix..end])
        })
        .collect::<Vec<_>>();
    nals.into_iter()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_packet_preserves_plaintext_contract_and_rejects_short_submission() {
        let tx = secure_channel::DatagramSealer::new([3; 32]);
        for tcp in [false, true] {
            let envelope = seal_media_packet(&tx, &[7; 1384], tcp).unwrap();
            assert_eq!(envelope.len(), if tcp { 1412 } else { 1408 });
            if tcp {
                assert_eq!(&envelope[..4], &1408u32.to_be_bytes());
            }
            assert_eq!(
                complete_plaintext_send(1384, envelope.len(), envelope.len()).unwrap(),
                1384
            );
            assert!(complete_plaintext_send(1384, envelope.len(), envelope.len() - 1).is_err());
        }
        assert!(seal_media_packet(&tx, &[], false).is_err());
        assert!(seal_media_packet(&tx, &vec![0; 65_537], true).is_err());
    }

    #[test]
    fn remote_media_and_parity_fit_encrypted_tunnel_mtu() {
        for address in ["100.64.0.0", "100.127.255.255", "8.8.8.8", "2001:db8::1"] {
            let limit = media_plaintext_limit(Some(address.parse().unwrap()));
            assert_eq!(limit, REMOTE_DATAGRAM);
            for size in [1, 1167, 1168, 16_000, 128 * 1024] {
                let au = vec![0x55; size];
                let packets = media_datagrams_with_limit(7, 99, &au, limit);
                assert_eq!(
                    packets
                        .iter()
                        .flat_map(|p| p[17..].iter().copied())
                        .collect::<Vec<_>>(),
                    au
                );
                let parity = crate::fec::parity_datagrams_for_media(7, 99, &packets);
                if packets.len() > 1 {
                    assert!(!parity.is_empty());
                }
                let sealer = secure_channel::DatagramSealer::new([7; 32]);
                for packet in packets.iter().chain(&parity) {
                    assert!(packet.len() <= limit);
                    assert!(seal_media_packet(&sealer, packet, false).unwrap().len() + 48 <= 1280);
                }
            }
        }
        for address in [
            "10.0.0.1",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "127.0.0.1",
            "169.254.1.1",
        ] {
            assert_eq!(
                media_plaintext_limit(Some(address.parse().unwrap())),
                MAX_DATAGRAM
            );
        }
        for address in [
            "172.15.255.255",
            "172.32.0.0",
            "100.63.255.255",
            "100.128.0.0",
        ] {
            assert_eq!(
                media_plaintext_limit(Some(address.parse().unwrap())),
                REMOTE_DATAGRAM
            );
        }
        assert_eq!(media_plaintext_limit(None), REMOTE_DATAGRAM);
    }

    #[test]
    fn lan_media_datagram_budget_stays_below_ethernet_mtu() {
        assert_eq!(MAX_DATAGRAM, 1_400);
        assert_eq!(MAX_MEDIA_PAYLOAD, 1_367);
        const { assert!(MAX_DATAGRAM + 28 <= 1_500) }
    }

    #[test]
    fn media_fragments_stay_under_mtu_and_preserve_au() {
        let access_unit = vec![0x55; 3_000];
        let datagrams = media_datagrams(0x1234, 99, &access_unit);
        assert_eq!(datagrams.len(), 3);
        assert!(datagrams.iter().all(|packet| packet.len() <= MAX_DATAGRAM));
        assert_eq!(&datagrams[0][5..7], &0x1234u16.to_le_bytes());
        assert_eq!(
            datagrams
                .iter()
                .flat_map(|packet| packet[17..].to_vec())
                .collect::<Vec<_>>(),
            access_unit
        );
    }

    #[test]
    fn parity_datagrams_stay_under_mtu_and_carry_group_identity() {
        let shards = vec![vec![9u8; 500], vec![8u8; 500]];
        let datagrams = parity_datagrams_for_group(77, 8, 0, 8, 1_000, &shards);
        assert_eq!(datagrams.len(), 2);
        for (index, datagram) in datagrams.iter().enumerate() {
            assert!(datagram.len() <= MAX_DATAGRAM);
            assert_eq!(datagram[0], b'P');
            assert_eq!(u16::from_le_bytes([datagram[1], datagram[2]]), 77);
            assert_eq!(datagram[3], 8);
            assert_eq!(datagram[4] as usize, index);
        }
    }

    #[test]
    fn reliable_input_is_ordered_and_duplicate_is_acked() {
        let mut sequencer = InputSequencer::default();
        let mut packet = Vec::from(b"LCI1".as_slice());
        packet.extend_from_slice(&1u32.to_be_bytes());
        packet.extend_from_slice(&[2, 1]);
        packet.extend_from_slice(&10u16.to_be_bytes());
        packet.extend_from_slice(&20u16.to_be_bytes());
        packet.extend_from_slice(&[1, 1]);
        packet.extend_from_slice(&1u32.to_be_bytes());
        assert!(matches!(
            sequencer.accept(&packet),
            InputDecision::ApplyAndAck { sequence: 1, .. }
        ));
        assert_eq!(sequencer.accept(&packet), InputDecision::AckDuplicate(1));
        packet[7] = 3;
        assert_eq!(sequencer.accept(&packet), InputDecision::Ignore);
    }

    #[test]
    fn stylus_pressure_decodes_by_wire_length() {
        // move(kind 1, unreliable): 18바이트 = 압력 없음, 22바이트 = 압력.
        let mut move_plain = Vec::from(b"LCI1".as_slice());
        move_plain.extend_from_slice(&1u32.to_be_bytes());
        move_plain.extend_from_slice(&[1, 0]);
        move_plain.extend_from_slice(&10u16.to_be_bytes());
        move_plain.extend_from_slice(&20u16.to_be_bytes());
        move_plain.extend_from_slice(&1u32.to_be_bytes());
        let mut move_stylus = move_plain.clone();
        move_stylus.extend_from_slice(&0.5f32.to_be_bytes());

        match InputSequencer::default().accept(&move_plain) {
            InputDecision::Apply(InputEvent::PointerMove { pressure: None, .. }) => {}
            other => panic!("plain move must decode without pressure: {other:?}"),
        }
        match InputSequencer::default().accept(&move_stylus) {
            InputDecision::Apply(InputEvent::PointerMove {
                pressure: Some(value),
                ..
            }) => assert_eq!(value, 0.5),
            other => panic!("stylus move must carry pressure: {other:?}"),
        }

        // button(kind 2, reliable): 20바이트 = 압력 없음, 24바이트 = 압력.
        let mut button_plain = Vec::from(b"LCI1".as_slice());
        button_plain.extend_from_slice(&1u32.to_be_bytes());
        button_plain.extend_from_slice(&[2, 1]);
        button_plain.extend_from_slice(&10u16.to_be_bytes());
        button_plain.extend_from_slice(&20u16.to_be_bytes());
        button_plain.extend_from_slice(&[1, 1]);
        button_plain.extend_from_slice(&1u32.to_be_bytes());
        let mut button_stylus = button_plain.clone();
        button_stylus.extend_from_slice(&0.75f32.to_be_bytes());

        match InputSequencer::default().accept(&button_plain) {
            InputDecision::ApplyAndAck {
                event: InputEvent::PointerButton { pressure: None, .. },
                ..
            } => {}
            other => panic!("plain button must decode without pressure: {other:?}"),
        }
        match InputSequencer::default().accept(&button_stylus) {
            InputDecision::ApplyAndAck {
                event:
                    InputEvent::PointerButton {
                        pressure: Some(value),
                        ..
                    },
                ..
            } => assert_eq!(value, 0.75),
            other => panic!("stylus button must carry pressure: {other:?}"),
        }
    }

    #[test]
    fn text_input_decodes_and_acks_like_other_reliable_events() {
        let mut sequencer = InputSequencer::default();
        let mut packet = Vec::from(b"LCI1".as_slice());
        packet.extend_from_slice(&1u32.to_be_bytes());
        packet.extend_from_slice(&[6, 1]);
        packet.extend_from_slice("가나2".as_bytes());
        let InputDecision::ApplyAndAck {
            sequence,
            event: InputEvent::Text { text },
        } = sequencer.accept(&packet)
        else {
            panic!("expected ApplyAndAck for a well-formed text event");
        };
        assert_eq!(sequence, 1);
        assert_eq!(text, "가나2");
        assert_eq!(sequencer.accept(&packet), InputDecision::AckDuplicate(1));
    }

    #[test]
    fn text_input_with_malformed_utf8_is_dropped_without_ack() {
        let mut sequencer = InputSequencer::default();
        let mut packet = Vec::from(b"LCI1".as_slice());
        packet.extend_from_slice(&1u32.to_be_bytes());
        packet.extend_from_slice(&[6, 1]);
        packet.extend_from_slice(&[0xff, 0xfe]);
        assert_eq!(sequencer.accept(&packet), InputDecision::Ignore);
        // An empty payload (header only) is not a text event either.
        let mut empty = Vec::from(b"LCI1".as_slice());
        empty.extend_from_slice(&1u32.to_be_bytes());
        empty.extend_from_slice(&[6, 1]);
        assert_eq!(sequencer.accept(&empty), InputDecision::Ignore);
    }

    #[test]
    fn input_ack_carries_the_current_host_permission_state() {
        let enabled = input_ack(7, true);
        assert_eq!(&enabled[..4], b"LCA1");
        assert_eq!(&enabled[4..8], &7u32.to_be_bytes());
        assert_eq!(enabled[8], 1);

        let disabled = input_ack(8, false);
        assert_eq!(disabled[8], 0);
        assert_eq!(disabled.len(), 9);
    }

    #[test]
    fn sealed_viewer_input_round_trips_through_host_parse() {
        // Media-path sealing wraps the whole input datagram. Host side: open
        // with the c2s opener, then run the plaintext through the sequencer.
        let key = [7u8; 32];
        let tx = secure_channel::DatagramSealer::new(key);
        let rx = secure_channel::DatagramSealer::new(key);
        let mut packet = Vec::from(b"LCI1".as_slice());
        packet.extend_from_slice(&1u32.to_be_bytes());
        packet.extend_from_slice(&[5, 1]);
        let sealed = tx.seal(&packet).unwrap();
        // Sealed frames add exactly counter + tag bytes over the plaintext.
        assert_eq!(sealed.len(), packet.len() + 24);
        let opened = rx.open(&sealed).unwrap();
        assert_eq!(opened, packet);
        assert!(matches!(
            InputSequencer::default().accept(&opened),
            InputDecision::ApplyAndAck { sequence: 1, .. }
        ));
        // A tampered or replayed datagram never reaches the wire parsers.
        assert_eq!(rx.open(&sealed), Err(secure_channel::OpenError::Replay));
        // A fresh (unseen) counter with a flipped Poly1305 tag byte must fail
        // authentication, not merely look like a replay.
        let fresh = tx.seal(&packet).unwrap();
        let mut tampered = fresh;
        tampered[9] ^= 1;
        assert_eq!(rx.open(&tampered), Err(secure_channel::OpenError::Auth));
    }

    #[test]
    fn sealed_reachability_challenge_round_trips() {
        // The host seals `LCH1+nonce`; the authenticated viewer echoes the
        // same plaintext under its own direction; the host compares plaintext.
        let key = [9u8; 32];
        let host_tx = secure_channel::DatagramSealer::new(key);
        let host_rx = secure_channel::DatagramSealer::new(key);
        let viewer_tx = secure_channel::DatagramSealer::new(key);
        let viewer_rx = secure_channel::DatagramSealer::new(key);
        let plaintext = challenge(b"nonce-32-bytes-long-aaaaaaaaaaaa!");
        let wire_challenge = host_tx.seal(&plaintext).unwrap();
        assert!(
            !wire_challenge.starts_with(b"LCH1"),
            "wire bytes are sealed"
        );
        let opened = viewer_rx.open(&wire_challenge).unwrap();
        assert_eq!(opened, plaintext);
        assert!(opened.starts_with(b"LCH1"));
        let echo = viewer_tx.seal(&opened).unwrap();
        assert_eq!(host_rx.open(&echo).unwrap(), plaintext);
    }

    #[test]
    fn termination_notice_matches_viewer_wire_format() {
        let notice = termination(TERMINATION_HEALTH);
        assert_eq!(&notice[..4], b"LCT1");
        assert_eq!(notice[4], TERMINATION_HEALTH);
        // The Android parser accepts exactly 5 bytes; a length drift would
        // silently drop every notice during a rolling upgrade.
        assert_eq!(notice.len(), 5);
    }

    #[test]
    fn avcc_is_normalized_and_parameter_sets_are_found() {
        let avcc = [0, 0, 0, 2, 0x67, 1, 0, 0, 0, 2, 0x68, 2];
        let annex_b = normalize_h264(&avcc).unwrap();
        assert_eq!(
            h264_parameter_sets(&annex_b),
            vec![vec![0x67, 1], vec![0x68, 2]]
        );
    }

    #[test]
    fn decoder_configuration_record_yields_sps_and_pps() {
        let avcc = [1, 100, 0, 31, 0xff, 0xe1, 0, 2, 0x67, 1, 1, 0, 2, 0x68, 2];
        assert_eq!(
            avcc_parameter_sets(&avcc),
            Some(vec![vec![0x67, 1], vec![0x68, 2]])
        );
    }

    fn hevc_au() -> Vec<u8> {
        let mut au = vec![0, 0, 0, 1, 0x40, 0x01, 0x0c]; // VPS (32)
        au.extend_from_slice(&[0, 0, 0, 1, 0x42, 0x01, 0x01, 0x60]); // SPS (33)
        au.extend_from_slice(&[0, 0, 0, 1, 0x44, 0x01, 0xc1]); // PPS (34)
        au.extend_from_slice(&[0, 0, 0, 1, 0x26, 0x01, 0xaf, 0x06, 0x00, 0x40, 0x00]); // IDR_W_RADL (19)
        au
    }

    #[test]
    fn hevc_configuration_carries_vps_sps_pps_under_the_cf2_tag() {
        let au = hevc_au();
        let sets = VideoCodec::Hevc.parameter_sets(&au);
        assert_eq!(
            sets.iter().map(|set| set[0] >> 1).collect::<Vec<_>>(),
            vec![32, 33, 34]
        );
        assert!(VideoCodec::Hevc.random_access(&au));
        assert!(!VideoCodec::H264.random_access(&au));
        let packet = codec_config_datagram(VideoCodec::Hevc, &sets).unwrap();
        assert_eq!(&packet[..4], b"CF2\x02");
        // Same length-prefixed start-code NAL layout as the legacy CFG body.
        assert_eq!(packet[4..], config_datagram(&sets).unwrap()[3..]);
    }

    #[test]
    fn h264_stays_on_the_legacy_cfg_packet_and_random_access_means_idr() {
        let au = vec![
            0, 0, 0, 1, 0x67, 0x42, 0, 0, 0, 1, 0x68, 0xce, 0, 0, 0, 1, 0x65, 0x88,
        ];
        let sets = VideoCodec::H264.parameter_sets(&au);
        assert_eq!(sets, vec![vec![0x67, 0x42], vec![0x68, 0xce]]);
        assert_eq!(
            codec_config_datagram(VideoCodec::H264, &sets),
            config_datagram(&sets)
        );
        assert!(VideoCodec::H264.random_access(&au));
        // A non-IDR all-intra picture (nal type 1) is not random access.
        assert!(!VideoCodec::H264.random_access(&[0, 0, 0, 1, 0x41, 0x9a, 0x22]));
        assert_eq!(codec_config_datagram(VideoCodec::Hevc, &[]), None);
    }

    #[test]
    fn session_info_and_nack_bodies_match_the_viewer_wire_format() {
        assert_eq!(
            session_info_datagram(SESSION_INFO_INTRA_REFRESH),
            b"LSI1\x01"
        );
        let mut body = b"NAK".to_vec();
        body.extend_from_slice(&0x0302u16.to_le_bytes());
        body.push(2);
        body.extend_from_slice(&7u16.to_le_bytes());
        body.extend_from_slice(&9u16.to_le_bytes());
        assert_eq!(parse_nack_request(&body), Some((0x0302, vec![7, 9])));
        // Trailing bytes are tolerated, as on the viewer's own parser.
        let mut padded = body.clone();
        padded.push(0);
        assert_eq!(parse_nack_request(&padded), Some((0x0302, vec![7, 9])));
        assert_eq!(parse_nack_request(&body[..body.len() - 1]), None);
        assert_eq!(parse_nack_request(b"IDR"), None);
        let mut too_many = b"NAK".to_vec();
        too_many.extend_from_slice(&[0, 0, (MAX_NACK_FRAGMENTS + 1) as u8]);
        assert_eq!(parse_nack_request(&too_many), None);
        let mut zero = b"NAK\0\0\0".to_vec();
        assert_eq!(parse_nack_request(&zero), None);
        zero.truncate(5);
        assert_eq!(parse_nack_request(&zero), None);
    }
}
