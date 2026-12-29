//! The equalizer: six bands, its presets, and the filter that the sound card's callback runs.

use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

pub type Gains = [i8; 6];
const HZ: [u32; 6] = [60, 150, 400, 1000, 2400, 15000];

#[rustfmt::skip]
pub const PRESETS: &[(&str, Gains)] = &[
    ("Flat",         [ 0,  0,  0,  0,  0,  0]),
    ("Bass boost",   [ 6,  4,  1,  0,  0,  0]),
    ("Bass cut",     [-6, -4, -1,  0,  0,  0]),
    ("Treble boost", [ 0,  0,  0,  1,  3,  5]),
    ("Treble cut",   [ 0,  0,  0, -1, -3, -5]),
    ("Vocals",       [-2, -1,  0,  3,  4,  1]),
    ("Acoustic",     [ 2,  1, -1,  1,  3,  3]),
    ("Classical",    [ 3,  1,  0, -1,  1,  3]),
    ("Dance",        [ 5,  3, -1,  0,  2,  4]),
    ("Electronic",   [ 5,  1, -2,  1,  3,  5]),
    ("Hip-hop",      [ 6,  3, -2,  1,  2,  1]),
    ("Jazz",         [ 3,  2, -1,  1,  2,  3]),
    ("Latin",        [ 3,  1, -2,  0,  3,  4]),
    ("Metal",        [ 4,  1, -3, -1,  4,  3]),
    ("Piano",        [ 0,  2,  1,  2,  3,  1]),
    ("Pop",          [-1,  1,  2,  3,  2,  1]),
    ("R&B",          [ 4,  3, -1,  2,  1,  2]),
    ("Rock",         [ 4,  2, -2,  0,  3,  4]),
];

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Equalizer {
    pub enabled: bool,
    pub bands: Gains,
}

impl Equalizer {
    pub fn gains(self) -> Gains {
        self.bands.map(|db| db.clamp(-12, 12))
    }

    pub fn active(self) -> Gains {
        if self.enabled { self.gains() } else { [0; 6] }
    }
}

// Peaking biquad, Q = 1; its a1 is b1. Each channel has its own two delays.
#[derive(Default)]
struct Peak {
    b0: f64,
    b1: f64,
    b2: f64,
    a2: f64,
    z: [[f64; 2]; 2],
}

impl Peak {
    /// How much it scales the power at `w` radians per sample.
    fn power(&self, w: f64) -> f64 {
        let ((s1, c1), (s2, c2)) = (w.sin_cos(), (2.0 * w).sin_cos());
        let size = |b0: f64, b2: f64| (b0 + self.b1 * c1 + b2 * c2).powi(2) + (self.b1 * s1 + b2 * s2).powi(2);
        size(self.b0, self.b2) / size(1.0, self.a2)
    }
}

#[derive(Default)]
struct Curve {
    peaks: [Peak; 6],
    count: usize,
    level: f64,
}

impl Curve {
    fn new(rate: u32, gains: Gains) -> Self {
        let mut curve = Self::default();
        for (hz, db) in HZ.into_iter().zip(gains) {
            if db == 0 || hz * 2 >= rate {
                continue;
            }
            let a = 10f64.powf(f64::from(db) / 40.0);
            let (sin, cos) = (TAU * f64::from(hz) / f64::from(rate)).sin_cos();
            let alpha = sin / 2.0;
            let scale = 1.0 / (1.0 + alpha / a);
            curve.peaks[curve.count] = Peak {
                b0: (1.0 + alpha * a) * scale,
                b1: -2.0 * cos * scale,
                b2: (1.0 - alpha * a) * scale,
                a2: (1.0 - alpha / a) * scale,
                ..Peak::default()
            };
            curve.count += 1;
        }
        // As much quieter as the loudest frequency (of 64, from 20 Hz to 20 kHz) got louder, so that nothing clips.
        let loudest = (0..64)
            .map(|k| TAU * 20.0 * 1000f64.powf(f64::from(k) / 63.0) / f64::from(rate))
            .map(|w| curve.peaks[..curve.count].iter().map(|p| p.power(w)).product())
            .fold(1.0, f64::max);
        curve.level = loudest.sqrt().recip();
        curve
    }

