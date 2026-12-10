//! Host-side FEC grouping for already-fragmented media access units.

use crate::wire;

const DATA_SHARDS_PER_GROUP: usize = 8;

/// Parity shards a full eight-fragment group carries unless the adaptive
/// controller asks for more.
pub const DEFAULT_FULL_GROUP_PARITY: usize = 2;

/// Build parity datagrams for an AU's media payload fragments. The group
/// metadata keeps the AU and fragment base explicit, so an AU larger than
/// eight fragments can be recovered in independent bounded groups.
pub fn parity_datagrams_for_payloads(
    au_id: u16,
    host_wall_ms: u64,
    fragments: &[Vec<u8>],
) -> Vec<Vec<u8>> {
    parity_datagrams_for_payloads_with_parity(
        au_id,
        host_wall_ms,
        fragments,
        DEFAULT_FULL_GROUP_PARITY,
    )
}

/// Same, with the adaptive parity level for full groups (2 to 4). Short tail
/// groups never emit more than `k - 1` shards, so the wire stays decodable by
/// a viewer that allocated four parity slots per group.
pub fn parity_datagrams_for_payloads_with_parity(
    au_id: u16,
    host_wall_ms: u64,
    fragments: &[Vec<u8>],
    full_group_parity: usize,
) -> Vec<Vec<u8>> {
    let fragment_count = fragments.len();
    let mut output = Vec::new();
    for (base, group) in fragments.chunks(DATA_SHARDS_PER_GROUP).enumerate() {
        let full = group.len() == DATA_SHARDS_PER_GROUP;
        // A one-fragment tail carries no parity at all.
        let encoded = if full {
            fec_core::encode_group_with_parity(group, full_group_parity)
        } else {
            fec_core::encode_group(group)
        };
        let Ok(encoded) = encoded else {
            return Vec::new();
        };
        output.extend(wire::parity_datagrams_for_group(
            au_id,
            encoded.k as u8,
            (base * DATA_SHARDS_PER_GROUP) as u16,
            fragment_count as u16,
            host_wall_ms,
            &encoded.parity,
        ));
    }
    output
}

/// Convert the existing `G` datagrams into the payload shape used by the FEC
/// core, then emit `P` datagrams. Malformed media datagrams fail closed.
pub fn parity_datagrams_for_media(
    au_id: u16,
    host_wall_ms: u64,
    datagrams: &[Vec<u8>],
) -> Vec<Vec<u8>> {
    parity_datagrams_for_media_with_parity(
        au_id,
        host_wall_ms,
        datagrams,
        DEFAULT_FULL_GROUP_PARITY,
    )
}

pub fn parity_datagrams_for_media_with_parity(
    au_id: u16,
    host_wall_ms: u64,
    datagrams: &[Vec<u8>],
    full_group_parity: usize,
) -> Vec<Vec<u8>> {
    let payloads = datagrams
        .iter()
        .map(|datagram| {
            let header = if datagram.get(7..9) == Some(b"L2") {
                wire::FRAME_HEADER_V2_LEN
            } else if datagram.get(7..9) == Some(b"LT") {
                wire::FRAME_HEADER_V1_LEN
            } else {
                return None;
            };
            datagram.get(header..).map(<[u8]>::to_vec)
        })
        .collect::<Option<Vec<_>>>();
    let Some(payloads) = payloads else {
        return Vec::new();
    };
    parity_datagrams_for_payloads_with_parity(au_id, host_wall_ms, &payloads, full_group_parity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_eight_fragments_and_preserves_au_identity() {
        let fragments = (0..9)
            .map(|index| vec![index as u8; 500])
            .collect::<Vec<_>>();
        let parity = parity_datagrams_for_payloads(77, 1_000, &fragments);
        assert_eq!(parity.len(), 2);
        assert!(parity
            .iter()
            .all(|datagram| datagram.len() <= wire::MAX_DATAGRAM));
        assert_eq!(parity[0][0], b'P');
        assert_eq!(u16::from_le_bytes([parity[0][1], parity[0][2]]), 77);
        assert_eq!(parity[0][3], 8);
        assert_eq!(u16::from_be_bytes([parity[0][5], parity[0][6]]), 0);
        assert_eq!(u16::from_be_bytes([parity[0][7], parity[0][8]]), 9);
    }

    #[test]
    fn adaptive_parity_adds_rows_to_full_groups_only_and_stays_recoverable() {
        let fragments = (0..9)
            .map(|index| vec![index as u8 + 1; 500])
            .collect::<Vec<_>>();
        // Four rows for the full group, none for the single-fragment tail.
        let parity = parity_datagrams_for_payloads_with_parity(5, 7, &fragments, 4);
        assert_eq!(parity.len(), 4);
        assert!(parity
            .iter()
            .enumerate()
            .all(|(index, datagram)| datagram[3] == 8 && datagram[4] == index as u8));
        assert!(parity
            .iter()
            .all(|datagram| datagram.len() <= wire::MAX_DATAGRAM));
        // A viewer with four parity slots recovers any four erased shards.
        // Its data slots hold the packed (length-prefixed) shards.
        let packed = fec_core::encode_group_with_parity(&fragments[..8], 4).unwrap();
        let mut received: Vec<Option<Vec<u8>>> = packed.data.into_iter().map(Some).collect();
        for slot in received.iter_mut().take(4) {
            *slot = None;
        }
        received.extend(
            parity
                .iter()
                .map(|datagram| Some(datagram[wire::PARITY_HEADER..].to_vec())),
        );
        let decoded = fec_core::decode_group_with_max_parity(received, 8, 502, 4).unwrap();
        assert_eq!(decoded, fragments[..8]);
        assert_eq!(
            parity.iter().map(|d| d[4]).collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
        assert_eq!(
            parity_datagrams_for_media_with_parity(5, 7, &[], 4).len(),
            0
        );
    }
}
