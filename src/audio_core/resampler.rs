/// 流式立体声采样率转换与声道映射（解码线程内使用，不涉及音频回调）。
///
/// 源格式先映射为立体声，再按线性插值转换到输出采样率。
/// 当采样率相同且源为立体声时完全直通，不做额外计算。
pub struct StereoResampler {
    passthrough: bool,
    prev_l: f32,
    prev_r: f32,
    have_prev: bool,
    phase: f64,
    ratio: f64,
}

/// 合理输入/输出采样率范围；超出范围视为异常输入，按直通处理以防比例失真或输出失控。
const MIN_SAMPLE_RATE: u32 = 8_000;
const MAX_SAMPLE_RATE: u32 = 384_000;

impl StereoResampler {
    pub fn new(src_rate: u32, dst_rate: u32) -> Self {
        // 0 或异常采样率按直通处理，避免极端 ratio 导致输出循环失控/内存无限增长。
        let valid = (MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&src_rate)
            && (MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&dst_rate);
        let passthrough = src_rate == dst_rate || !valid;
        let ratio = if passthrough {
            1.0
        } else {
            src_rate as f64 / dst_rate as f64
        };
        Self {
            passthrough,
            prev_l: 0.0,
            prev_r: 0.0,
            have_prev: false,
            phase: 0.0,
            ratio,
        }
    }

    /// 将交错源样本映射为立体声并追加到 `out`（立体声交错 f32）。
    /// `out` 由调用方复用，避免每个 packet 重新分配。
    pub fn process(&mut self, interleaved: &[f32], src_channels: usize, out: &mut Vec<f32>) {
        if src_channels == 0 || interleaved.is_empty() {
            return;
        }
        let frames = interleaved.len() / src_channels;
        if self.passthrough && src_channels == 2 {
            out.extend_from_slice(&interleaved[..frames * 2]);
            return;
        }
        for frame in interleaved[..frames * src_channels].chunks_exact(src_channels) {
            let (l, r) = map_to_stereo(frame, src_channels);
            if self.passthrough {
                out.push(l);
                out.push(r);
                continue;
            }
            if !self.have_prev {
                self.prev_l = l;
                self.prev_r = r;
                self.have_prev = true;
                continue;
            }
            while self.phase < 1.0 {
                let t = self.phase as f32;
                out.push(self.prev_l + (l - self.prev_l) * t);
                out.push(self.prev_r + (r - self.prev_r) * t);
                self.phase += self.ratio;
            }
            self.phase -= 1.0;
            self.prev_l = l;
            self.prev_r = r;
        }
    }
}

/// 任意声道源帧映射到立体声。
pub fn map_to_stereo(frame: &[f32], src_channels: usize) -> (f32, f32) {
    match src_channels {
        0 => (0.0, 0.0),
        1 => (frame[0], frame[0]),
        _ => (frame[0], frame[1]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_rates_do_not_loop_or_overflow() {
        for (src, dst) in [(0, 48_000), (48_000, 0), (0, 0)] {
            let mut r = StereoResampler::new(src, dst);
            let mut out = Vec::new();
            r.process(&[0.1, -0.1, 0.2, -0.2], 2, &mut out);
            assert_eq!(out, vec![0.1, -0.1, 0.2, -0.2]);
        }
    }

    #[test]
    fn absurd_rates_do_not_explode_output() {
        for (src, dst) in [(1, 48_000), (48_000, 1), (10_000_000, 48_000)] {
            let mut r = StereoResampler::new(src, dst);
            let mut out = Vec::new();
            r.process(&[0.1, -0.1, 0.2, -0.2], 2, &mut out);
            assert_eq!(out, vec![0.1, -0.1, 0.2, -0.2], "src={src} dst={dst}");
        }
    }

    #[test]
    fn stereo_same_rate_is_exact_passthrough() {
        let mut r = StereoResampler::new(48_000, 48_000);
        let mut out = Vec::new();
        r.process(&[0.1, -0.1, 0.2, -0.2, 0.3, -0.3], 2, &mut out);
        assert_eq!(out, vec![0.1, -0.1, 0.2, -0.2, 0.3, -0.3]);
    }

    #[test]
    fn mono_maps_to_dual_stereo() {
        let mut r = StereoResampler::new(48_000, 48_000);
        let mut out = Vec::new();
        r.process(&[0.5, -0.25], 1, &mut out);
        assert_eq!(out, vec![0.5, 0.5, -0.25, -0.25]);
    }

    #[test]
    fn multichannel_takes_front_left_right() {
        let mut r = StereoResampler::new(48_000, 48_000);
        let mut out = Vec::new();
        r.process(&[0.1, 0.2, 0.9, 0.3, 0.4, 0.8], 3, &mut out);
        assert_eq!(out, vec![0.1, 0.2, 0.3, 0.4]);
    }

    #[test]
    fn streaming_resample_preserves_constant_signal() {
        let mut r = StereoResampler::new(44_100, 48_000);
        let mut out = Vec::new();
        let frames = 44_100;
        let mut input = Vec::with_capacity(frames * 2);
        for _ in 0..frames {
            input.push(0.25);
            input.push(-0.5);
        }
        r.process(&input, 2, &mut out);
        assert!(!out.is_empty());
        let out_frames = out.len() / 2;
        // 流式线性插值有 1 帧左右延迟，输出帧数应与 48000 相差很小
        assert!(
            (out_frames as i64 - 48_000).abs() <= 2,
            "out_frames={out_frames}"
        );
        for pair in out.chunks(2) {
            assert_eq!(pair.len(), 2);
            assert!((pair[0] - 0.25).abs() < 1e-6);
            assert!((pair[1] + 0.5).abs() < 1e-6);
        }
    }

    #[test]
    fn packet_boundaries_do_not_break_continuity() {
        let mut r = StereoResampler::new(44_100, 48_000);
        let mut out = Vec::new();
        let mut value = 0.0f32;
        for _ in 0..100 {
            r.process(&[value, value, value + 0.01, value + 0.01], 2, &mut out);
            value += 0.02;
        }
        // 线性递增输入经重采样后仍应单调递增，不应出现跳变
        let mut last = f32::NEG_INFINITY;
        for pair in out.chunks(2) {
            assert_eq!(pair.len(), 2);
            assert!(pair[0] >= last - 1e-6, "{} < {}", pair[0], last);
            last = pair[0];
        }
        assert!(out.len() > 200);
    }
}
