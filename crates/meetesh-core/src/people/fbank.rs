//! The audio features the WeSpeaker speaker model was trained on: 80 mel bands of 25 ms frames every 10 ms, the way
//! Kaldi computes them (`torchaudio.compliance.kaldi.fbank` with a Hamming window, no dither), then the average
//! over the clip taken off each band. Pure Rust, so it is tested without the model; the model's own accuracy on
//! the result is the real check that this matches what it was trained on (`docs/bench/people`).

use std::f32::consts::PI;

pub const SAMPLE_RATE: usize = 16_000;
const FRAME_LEN: usize = 400; // 25 ms
const HOP: usize = 160; // 10 ms
const FFT: usize = 512; // next power of two above 400
pub const MELS: usize = 80;
const LOW_HZ: f32 = 20.0;
const PRE_EMPHASIS: f32 = 0.97;

fn mel(hz: f32) -> f32 {
    1127.0 * (1.0 + hz / 700.0).ln()
}

pub struct Fbank {
    window: Vec<f32>,
    /// For each mel band the (fft bin, weight) pairs that feed it.
    bands: Vec<Vec<(usize, f32)>>,
    twiddle: Vec<(f32, f32)>,
}

impl Default for Fbank {
    fn default() -> Self {
        Self::new()
    }
}

