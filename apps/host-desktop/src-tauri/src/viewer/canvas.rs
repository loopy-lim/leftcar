use super::{msg, stream, WebviewWindow};
use std::time::Duration;
use viewer_desktop::{DecodedFrame, InputEvent};
use yuv::{yuv420_to_rgba, YuvPlanarImage, YuvRange, YuvStandardMatrix};

fn rgba(frame: DecodedFrame) -> Result<Vec<u8>, String> {
    let (width, height) = (frame.width, frame.height);
    if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) || width * height > 16_777_216
    {
        return Err("Invalid picture dimensions".into());
    }
    let mut packet = vec![0; 8 + (width * height * 4) as usize];
    packet[..4].copy_from_slice(&width.to_le_bytes());
    packet[4..8].copy_from_slice(&height.to_le_bytes());
    yuv420_to_rgba(
        &YuvPlanarImage {
            width,
            height,
            y_plane: &frame.y,
            y_stride: frame.y_stride.try_into().map_err(msg)?,
            u_plane: &frame.u,
            u_stride: frame.u_stride.try_into().map_err(msg)?,
            v_plane: &frame.v,
            v_stride: frame.v_stride.try_into().map_err(msg)?,
        },
        &mut packet[8..],
        width * 4,
        YuvRange::Limited,
        YuvStandardMatrix::Bt709,
    )
    .map_err(msg)?;
    Ok(packet)
}

#[tauri::command]
pub async fn viewer_frame(
    window: WebviewWindow,
    viewport: [u32; 2],
    painted_us: Option<u64>,
) -> Result<tauri::ipc::Response, String> {
    if cfg!(target_os = "linux") {
        return Err("Native video surface in use".into());
    }
    let s = stream(&window)?;
    if let Some(micros) = painted_us {
        s.painted(Duration::from_micros(micros));
    }
    if viewport.iter().all(|n| (16..=32768).contains(n)) {
        s.allocated(viewport, 0);
    }
    let frame = s.frame.lock().unwrap().take();
    let bytes = match frame {
        None => Vec::new(),
        Some(frame) => rgba(frame).inspect_err(|e| s.failure(e.clone()))?,
    };
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub fn viewer_pointer(
    window: WebviewWindow,
    position: [f64; 2],
    button: Option<(u8, bool)>,
    scroll: Option<[i32; 2]>,
) -> Result<(), String> {
    let s = stream(&window)?;
    if !window.is_focused().map_err(msg)? || cfg!(target_os = "linux") {
        return Ok(());
    }
    let inside = position.iter().all(|n| (0.0..=1.0).contains(n));
    if let Some([h, v]) = scroll {
        if inside {
            s.input(InputEvent::Scroll { h, v })?;
        }
    } else if button.is_none_or(|(mask, _)| matches!(mask, 1 | 2 | 4 | 8 | 16)) {
        let [x, y] = position.map(|n| (n.clamp(0., 1.) * 65535.).round() as u16);
        s.pointer(Some((x, y, inside)), button);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padded_i420_becomes_dimensioned_opaque_rgba() {
        let frame = DecodedFrame {
            generation: 1,
            pts_us: 0,
            width: 2,
            height: 2,
            y: vec![16, 16, 0, 235, 235, 0],
            y_stride: 3,
            u: vec![128],
            u_stride: 1,
            v: vec![128],
            v_stride: 1,
        };
        let bytes = rgba(frame).unwrap();
        assert_eq!(&bytes[..8], &[2, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(&bytes[8..16], &[0, 0, 0, 255, 0, 0, 0, 255]);
        assert_eq!(&bytes[16..], &[255; 8]);
    }
}
