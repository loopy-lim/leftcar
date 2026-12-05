use super::*;
#[derive(Default)]
pub(super) struct CountingDecoder {
    frames: u64,
}
impl FrameDecoder for CountingDecoder {
    fn decode(
        &mut self,
        au: &AccessUnit,
        _: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, String> {
        self.frames += 1;
        Ok(vec![DecodedFrame {
            generation: au.generation,
            width: 2,
            height: 2,
            y: vec![16; 4],
            y_stride: 2,
            u: vec![128],
            u_stride: 1,
            v: vec![128],
            v_stride: 1,
            pts_us: au.pts_us,
        }])
    }
    fn flush(&mut self) {}
}
