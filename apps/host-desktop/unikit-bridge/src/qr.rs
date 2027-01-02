use qrcode::{Color, QrCode};
use unikit_bridge::prelude::*;

const MAX_QR_PAYLOAD_BYTES: usize = 2048;

pub fn encode_qr_matrix(payload: &str) -> Result<(u32, String)> {
    let trimmed = payload.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_QR_PAYLOAD_BYTES {
        return Err(UnikitError::invalid_args("Invalid QR payload length"));
    }
    let code = QrCode::new(trimmed.as_bytes())
        .map_err(|error| UnikitError::invalid_args(format!("Cannot encode QR payload: {error}")))?;
    let size = code.width();
    let mut modules = String::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            modules.push(match code[(x, y)] {
                Color::Dark => '1',
                Color::Light => '0',
            });
        }
    }
    Ok((size as u32, modules))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_pairing_qr_into_square_bit_matrix() {
        let (size, modules) =
            encode_qr_matrix("leftcar://pair?host=192.168.1.24&port=7777&code=482913").unwrap();
        assert!(size >= 21);
        assert_eq!(modules.len(), (size * size) as usize);
        assert!(modules.bytes().all(|b| b == b'0' || b == b'1'));
        assert!(modules.contains('1') && modules.contains('0'));
    }

    #[test]
    fn rejects_empty_qr_payload() {
        assert!(encode_qr_matrix("   ").is_err());
    }
}
