use crate::{AccessUnit, DecodeFailure, DecodedFrame, DecoderConfig, FrameDecoder, VideoCodec};
use viewer_decoder::{DesktopDecodeError, OpenH264Decoder};

fn failure(e: DesktopDecodeError) -> DecodeFailure {
    match e {
        DesktopDecodeError::LibraryUnavailable(_)
        | DesktopDecodeError::Init(_)
        | DesktopDecodeError::Context(_)
        | DesktopDecodeError::Reset(_) => DecodeFailure::Fatal(e.to_string()),
        DesktopDecodeError::UnsupportedCodec(codec) => DecodeFailure::Unsupported(codec),
        DesktopDecodeError::Decode(_) | DesktopDecodeError::InvalidOutput => {
            DecodeFailure::AccessUnit(e.to_string())
        }
    }
}
impl FrameDecoder for OpenH264Decoder {
    fn supports(&self, codec: VideoCodec) -> bool {
        codec == VideoCodec::H264
    }
    fn decode(
        &mut self,
        au: &AccessUnit,
        config: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, String> {
        self.decode_checked(au, config).map_err(|e| e.to_string())
    }
    fn decode_checked(
        &mut self,
        au: &AccessUnit,
        config: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, DecodeFailure> {
        if config.is_some_and(|c| c.codec != VideoCodec::H264) {
            return Err(DecodeFailure::Unsupported(VideoCodec::Hevc));
        }
        let mut prefixed = Vec::new();
        if let Some(c) = config.filter(|_| au.keyframe) {
            for nal in [c.sps.as_deref(), c.pps.as_deref()].into_iter().flatten() {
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
        OpenH264Decoder::decode(self, data, au.pts_us)
            .map(|frames| {
                frames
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
                    .collect()
            })
            .map_err(failure)
    }
    fn reset_checked(&mut self) -> Result<(), DecodeFailure> {
        OpenH264Decoder::flush(self).map_err(failure)
    }
    fn flush(&mut self) {
        if let Err(e) = self.reset_checked() {
            crate::LEGACY_RESET_ERROR.set(Some(e));
        }
    }
}
