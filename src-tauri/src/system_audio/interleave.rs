//! Turning Core Audio buffers into the interleaved f32 the rest of the app takes. Pure, so it is tested on any
//! computer (the Core Audio code that calls it only builds on macOS).

/// Copy `buffers` into `out` as interleaved f32 with `out_ch` channels (the first ones of the source).
///
/// - `planar`: one buffer per channel (all the same length); else a single buffer holding frames of `channels`
///   samples each.
/// - Returns false (and leaves `out` empty) when the buffers do not fit that description.
pub fn interleave_f32(buffers: &[&[f32]], planar: bool, channels: usize, out_ch: usize, out: &mut Vec<f32>) -> bool {
    out.clear();
    if channels == 0 || out_ch == 0 || out_ch > channels {
        return false;
    }
    if planar {
        if buffers.len() < channels {
            return false;
        }
        let frames = buffers[..channels].iter().map(|b| b.len()).min().unwrap_or(0);
        out.reserve(frames * out_ch);
        for i in 0..frames {
            for b in &buffers[..out_ch] {
                out.push(b[i]);
            }
        }
    } else {
        let Some(b) = buffers.first() else { return false };
        let frames = b.len() / channels;
        out.reserve(frames * out_ch);
        for f in 0..frames {
            out.extend_from_slice(&b[f * channels..f * channels + out_ch]);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planar_buffers_are_woven_together_frame_by_frame() {
        let (l, r) = ([1.0, 2.0, 3.0], [-1.0, -2.0, -3.0]);
        let mut out = vec![9.0];
        assert!(interleave_f32(&[&l, &r], true, 2, 2, &mut out));
        assert_eq!(out, [1.0, -1.0, 2.0, -2.0, 3.0, -3.0]);
    }

    #[test]
    fn interleaved_stereo_passes_through_and_extra_channels_are_dropped() {
        let mut out = vec![];
        assert!(interleave_f32(&[&[1.0, 2.0, 3.0, 4.0]], false, 2, 2, &mut out));
        assert_eq!(out, [1.0, 2.0, 3.0, 4.0]);
        // 3 channels in, first 2 kept; a trailing partial frame is ignored
        assert!(interleave_f32(&[&[1.0, 2.0, 9.0, 3.0, 4.0, 9.0, 5.0]], false, 3, 2, &mut out));
        assert_eq!(out, [1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn planar_uses_the_shortest_channel_and_ignores_extras() {
        let mut out = vec![];
        assert!(interleave_f32(&[&[1.0, 2.0, 3.0], &[10.0, 20.0], &[0.0; 3]], true, 3, 2, &mut out));
        assert_eq!(out, [1.0, 10.0, 2.0, 20.0]);
    }

    #[test]
    fn mono_is_fine_and_nonsense_is_refused() {
        let mut out = vec![];
        assert!(interleave_f32(&[&[0.5, 0.25]], false, 1, 1, &mut out));
        assert_eq!(out, [0.5, 0.25]);
        assert!(!interleave_f32(&[&[1.0]], false, 0, 1, &mut out) && out.is_empty());
        assert!(!interleave_f32(&[&[1.0]], false, 1, 2, &mut out), "more output channels than the source has");
        assert!(!interleave_f32(&[&[1.0]], true, 2, 2, &mut out), "planar needs a buffer per channel");
        assert!(!interleave_f32(&[], false, 2, 2, &mut out));
        assert!(interleave_f32(&[&[], &[]], true, 2, 2, &mut out) && out.is_empty(), "no frames is not an error");
    }
}
