use nsh_core::prelude::JsObject;
use qrcode::{Color, QrCode};

/// A monochrome QR matrix for vector canvas rendering.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct QrMatrix {
    /// Width and height of the QR grid in modules.
    pub size: u32,
    /// Row-major module flags where `true` is dark.
    pub modules: Vec<bool>,
}

pub fn encode_qr_matrix(payload: &str) -> Result<QrMatrix, String> {
    if payload.trim().is_empty() {
        return Err("QR payload cannot be empty".to_string());
    }
    let code =
        QrCode::new(payload.as_bytes()).map_err(|error| format!("QR encode failed: {error}"))?;
    let size = code.width() as u32;
    let modules = code
        .to_colors()
        .into_iter()
        .map(|color| matches!(color, Color::Dark))
        .collect();
    Ok(QrMatrix { size, modules })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_pairing_payload_into_square_matrix() {
        let matrix =
            encode_qr_matrix("leftcar://pair?host=192.168.1.10&port=7777&id=offer-1").unwrap();
        assert!(matrix.size >= 21);
        assert_eq!(matrix.modules.len(), (matrix.size * matrix.size) as usize);
        assert!(matrix.modules.iter().any(|&dark| dark));
    }

    #[test]
    fn rejects_empty_payload() {
        assert!(encode_qr_matrix("   ").is_err());
    }
}