    fn sample(&mut self, channel: usize, input: f32) -> f32 {
        if self.count == 0 {
            return input;
        }
        let mut x = f64::from(input) * self.level;
        for p in &mut self.peaks[..self.count] {
            let z = &mut p.z[channel];
            let y = p.b0 * x + z[0];
            z[0] = p.b1 * (x - y) + z[1];
            z[1] = p.b2 * x - p.a2 * y;
            x = y;
        }
        x.clamp(-1.0, 1.0) as f32
    }
}

pub(crate) struct Filter {
    rate: u32,
    target: Gains,
    current: Curve,
    previous: Curve,
    left: u32,
}

impl Filter {
    pub fn new(rate: u32, target: Gains) -> Self {
        Self { rate, target, current: Curve::new(rate, target), previous: Curve::default(), left: 0 }
    }

    pub fn process(&mut self, gains: Gains, samples: &mut [f32]) {
        // Finish the 20 ms crossfade before taking the latest drag position.
        let frames = (self.rate / 50).max(1);
        if self.left == 0 && self.target != gains {
            self.target = gains;
            self.previous = std::mem::replace(&mut self.current, Curve::new(self.rate, gains));
            self.left = frames;
        }
        if self.left == 0 && self.current.count == 0 {
            return;
        }
        for frame in samples.as_chunks_mut::<2>().0 {
            for (channel, x) in frame.iter_mut().enumerate() {
                let y = self.current.sample(channel, *x);
                *x = if self.left > 0 {
                    let old = self.previous.sample(channel, *x);
                    y + (old - y) * (self.left as f32 / frames as f32)
                } else {
                    y
                };
            }
            self.left = self.left.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_and_disabled_curves_are_flat() {
        let mut s: crate::store::Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.equalizer.active(), [0; 6]);
        s.equalizer.bands = [80, -80, 0, 1, 2, 3];
        let json = serde_json::to_string(&s).unwrap();
        let mut saved: crate::store::Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(saved.equalizer.active(), [0; 6]);
        saved.equalizer.enabled = true;
        assert_eq!(saved.equalizer.active(), [12, -12, 0, 1, 2, 3]);
    }

    #[test]
    fn each_band_changes_its_frequency_by_the_requested_amount() {
        for rate in [44100, 48000] {
            for (i, hz) in HZ.into_iter().enumerate() {
                for db in [-12, 6] {
                    let mut gains = [0; 6];
                    gains[i] = db;
                    let mut curve = Curve::new(rate, gains);
                    let mut energy = 0.0;
                    for n in 0..rate / 5 {
                        let x = (TAU * f64::from(n * hz) / f64::from(rate)).sin() * 0.1;
                        let y = f64::from(curve.sample(0, x as f32)) / curve.level;
                        if n >= rate / 10 {
                            energy += y * y;
                        }
                    }
                    let measured = 10.0 * (energy / (0.005 * f64::from(rate / 10))).log10();
                    assert!((measured - f64::from(db)).abs() < 0.05, "{hz} Hz: {measured}");
                }
            }
        }
    }

    #[test]
    fn it_gets_only_as_quiet_as_the_boost_needs() {
        let level = |gains| 20.0 * Curve::new(48000, gains).level.log10();
        assert!((level([12, 0, 0, 0, 0, 0]) + 12.0).abs() < 0.2);
        // Neighbours add up.
        assert!((level([12; 6]) + 17.7).abs() < 0.2);
        assert!(level([-12; 6]).abs() < 0.01);
    }

    #[test]
    fn preset_changes_are_bounded_and_bypass_returns_to_exact_input() {
        for rate in [22050, 48000] {
            let mut filter = Filter::new(rate, [0; 6]);
            let input = [0.9, 0.0].repeat(2048);
            let mut flat = input.clone();
            filter.process([0; 6], &mut flat);
            assert_eq!(flat, input);
            for &(_, gains) in PRESETS {
                let mut out = input.clone();
                filter.process(gains, &mut out);
                assert!(out.as_chunks::<2>().0.iter().all(|f| f[0].abs() <= 1.0 && f[1] == 0.0));
            }
            let mut out = input.clone();
            filter.process([0; 6], &mut out);
            assert_eq!(out[2000..], input[2000..]);
        }
    }
}
