use super::*;
use viewer_decoder::{DesktopDecodeError, VaapiDecoder};
use viewer_desktop::{DecodeFailure, VideoCodec};

pub(super) struct Vaapi(pub VaapiDecoder);

fn failure(error: DesktopDecodeError) -> DecodeFailure {
    match error {
        DesktopDecodeError::UnsupportedCodec(codec) => DecodeFailure::Unsupported(codec),
        DesktopDecodeError::LibraryUnavailable(_)
        | DesktopDecodeError::Init(_)
        | DesktopDecodeError::Context(_)
        | DesktopDecodeError::Reset(_) => DecodeFailure::Fatal(error.to_string()),
        DesktopDecodeError::Decode(_) | DesktopDecodeError::InvalidOutput => {
            DecodeFailure::AccessUnit(error.to_string())
        }
    }
}

impl FrameDecoder for Vaapi {
    fn supports(&self, codec: VideoCodec) -> bool {
        self.0.supports(codec)
    }

    fn decode(
        &mut self,
        au: &AccessUnit,
        config: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, String> {
        self.decode_checked(au, config).map_err(msg)
    }

    fn decode_checked(
        &mut self,
        au: &AccessUnit,
        config: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, DecodeFailure> {
        let mut prefixed = Vec::new();
        if let Some(c) = config.filter(|_| au.keyframe) {
            for nal in [&c.vps, &c.sps, &c.pps].into_iter().flatten() {
                if !nal.starts_with(&[0, 0, 1]) && !nal.starts_with(&[0, 0, 0, 1]) {
                    prefixed.extend_from_slice(&[0, 0, 0, 1]);
                }
                prefixed.extend_from_slice(nal);
            }
        }
        let data = if prefixed.is_empty() {
            &au.data
        } else {
            prefixed.extend_from_slice(&au.data);
            &prefixed
        };
        Ok(self
            .0
            .decode(data, au.pts_us)
            .map_err(failure)?
            .into_iter()
            .map(|f| DecodedFrame {
                generation: au.generation,
                width: f.width,
                height: f.height,
                y: f.y,
                y_stride: f.y_stride,
                u: f.u,
                u_stride: f.u_stride,
                v: f.v,
                v_stride: f.v_stride,
                pts_us: f.pts_us,
            })
            .collect())
    }

    fn reset_checked(&mut self) -> Result<(), DecodeFailure> {
        self.0.flush().map_err(failure)
    }

    fn flush(&mut self) {
        let _ = self.reset_checked();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_keep_context_fatal_and_decode_recoverable() {
        assert!(matches!(
            failure(DesktopDecodeError::Decode(1)),
            DecodeFailure::AccessUnit(_)
        ));
        assert!(matches!(
            failure(DesktopDecodeError::Context(1)),
            DecodeFailure::Fatal(_)
        ));
        assert!(matches!(
            failure(DesktopDecodeError::UnsupportedCodec(VideoCodec::Hevc)),
            DecodeFailure::Unsupported(VideoCodec::Hevc)
        ));
    }
}