impl Fbank {
    pub fn new() -> Self {
        let window = (0..FRAME_LEN).map(|i| 0.54 - 0.46 * (2.0 * PI * i as f32 / (FRAME_LEN - 1) as f32).cos()).collect();
        let nyquist = SAMPLE_RATE as f32 / 2.0;
        let (low, high) = (mel(LOW_HZ), mel(nyquist));
        let delta = (high - low) / (MELS + 1) as f32;
        let bin_hz = SAMPLE_RATE as f32 / FFT as f32;
        let bands = (0..MELS)
            .map(|b| {
                let (left, centre, right) = (low + b as f32 * delta, low + (b + 1) as f32 * delta, low + (b + 2) as f32 * delta);
                (0..FFT / 2)
                    .filter_map(|i| {
                        let m = mel(bin_hz * i as f32);
                        if m > left && m < right {
                            let w = if m <= centre { (m - left) / (centre - left) } else { (right - m) / (right - centre) };
                            Some((i, w))
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .collect();
        let twiddle = (0..FFT / 2).map(|k| { let a = -2.0 * PI * k as f32 / FFT as f32; (a.cos(), a.sin()) }).collect();
        Fbank { window, bands, twiddle }
    }

    /// In-place radix-2 FFT of `FFT` complex points.
    fn fft(&self, re: &mut [f32; FFT], im: &mut [f32; FFT]) {
        let bits = FFT.trailing_zeros();
        for i in 0..FFT {
            let j = (i.reverse_bits() >> (usize::BITS - bits)) as usize;
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= FFT {
            let step = FFT / len;
            for start in (0..FFT).step_by(len) {
                for k in 0..len / 2 {
                    let (wr, wi) = self.twiddle[k * step];
                    let (a, b) = (start + k, start + k + len / 2);
                    let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
    }

    /// Number of frames `samples` makes (Kaldi's "snip edges": only whole frames).
    pub fn frames(samples: usize) -> usize {
        if samples < FRAME_LEN {
            0
        } else {
            1 + (samples - FRAME_LEN) / HOP
        }
    }

    /// Features for 16 kHz mono `samples` in -1..1: `frames * MELS` values, row by row, each band's mean removed.
    pub fn compute(&self, samples: &[f32]) -> Vec<f32> {
        let n = Self::frames(samples.len());
        let mut out = vec![0f32; n * MELS];
        let (mut re, mut im) = ([0f32; FFT], [0f32; FFT]);
        let mut frame = [0f32; FRAME_LEN];
        for f in 0..n {
            // the model was trained on 16-bit sample values
            for (i, s) in samples[f * HOP..f * HOP + FRAME_LEN].iter().enumerate() {
                frame[i] = s * 32768.0;
            }
            let mean = frame.iter().sum::<f32>() / FRAME_LEN as f32;
            frame.iter_mut().for_each(|s| *s -= mean);
            let (first, mut prev) = (frame[0], 0.0f32);
            for i in 0..FRAME_LEN {
                let cur = frame[i];
                let pre = if i == 0 { first - PRE_EMPHASIS * first } else { cur - PRE_EMPHASIS * prev };
                prev = cur;
                re[i] = pre * self.window[i];
            }
            re[FRAME_LEN..].fill(0.0);
            im.fill(0.0);
            self.fft(&mut re, &mut im);
            for (b, band) in self.bands.iter().enumerate() {
                let e: f32 = band.iter().map(|&(i, w)| w * (re[i] * re[i] + im[i] * im[i])).sum();
                out[f * MELS + b] = e.max(f32::EPSILON).ln();
            }
        }
        if n > 0 {
            for b in 0..MELS {
                let mean = (0..n).map(|f| out[f * MELS + b]).sum::<f32>() / n as f32;
                (0..n).for_each(|f| out[f * MELS + b] -= mean);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, secs: f32) -> Vec<f32> {
        (0..(SAMPLE_RATE as f32 * secs) as usize).map(|i| 0.5 * (2.0 * PI * hz * i as f32 / SAMPLE_RATE as f32).sin()).collect()
    }

    #[test]
    fn frames_follow_kaldis_whole_frame_rule() {
        assert_eq!(Fbank::frames(399), 0);
        assert_eq!(Fbank::frames(400), 1);
        assert_eq!(Fbank::frames(559), 1);
        assert_eq!(Fbank::frames(560), 2);
        assert_eq!(Fbank::frames(16_000), 98);
    }

    #[test]
    fn a_tone_lights_up_the_band_for_its_pitch() {
        let fb = Fbank::new();
        // two seconds of 1 kHz mixed with 200 Hz in the second half, so the bands differ over time
        let mut s = sine(1000.0, 2.0);
        for (i, v) in sine(200.0, 1.0).iter().enumerate() {
            s[16_000 + i] += v;
        }
        let f = fb.compute(&s);
        let n = Fbank::frames(s.len());
        assert_eq!(f.len(), n * MELS);
        // each band's average is zero after the mean is removed
        for b in 0..MELS {
            let mean: f32 = (0..n).map(|t| f[t * MELS + b]).sum::<f32>() / n as f32;
            assert!(mean.abs() < 1e-3, "band {b}: {mean}");
        }
        // A 200 Hz tone joins in the second half. The mel band holding 200 Hz is about (mel(200) - mel(20)) / step - 1.
        let step = (mel(8000.0) - mel(LOW_HZ)) / (MELS + 1) as f32;
        let band_of = |hz: f32| ((mel(hz) - mel(LOW_HZ)) / step).round() as usize - 1;
        let half_gap = |band: usize| {
            let avg = |range: std::ops::Range<usize>| range.map(|t| f[t * MELS + band]).sum::<f32>() / 60.0;
            avg(110..170) - avg(10..70)
        };
        assert!(half_gap(band_of(200.0)) > 3.0, "the band holding 200 Hz must rise when the tone starts: {}", half_gap(band_of(200.0)));
        assert!(half_gap(band_of(1000.0)).abs() < 1.0, "the 1 kHz band is the same in both halves: {}", half_gap(band_of(1000.0)));
    }

    #[test]
    fn silence_and_short_clips_give_finite_numbers_or_nothing() {
        let fb = Fbank::new();
        assert!(fb.compute(&[0.0; 100]).is_empty());
        let f = fb.compute(&vec![0.0; 16_000]);
        assert!(f.iter().all(|v| v.is_finite()), "the log is floored, so silence is finite");
    }

    #[test]
    fn the_fft_finds_a_bin_centred_tone() {
        let fb = Fbank::new();
        let (mut re, mut im) = ([0f32; FFT], [0f32; FFT]);
        for i in 0..FFT {
            re[i] = (2.0 * PI * 32.0 * i as f32 / FFT as f32).cos(); // bin 32
        }
        fb.fft(&mut re, &mut im);
        let power: Vec<f32> = (0..FFT / 2).map(|i| re[i] * re[i] + im[i] * im[i]).collect();
        let peak = power.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert_eq!(peak, 32);
        assert!(power[32] > 1000.0 * power[10]);
    }
}
