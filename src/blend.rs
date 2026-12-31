//! Where one song may go over into the next so that their beats meet: finds the tempo and the beats at the end of
//! one and at the start of the other, from no more than how loud they are, a hundred times a second.

mod beat_this;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::{
    cache::TrackFile,
    engine::Sound,
    error::{Error, Result},
};

/// How much of the end and of the start is looked at, in seconds: a fade may take half of the first.
const END: f64 = 45.0;
const START: f64 = 24.0;
/// How long one step of a sketch is, in seconds.
const STEP: f64 = 0.01;
/// The beat is looked for in this much, next to where the songs meet: people do not play like clocks.
const NEAR: f64 = 16.0;
/// Periods a beat may have: 200 to 60 a minute.
const PERIODS: (f64, f64) = (0.3, 1.0);
/// A song may be played this much faster or slower for its beat to meet the other's.
const STRETCH: f64 = 0.08;
/// How far the beat must stand out from all other sound.
const SURE: f64 = 2.6;
/// And in a song that keeps its tempo.
const STEADY: f64 = 1.7;
/// The beats that both are heard for: four bars, or two of a slow song, for which four last longer than `LONG`.
const BEATS: f64 = 16.0;
const LONG: f64 = 10.0;
/// How long both are heard when there is no beat to go by.
const PLAIN: f64 = 8.0;
/// Below this part of its usual loudness a song that fades counts as over; below `BEGUN`, any, or as not begun.
const OVER: f32 = 0.5;
const BEGUN: f32 = 0.01;
/// So much is left out of an end that fades, and of one that is only quieter.
const FADES: f64 = 30.0;
const QUIET: f64 = 6.0;
/// So long the last words are waited for in an end that has become quiet: one that is sung to for longer fades.
const WORDS: f64 = 8.0;
/// No more than this is left out of an end that nobody sings in.
const OUTRO: f64 = 16.0;
/// How far the bars that begin a phrase must stand out from the others.
const CLEAR: f32 = 1.25;
/// The notes that chords are told by: three octaves from A2 on, listened to at about this rate.
const NOTES: usize = 36;
const NOTES_RATE: f64 = 12000.0;

/// One note: how it turns with each sample, and how much of it was heard.
struct Note {
    turn: (f32, f32),
    heard: (f32, f32),
}

/// When somebody sings, step by step from a time on.
struct Voice {
    at: f64,
    step: f64,
    sung: Vec<bool>,
}

/// How a piece of a song sounds, step by step.
struct Sketch {
    grid: Option<(Beat, Option<Beat>)>,
    voice: Option<Voice>,
    /// How far a beat must stand out.
    sure: f64,
    /// Samples in a step.
    size: f64,
    due: f64,
    count: f64,
    low: f32,
    mid: f32,
    smooth: (f32, f32),
    sums: [f32; 3],
    last: [f32; 3],
    level: Vec<f32>,
    middle: Vec<f32>,
    /// How suddenly it becomes louder, and its bass alone.
    hits: Vec<f32>,
    bass: Vec<f32>,
    /// How much of the twelve tones there is.
    tones: Vec<[f32; 12]>,
    notes: Vec<Note>,
    /// Samples that are taken together for the notes, and what came of the next ones.
    together: usize,
    sum: (f32, usize),
}

impl Sketch {
    fn new(rate: u32) -> Sketch {
        let pole = |hz: f64| (1.0 - (-std::f64::consts::TAU * hz / rate as f64).exp()) as f32;
        let size = rate as f64 * STEP;
        let together = (rate as f64 / NOTES_RATE).round().max(1.0) as usize;
        let note = |n: usize| {
            let turn = std::f64::consts::TAU * 110.0 * 2f64.powf(n as f64 / 12.0) * together as f64 / rate as f64;
            // Each is forgotten within a twentieth of a second.
            let less = (-20.0 * together as f64 / rate as f64).exp();
            Note { turn: ((turn.cos() * less) as f32, (turn.sin() * less) as f32), heard: (0.0, 0.0) }
        };
        Sketch {
            grid: None,
            voice: None,
            sure: SURE,
            size,
            due: size,
            count: 0.0,
            low: 0.0,
            mid: 0.0,
            smooth: (pole(150.0), pole(2500.0)),
            sums: [0.0; 3],
            last: [f32::MAX; 3],
            level: vec![],
            middle: vec![],
            hits: vec![],
            bass: vec![],
            tones: vec![],
            notes: (0..NOTES).map(note).collect(),
            together,
            sum: (0.0, 0),
        }
    }

    /// Goes on with more stereo sound.
    fn add(&mut self, sound: &[f32]) {
        for f in sound.as_chunks::<2>().0 {
            let x = (f[0] + f[1]) * 0.5;
            self.low += (x - self.low) * self.smooth.0;
            self.mid += (x - self.mid) * self.smooth.1;
            for (sum, part) in self.sums.iter_mut().zip([self.low, self.mid - self.low, x - self.mid]) {
                *sum += part * part;
            }
            self.sum = (self.sum.0 + self.mid, self.sum.1 + 1);
            if self.sum.1 == self.together {
                for n in &mut self.notes {
                    let ((c, s), (re, im)) = (n.turn, n.heard);
                    n.heard = (re * c - im * s + self.sum.0, re * s + im * c);
                }
                self.sum = (0.0, 0);
            }
            self.count += 1.0;
            if self.count >= self.due {
                self.due += self.size;
                let n = self.size as f32;
                self.level.push((self.sums.iter().sum::<f32>() / n).sqrt());
                self.middle.push((self.sums[1] / n).sqrt());
                let (mut hit, mut hits) = (0.0, 0);
                for (sum, last) in self.sums.iter_mut().zip(&mut self.last) {
                    let now = (*sum / n + 1e-7).ln();
                    let more = (now - *last).max(0.0);
                    if hits == 0 {
                        self.bass.push(more);
                    }
                    hits += 1;
                    hit += more;
                    (*sum, *last) = (0.0, now);
                }
                self.hits.push(hit);
                let mut tones = [0.0; 12];
                for (k, n) in self.notes.iter().enumerate() {
                    tones[k % 12] += n.heard.0.hypot(n.heard.1);
                }
                self.tones.push(tones);
            }
        }
    }

    /// The loudness that a tenth of it is above.
    fn usual(level: &[f32]) -> f32 {
        let mut l = level.to_vec();
        l.sort_by(f32::total_cmp);
        l.get(l.len() * 9 / 10).copied().unwrap_or(0.0)
    }

    /// How loud it is by the second, ten times a second, so that no single hit counts.
    fn calm(level: &[f32]) -> Vec<f32> {
        let second = (1.0 / STEP) as usize;
        let power = |c: &[f32]| (c.iter().map(|l| l * l).sum::<f32>() / c.len() as f32).sqrt();
        level.windows(second).step_by(second / 10).map(power).collect()
    }

    /// When it has become about as loud as `other`, if it does.
    fn as_loud_as(&self, other: &Sketch) -> Option<f64> {
        let least = Self::usual(&Self::calm(&other.level)) * OVER;
        Self::calm(&self.level).iter().position(|l| *l > least).map(|i| i as f64 * 0.1)
    }

    /// When the sound is over, in seconds from its start: with a song that fades, soon after that begins.
    fn over(&self) -> f64 {
        let last = |l: &[f32], least: f32| l.iter().rposition(|l| *l > least).map_or(0, |i| i + 1);
        let end = last(&self.level, Self::usual(&self.level) * BEGUN);
        let calm = Self::calm(&self.level[..end]);
        let loud = last(&calm, Self::usual(&calm) * OVER);
        // A fade only ever becomes quieter.
        let fades = calm[loud..].iter().step_by(10).is_sorted_by(|a, b| **b < **a * 1.2);
        let end = end as f64 * STEP;
        let over = (loud as f64 * 0.1 + 0.9).max(end - if fades { FADES } else { QUIET }).min(end);
        let sung = self.sung().map_or(over, |t| (t + 0.5).min(end));
        if (0.0..=WORDS).contains(&(sung - over)) { sung } else { over }
    }

    /// Whether it has the same tempo nearly everywhere, which tells a beat better than how far that stands out.
    fn steady(&self) -> bool {
        let far = (0..).map(|i| i as f64 * NEAR).take_while(|t| t + NEAR <= self.level.len() as f64 * STEP);
        let mut all: Vec<f64> = far.filter_map(|t| self.beat(t, t + NEAR)).map(|b| b.period).collect();
        all.sort_by(f64::total_cmp);
        let Some(middle) = all.get(all.len() / 2) else { return false };
        let same = all.iter().filter(|p| (*p / middle - 1.0).abs() < 0.015).count();
        all.len() >= 3 && same * 3 >= all.len() * 2
    }

    /// The bar from which on it is loud for a while, best where it has just become so: often the first chorus.
    fn strongest(&self) -> f64 {
        let last = COMES.min(self.level.len() as f64 * STEP / 2.0);
        let usual = Self::usual(&Self::calm(&self.level)).max(1e-6);
        let good = |t: &f64| {
            let more = self.loud(*t, t + 4.0) / self.loud(t - 4.0, *t).max(usual * 0.1);
            self.loud(*t, t + 12.0) / usual + 0.4 * more.min(2.0)
        };
        let places = (8..).map(|i| i as f64 * 0.5).take_while(|t| *t < last);
        let best = places.max_by(|a, b| good(a).total_cmp(&good(b))).unwrap_or(0.0);
        let Some(beat) = self.beat(best, best + NEAR).filter(|b| b.sure >= self.sure) else { return best };
        let bar = self.bar(beat, best, best + NEAR);
        bar.after(best - bar.period / 2.0).max(0.0)
    }

    /// When the last sound is over.
    fn end(&self) -> f64 {
        let least = Self::usual(&self.level) * BEGUN;
        self.level.iter().rposition(|l| *l > least).map_or(0.0, |i| (i + 1) as f64 * STEP)
    }

    /// Whether somebody sings at that time, as far as is known.
    fn sings(&self, t: f64) -> bool {
        self.voice.as_ref().is_some_and(|v| {
            let i = (t - v.at) / v.step;
            i >= 0.0 && v.sung.get(i as usize).is_some_and(|s| *s)
        })
    }

    /// When the last word is over, if any was heard.
    fn sung(&self) -> Option<f64> {
        let v = self.voice.as_ref()?;
        Some(v.at + (v.sung.iter().rposition(|s| *s)? + 1) as f64 * v.step)
    }

    /// The tones between two times, together as loud as 1.
    fn chord(&self, from: f64, to: f64) -> [f32; 12] {
        let at = |s: f64| ((s.max(0.0) / STEP) as usize).min(self.tones.len());
        let mut sum = [0.0; 12];
        self.tones[at(from)..at(to).max(at(from))]
            .iter()
            .for_each(|t| sum.iter_mut().zip(t).for_each(|(s, t)| *s += t));
        let long = sum.iter().map(|s| s * s).sum::<f32>().sqrt().max(1e-9);
        sum.map(|s| s / long)
    }

    /// Which tones it has more of than others: songs whose are alike are in keys that go together.
    fn key(&self) -> [f32; 12] {
        let all = self.chord(0.0, f64::MAX);
        let mean = all.iter().sum::<f32>() / 12.0;
        let less = all.map(|t| t - mean);
        let long = less.iter().map(|t| t * t).sum::<f32>().sqrt().max(1e-9);
        less.map(|t| t / long)
    }

    /// How loud it mostly is between two times.
    fn loud(&self, from: f64, to: f64) -> f32 {
        let at = |s: f64| ((s.max(0.0) / STEP) as usize).min(self.level.len());
        Self::usual(&Self::calm(&self.level[at(from)..at(to).max(at(from))]))
    }

    /// The four bars that belong together, by where the music most often changes, if it does so clearly.
    fn phrase(&self, bar: Beat, from: f64, to: f64) -> Option<Beat> {
        let first = bar.after(from + bar.period * 2.0);
        let change = |t: f64| {
            let (before, after) = (self.chord(t - bar.period * 2.0, t), self.chord(t, t + bar.period * 2.0));
            let loud = |a: f64| self.loud(a, a + bar.period).max(1e-6);
            1.0 - alike(&before, &after) + (loud(t) / loud(t - bar.period)).log2().abs().min(1.0) * 0.5
        };
        let changes: Vec<(usize, f32)> = (0..)
            .map(|n| first + n as f64 * bar.period)
            .take_while(|t| t + bar.period * 2.0 <= to)
            .map(change)
            .enumerate()
            .collect();
        if changes.len() < 12 {
            return None;
        }
        let most = |bars: &[(usize, f32)]| {
            let ones = [0, 1, 2, 3].map(|k| {
                let on: Vec<f32> = bars.iter().filter(|b| b.0 % 4 == k).map(|b| b.1).collect();
                on.iter().sum::<f32>() / on.len().max(1) as f32
            });
            ((0..4).max_by(|a, b| ones[*a].total_cmp(&ones[*b])).unwrap_or(0), ones)
        };
        let (best, ones) = most(&changes);
        // Both halves have to say the same.
        let (one, two) = changes.split_at(changes.len() / 2);
        if most(one).0 != best || most(two).0 != best {
            return None;
        }
        let others = (ones.iter().sum::<f32>() - ones[best]) / 3.0;
        (ones[best] > others * CLEAR + 0.03).then_some(Beat {
            period: bar.period * 4.0,
            first: first + best as f64 * bar.period,
            ..bar
        })
    }

    /// The beat before it is over, and the one after it has begun, where they are clear.
    fn last_beat(&self) -> Option<Beat> {
        let over = self.over();
        self.beat((over - NEAR).max(0.0), over).filter(|b| b.sure >= self.sure)
    }

    fn first_beat(&self) -> Option<Beat> {
        let into = self.begun();
        self.beat(into, into + NEAR).filter(|b| b.sure >= self.sure)
    }

    /// What was heard between two times, as if it were all.
    fn part(&self, from: f64, to: f64) -> Sketch {
        let at = |s: f64| ((s.max(0.0) / STEP).round() as usize).min(self.hits.len());
        let range = at(from)..at(to).max(at(from));
        Sketch {
            level: self.level[range.clone()].to_vec(),
            middle: self.middle[range.clone()].to_vec(),
            hits: self.hits[range.clone()].to_vec(),
            bass: self.bass[range.clone()].to_vec(),
            tones: self.tones[range].to_vec(),
            sure: self.sure,
            ..Sketch::new(48000)
        }
    }

    fn begun(&self) -> f64 {
        let least = Self::usual(&self.level) * BEGUN;
        self.level.iter().position(|l| *l > least).map_or(0.0, |i| i as f64 * STEP)
    }

    /// The bars between two times: each begins on the beat that most often brings another chord and a bass.
    fn bar(&self, beat: Beat, from: f64, to: f64) -> Beat {
        if let Some((_, Some(bar))) = self.grid {
            return bar;
        }
        let at = |s: f64| ((s.max(0.0) / STEP) as usize).min(self.hits.len());
        let first = beat.after(from);
        let beats: Vec<f64> =
            (0..).map(|n| first + n as f64 * beat.period).take_while(|b| b + beat.period <= to).collect();
        let chords: Vec<[f32; 12]> = beats.iter().map(|b| self.chord(*b, b + beat.period)).collect();
        let new =
            (0..beats.len()).map(|k| if k == 0 { 0.0 } else { 1.0 - alike(&chords[k - 1], &chords[k]) }).collect();
        let hit = |b: &f64| self.bass[at(b - 0.03)..at(b + 0.05)].iter().fold(0f32, |m, h| m.max(*h));
        // Each counts by how far it stands out.
        let clear = |v: Vec<f32>| -> Vec<f32> {
            let mean = v.iter().sum::<f32>() / v.len().max(1) as f32;
            let wide = (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len().max(1) as f32).sqrt().max(1e-6);
            v.iter().map(|x| (x - mean) / wide).collect()
        };
        let (new, bass) = (clear(new), clear(beats.iter().map(hit).collect()));
        let ones = |k: usize| {
            let on = new.iter().zip(&bass).skip(k).step_by(4);
            let n = on.len().max(1) as f32;
            on.map(|(n, b)| n + 0.5 * b).sum::<f32>() / n
        };
        // Of equals the first.
        let one = (0..4).rev().max_by(|a, b| ones(*a).total_cmp(&ones(*b))).unwrap_or(0);
        Beat { period: beat.period * 4.0, first: first + one as f64 * beat.period, ..beat }
    }

    /// The beat between two times.
    fn beat(&self, from: f64, to: f64) -> Option<Beat> {
        if let Some((beat, _)) = self.grid {
            return Some(beat);
        }
        let at = |s: f64| ((s / STEP) as usize).min(self.hits.len());
        let hits = &self.hits[at(from)..at(to)];
        if (hits.len() as f64) < 6.0 / STEP {
            return None;
        }
        let mean = hits.iter().sum::<f32>() / hits.len() as f32;
        if mean <= 0.0 {
            return None;
        }
        // Spread a little: a beat rarely lasts a whole number of steps.
        let soft: Vec<f32> =
            hits.windows(5).map(|w| (w[0] + 2.0 * w[1] + 3.0 * w[2] + 2.0 * w[3] + w[4]) / 9.0 - mean).collect();
        let alike = |lag: usize| -> f64 {
            let pairs = soft.iter().zip(&soft[lag.min(soft.len())..]);
            pairs.map(|(a, b)| (a * b) as f64).sum::<f64>() / (soft.len() - lag) as f64
        };
        // Most music has around 120 beats a minute, so of a beat and its half or double the usual one is taken.
        let fits = |lag: usize| {
            let far = (lag as f64 * STEP / 0.5).log2();
            (alike(lag) + alike(lag * 2) + 0.5 * alike(lag * 3) + 0.5 * alike(lag * 4))
                * (-0.5 * (far / 0.9).powi(2)).exp()
        };
        let lags = (PERIODS.0 / STEP) as usize..=(PERIODS.1 / STEP) as usize;
        let rough = lags.max_by(|a, b| fits(*a).total_cmp(&fits(*b)))? as f64;
        // Every beat of a comb laid over it has to meet a hit, which tells the period far better than one step.
        let mut best = (0.0, rough, 0.0);
        for i in -40..=40 {
            let period = rough + i as f64 * 0.025;
            for phase in 0..period as usize * 2 {
                let phase = phase as f64 / 2.0;
                let beats = ((hits.len() as f64 - 2.0 - phase) / period) as usize + 1;
                let sum: f64 = (0..beats)
                    .map(|b| {
                        let x = phase + b as f64 * period;
                        let (i, part) = (x as usize, x.fract() as f32);
                        (hits[i] * (1.0 - part) + hits[i + 1] * part) as f64
                    })
                    .sum();
                if sum / beats as f64 > best.0 {
                    best = (sum / beats as f64, period, phase);
                }
            }
        }
        let sure = best.0 / mean as f64;
        // A hit is counted at the end of the step it is heard in.
        Some(Beat { period: best.1 * STEP, first: at(from) as f64 * STEP + best.2 * STEP, sure })
    }
}

fn alike(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

#[derive(Clone, Copy, Debug)]
struct Beat {
    period: f64,
    first: f64,
    sure: f64,
}

impl Beat {
    fn before(&self, t: f64) -> f64 {
        self.first + ((t - self.first) / self.period).floor() * self.period
    }

    fn after(&self, t: f64) -> f64 {
        self.first + ((t - self.first) / self.period).ceil() * self.period
    }
}

/// How one song goes over into the next, in seconds.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub struct Blend {
    /// Where in the first the next one comes in.
    pub out: f64,
    /// Where in the next one it begins.
    pub into: f64,
    /// For how long both are heard.
    pub long: f64,
    /// How long the next one takes to come in, and at the end of that time the first one to leave.
    pub turn: f64,
    /// How fast the next one goes until then; 1 is its own speed.
    pub speed: f64,
    /// How much louder the first one is where they meet; the next one is as loud until then. 0 leaves it as it is.
    #[serde(default)]
    pub level: f32,
    /// After how long the first one is heard again as it leaves, in seconds; 0 for not at all.
    #[serde(default)]
    pub echo: f64,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub fixed: bool,
    pub seconds: u8,
    /// How long both may be heard at most when songs blend by themselves, in seconds.
    pub longest: u8,
    pub albums: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { fixed: false, seconds: 6, longest: 12, albums: true }
    }
}

impl Options {
    pub fn allows(self, a: &crate::model::Track, b: &crate::model::Track) -> bool {
        if a.video_id == b.video_id {
            return false;
        }
        if self.fixed || !self.albums {
            return true;
        }
        match (&a.album_id, &b.album_id) {
            (Some(x), Some(y)) if !x.is_empty() && !y.is_empty() => x != y,
            _ => a.album.is_empty() || a.album != b.album || a.artist != b.artist,
        }
    }
}

fn fixed((begin, end): (f64, f64), (into, until): (f64, f64), seconds: u8) -> Option<Blend> {
    let length = (end - begin).min(until - into);
    if length < SHORT {
        return None;
    }
    let long = f64::from(seconds.clamp(1, 12)).min(length / 2.);
    Some(Blend { out: end - long, into, long, turn: long, speed: 1., level: 0., echo: 0. })
}

/// Songs shorter than this are left as they are, in seconds: a blend would be most of them.
const SHORT: f64 = 20.0;
/// Two may sing at once for this long, in seconds, and both may be heard for no less than `LEAST` to avoid it.
const VOICES: f64 = 1.0;
const LEAST: f64 = 1.5;
/// Beats that meet for less than this are hardly heard, in seconds.
const SMOOTH: f64 = 4.0;

/// The end of a song and the start of one, as they were heard.
pub struct End {
    sketch: Sketch,
    /// Which second of the song it begins at.
    at: f64,
}
pub struct Start {
    sketch: Sketch,
    at: f64,
}

/// How `a` goes over into `b`. It waits for both to be there, and reads a part of each. `end` is that of `a`, if it was
/// heard already.
pub fn between(
    a: &Arc<TrackFile>,
    b: &Arc<TrackFile>,
    cancel: &Arc<AtomicBool>,
    options: Options,
    heard: Option<End>,
) -> Result<Option<Blend>> {
    if options.fixed {
        // What is not music before and after them does not count.
        return Ok(fixed(a.music(), b.music(), options.seconds));
    }
    // The next song's start is there first, and tells soonest that it cannot be had.
    let Some(start) = start(b, cancel)? else { return Ok(None) };
    let end = match heard {
        Some(end) => Some(end),
        None => end(a, cancel)?,
    };
    Ok(end.and_then(|e| e.over_to(&start, options)))
}

/// `None` for a song that is too short to blend.
pub fn end(a: &Arc<TrackFile>, cancel: &Arc<AtomicBool>) -> Result<Option<End>> {
    let (begin, end) = a.music();
    if end - begin < SHORT {
        return Ok(None);
    }
    // A little more than there should be, in case its length is not told right.
    let more = if end * 1e3 < a.duration_ms() as f64 { 0.0 } else { END * 0.2 };
    let (sketch, at) = listen(a, end - END, end + more, cancel, Some(beat_this::end))?;
    Ok(Some(End { sketch, at }))
}

pub fn start(b: &Arc<TrackFile>, cancel: &Arc<AtomicBool>) -> Result<Option<Start>> {
    let (into, until) = b.music();
    if until - into < SHORT {
        return Ok(None);
    }
    let (sketch, at) = listen(b, into, into + START, cancel, Some(beat_this::start))?;
    Ok(Some(Start { sketch, at }))
}

impl End {
    pub fn over_to(&self, next: &Start, options: Options) -> Option<Blend> {
        let longest = f64::from(options.longest.clamp(5, 12));
        let how = automatic(&self.sketch, self.at, &next.sketch, longest)?;
        Some(Blend { into: next.at + how.into, ..how })
    }

    /// Whether any song can go on from it beat on beat: not when it ends without a steady beat, or on a hit that is to
    /// ring out.
    pub fn steady(&self) -> bool {
        let s = &self.sketch;
        s.last_beat().is_some() && !strong_end(s, Sketch::usual(&s.level))
    }

    /// How well `next` follows, up to 1: by tempo, key, how long both can be heard and how loud they are. `None` when
    /// their beats do not meet for a while.
    pub fn fits(&self, next: &Start) -> Option<f32> {
        let (end, start) = (&self.sketch, &next.sketch);
        let speed = speed(end.last_beat()?, start.first_beat()?)?;
        // How long somebody wants it does not change which songs fit.
        let how = automatic(end, self.at, start, f64::MAX).filter(|how| how.long >= SMOOTH)?;
        let tempo = 1.0 - ((speed - 1.0).abs() / STRETCH) as f32;
        let key = alike(&end.key(), &start.key()).max(0.0);
        let long = (how.long / 8.0).min(1.0) as f32;
        let loud = 1.0 - louder(end, self.at, start, &how).max(1e-6).log2().abs().min(1.0);
        Some(0.3 * tempo + 0.35 * key + 0.2 * long + 0.15 * loud)
    }
}

/// So much of a song is heard for a `Part`, from about here on, in seconds and as a share of it.
const HEARD: f64 = 110.0;
const FROM: f64 = 0.15;
/// The best place to come in is looked for in this much of that.
const COMES: f64 = 50.0;
/// So much of both is looked at for that, and so long both are heard at most, in seconds.
const QUICK: f64 = 6.0;
const SWITCH: f64 = 2.6;

/// The middle of a song. From any place in it the next song may follow, and it begins where it is at its strongest.
pub struct Part {
    sketch: Sketch,
    at: f64,
    /// Which second of the song it is best begun at.
    pub begins: f64,
}

/// `None` for a song that is too short.
pub fn part(f: &Arc<TrackFile>, cancel: &Arc<AtomicBool>) -> Result<Option<Part>> {
    let (begin, end) = f.music();
    if end - begin < SHORT {
        return Ok(None);
    }
    let from = begin + (end - begin) * FROM;
    let (mut sketch, at) = listen(f, from, (from + HEARD).min(end), cancel, None)?;
    if sketch.steady() {
        sketch.sure = STEADY;
    }
    let begins = at + sketch.strongest();
    Ok(Some(Part { sketch, at, begins }))
}

impl Part {
    /// The second of the song after which nothing was heard.
    pub fn until(&self) -> f64 {
        self.at + self.sketch.level.len() as f64 * STEP
    }

    /// How it goes over into `next`: the middle of that is on the beat nearest to the second `middle`, and it does not
    /// begin before the second `from`.
    pub fn over_to(&self, from: f64, middle: f64, next: &Part) -> Blend {
        let begins = (from - NEAR + QUICK).max(self.at);
        let end = self.sketch.part(begins - self.at, from + QUICK * 1.5 - self.at);
        let start = next.sketch.part(next.begins - next.at, next.begins - next.at + START);
        let out = |long: f64| (middle - long / 2.0).max(from);
        let long = SWITCH;
        let plain = Blend { out: out(long), into: next.begins, long, turn: long, speed: 1.0, level: 0.0, echo: 0.0 };
        let Some(how) = automatic(&end, begins, &start, QUICK) else { return plain };
        let into = next.begins + how.into;
        let Some(Beat { period: beat, .. }) = end.last_beat() else {
            let long = how.long.min(SWITCH);
            return Blend { out: out(long), into, long, turn: how.turn.min(long), ..how };
        };
        let long = how.long.min((SWITCH / beat).floor().max(1.0) * beat);
        // Any other bar does as well as the one that was chosen: the song goes on. From there it goes back by whole
        // beats, in both songs, so that their bars still meet.
        let first = (out(long) - beat / 2.0).max(from);
        let late = (how.out - first).rem_euclid(beat * 4.0);
        let back = (late / beat).floor() * beat;
        let mut into = if how.echo > 0.0 { into } else { into - back * how.speed };
        if into < next.at {
            into += beat * 4.0 * how.speed;
        }
        Blend { out: first + late - back, into, long, turn: how.turn.min(long), ..how }
    }
}

type Models = fn(&mut Sketch, &beat_this::Audio, &AtomicBool) -> Option<()>;

/// A part of a song, and which second it really begins at.
fn listen(
    f: &Arc<TrackFile>,
    from: f64,
    to: f64,
    cancel: &Arc<AtomicBool>,
    models: Option<Models>,
) -> Result<(Sketch, f64)> {
    let stopped = || if cancel.load(Relaxed) { Err(Error::Cancelled) } else { Ok(()) };
    let mut d = Sound::File(f.clone()).open(cancel)?;
    let at = if from > 0.0 { d.seek(Duration::from_secs_f64(from))?.as_secs_f64() } else { 0.0 };
    let (mut s, mut buf) = (Sketch::new(d.rate()), vec![]);
    let worker = models.and_then(|_| beat_this::worker());
    let mut audio = worker.map(|_| beat_this::Audio::new(d.rate(), (to - at).clamp(0., 55.) + 1.));
    while (s.level.len() as f64) < (to - at) / STEP && d.next(&mut buf)? {
        stopped()?;
        s.add(&buf);
        if let Some(a) = &mut audio {
            a.add(&buf)
        }
    }
    if let Some(why) = f.failure() {
        return Err(Error::Refused(why));
    }
    if let (Some(audio), Some(models)) = (audio, models)
        && models(&mut s, &audio, cancel).is_none()
    {
        stopped()?;
        crate::log::line("Beat This! unavailable, using signal analysis");
    }
    stopped()?;
    Ok((s, at))
}

// Compare a final hit with the surrounding music, not the silence after it.
fn strong_end(sketch: &Sketch, usual: f32) -> bool {
    let end = sketch.level.iter().rposition(|v| *v > usual * 0.08).map_or(0, |i| i + 1);
    let from = end.saturating_sub(45);
    let previous = &sketch.level[from.saturating_sub(400)..from];
    let peak = previous.iter().copied().fold(0.0, f32::max);
    sketch.level[from..end]
        .iter()
        .zip(&sketch.hits[from..end])
        .any(|(&v, &hit)| v > (usual * 1.6).max(peak * 1.12) && hit > 2.5)
}

fn automatic(end: &Sketch, at: f64, start: &Sketch, longest: f64) -> Option<Blend> {
    let a = Sketch::usual(&end.level);
    let b = Sketch::usual(&start.level);
    if a < 1e-6 || b < 1e-6 || strong_end(end, a) {
        return None;
    }
    let mut how = plan(end, at, start, longest);
    if how.long <= 0. {
        return None;
    }
    if how.into > 0. {
        // Start earlier by the same amount to keep the beats aligned.
        let lead = how.into / how.speed;
        if how.out < at + lead || lead > 3. {
            return None;
        }
        how.into = 0.;
        how.out -= lead;
        how.long += lead;
    }
    how.level = louder(end, at, start, &how).clamp(0.5, 1.25);
    Some(how)
}

/// How much louder the first is where they meet than the next in its first seconds.
fn louder(end: &Sketch, at: f64, start: &Sketch, how: &Blend) -> f32 {
    let (out, begun) = (how.out - at, start.begun());
    end.loud(out - 4.0, out + how.long / 2.0) / start.loud(begun, begun + how.long + 8.0).max(1e-6)
}

/// How fast the second must play for its beats to meet those of the first, when that is near enough to its own speed.
fn speed(a: Beat, b: Beat) -> Option<f64> {
    // Every second beat of a fast song meets every beat of a slow one.
    [1.0, 2.0, 0.5].map(|n| b.period * n / a.period).into_iter().find(|s| (s - 1.0).abs() <= STRETCH)
}

/// `end` begins `at` seconds into the first song and goes to its end; `start` is the beginning of the next.
fn plan(end: &Sketch, at: f64, start: &Sketch, longest: f64) -> Blend {
    let (over, into) = (end.over(), start.begun());
    let long = PLAIN.min(over);
    let plain = Blend { out: at + over - long, into, long, turn: long, speed: 1.0, level: 0.0, echo: 0.0 };
    let ((a0, a1), (b0, b1)) = (((over - NEAR).max(0.0), over), (into, into + NEAR));
    let (Some(a), Some(b)) = (end.last_beat(), start.first_beat()) else {
        let energy = |s: &Sketch, first: usize, last: usize| {
            let slice = &s.level[first.min(s.level.len())..last.min(s.level.len())];
            slice.iter().sum::<f32>() / slice.len().max(1) as f32
        };
        let tail = (over / STEP) as usize;
        let head = (into / STEP) as usize;
        if energy(end, tail.saturating_sub(100), tail) > Sketch::usual(&end.level) * 0.75
            && energy(start, head, head + 100) > Sketch::usual(&start.level) * 0.75
        {
            let short = long.min(2.);
            return Blend { out: at + over - short, long: short, turn: short, ..plain };
        }
        return apart(end, at, start, plain, 1.0, longest);
    };
    let same = speed(a, b);
    let speed = same.unwrap_or(1.0);
    let turn = match same {
        None => 4.0,
        Some(_) if a.period * BEATS > LONG => BEATS / 2.0,
        Some(_) => BEATS,
    } * a.period;
    // A quiet beginning is heard under the first song, which leaves when the next has become loud.
    let quiet = same.is_some() && start.as_loud_as(end).is_none_or(|t| t - into > turn * 0.75);
    let long = if quiet { turn * 2.0 } else { turn };
    // What the next one has before its first bar comes before the bar of the first.
    // With another tempo that is its first beat: the others would not meet any.
    let next = if same.is_some() { start.bar(b, b0, b1) } else { b };
    let bars = end.bar(a, a0, a1);
    let out = bars.before(over - long) - (next.after(into - b.period / 4.0) - into).max(0.0) / speed;
    if out < 0.0 {
        return apart(end, at, start, plain, 1.0, longest);
    }
    // Beats that do not meet are left behind as echoes of the first song.
    let echo = if same.is_some() { 0.0 } else { a.period / 2.0 };
    let mut mix = Blend { out, into, long, turn, speed, level: 0.0, echo };
    if !quiet && same.is_some() {
        // Keep the downbeat fixed. Enter later by whole bars when the two parts compete.
        let bar = bars.period;
        let levels = (Sketch::usual(&end.level), Sketch::usual(&start.level));
        let mut best = f32::INFINITY;
        for bars in [4., 2., 1.] {
            let span = bars * bar;
            if span > long + 1e-6 {
                continue;
            }
            let candidate = Blend { out: out + long - span, long: span, turn: span, ..mix };
            let score = overlap(end, start, candidate, levels) + 0.20 * (1. - (span / long) as f32);
            if score < best {
                best = score;
                mix = candidate;
            }
        }
    }
    mix.out += at;
    let mix = apart(end, at, start, mix, if same.is_some() { bars.period } else { a.period }, longest);
    if same.is_none() || end.voice.is_none() {
        return mix;
    }
    // Up to two bars earlier where a phrase begins there, unless words were lost by it.
    let from = mix.out - at;
    let begins = end.phrase(bars, 0.0, over).map(|p| p.before(from + bars.period / 2.0));
    let less = begins.map_or(0.0, |t| ((from - t) / bars.period).round() * bars.period);
    let earlier = Blend { out: mix.out - less, ..mix };
    let sung = (0..).map(|i| from + mix.long - less + i as f64 * 0.1).take_while(|t| *t < over).any(|t| end.sings(t));
    let fine = less > 0.0 && less < bars.period * 2.5 && less <= from && !sung;
    if fine && both(end, at, start, &earlier) <= VOICES { earlier } else { mix }
}

/// For how long both sing at once, in seconds. Where one of them is hardly heard, it does not matter.
fn both(end: &Sketch, at: f64, start: &Sketch, m: &Blend) -> f64 {
    let (from, to) = (m.turn * 0.2, m.long - m.turn * 0.2);
    let times = (0..).map(|i| from + i as f64 * 0.1).take_while(|t| *t < to);
    times.filter(|t| end.sings(m.out - at + t) && start.sings(m.into + t * m.speed)).count() as f64 * 0.1
}

/// The next one comes in later, by whole steps, for as long as both would sing or be heard for longer than `longest`;
/// and earlier where the first has no more words.
fn apart(end: &Sketch, at: f64, start: &Sketch, mut mix: Blend, step: f64, longest: f64) -> Blend {
    // The last words are heard, as far as there is sound for another step.
    let words = end.sung().filter(|t| *t <= end.over()).map_or(0.0, |t| t + at);
    while mix.out + mix.long < words && mix.out + mix.long + step <= at + end.end() + 0.5 {
        mix.out += step;
    }
    while mix.long - step >= LEAST && (mix.long > longest || both(end, at, start, &mix) > VOICES) {
        mix.out += step;
        mix.long -= step;
        mix.turn = mix.turn.min(mix.long);
    }
    // Nobody waits for the end of a long one without words. Music that nobody has sung to is left as it is.
    let idle = end.sung().map_or(0.0, |sung| (mix.out - at - sung - 1.0).min(OUTRO));
    if idle > 4.0 {
        mix.out -= (idle / step).floor() * step;
    }
    mix
}

// Sustained midrange and unrelated notes compete most near the middle of a fade.
fn overlap(end: &Sketch, start: &Sketch, mix: Blend, levels: (f32, f32)) -> f32 {
    let mut score = 0.;
    for i in 0..24 {
        let x = (i as f64 + 0.5) / 24.;
        let t = mix.long * x;
        let a = ((mix.out + t) / STEP) as usize;
        let b = ((mix.into + t * mix.speed) / STEP) as usize;
        let (Some(left), Some(right)) = (end.tones.get(a), start.tones.get(b)) else { continue };
        let dot = |p: &[f32; 12], q: &[f32; 12]| p.iter().zip(q).map(|(l, r)| l * r).sum::<f32>();
        let common = dot(left, right) / (dot(left, left) * dot(right, right)).sqrt().max(1e-9);
        let presence = |s: &Sketch, j: usize, typical: f32| s.middle[j] / s.level[j].max(typical).max(1e-6);
        let weight = (4. * x * (1. - x)) as f32;
        score += weight * presence(end, a, levels.0) * presence(start, b, levels.1) * (1. - common.clamp(0., 1.));
    }
    score * mix.long as f32 / 24.
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(end: &Sketch, at: f64, start: &Sketch) -> Blend {
        super::plan(end, at, start, f64::MAX)
    }

    const RATE: u32 = 48000;

    /// A drum every `period` seconds from `first` on, over a quiet chord, with silence around it.
    fn drums(period: f64, first: f64, from: f64, to: f64, long: f64) -> Sketch {
        song(period, first, from, to, long, |_| 1.0, |_| 220.0)
    }

    fn song(
        period: f64,
        first: f64,
        from: f64,
        to: f64,
        long: f64,
        loud: fn(f64) -> f64,
        note: fn(f64) -> f64,
    ) -> Sketch {
        let mut s = Sketch::new(RATE);
        let mut noise = 1u32;
        let sound: Vec<f32> = (0..(long * RATE as f64) as usize)
            .flat_map(|i| {
                let t = i as f64 / RATE as f64;
                noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                let x = if (from..to).contains(&t) {
                    let since = (t - first).rem_euclid(period);
                    let chord = (t * note(t) * std::f64::consts::TAU).sin() * 0.05;
                    chord + (-since * 30.0).exp() * 0.5 * (noise as f64 / u32::MAX as f64 - 0.5)
                } else {
                    0.0
                };
                [(x * loud(t)) as f32; 2]
            })
            .collect();
        s.add(&sound);
        s
    }

    /// How far a time is from the nearest beat.
    fn off(t: f64, period: f64, first: f64) -> f64 {
        let r = (t - first).rem_euclid(period);
        r.min(period - r)
    }

    #[test]
    fn fixed_fades_keep_speed_and_respect_short_tracks() {
        let m = fixed((0., 90.), (2., 80.), 6).unwrap();
        assert_eq!((m.out, m.into, m.long, m.turn, m.speed), (84., 2., 6., 6., 1.));
        assert!(fixed((0., 12.), (0., 90.), 8).is_none());
        assert_eq!(fixed((0., 25.), (0., 50.), 255).unwrap().long, 12.);
    }

    #[test]
    fn old_blend_settings_choose_automatic_and_protect_albums() {
        use crate::{model::Track, store::Settings};
        let s: Settings = serde_json::from_str(r#"{"blend":true}"#).unwrap();
        assert!(s.blend && !s.transitions.fixed);
        let a = Track { album_id: Some("album".into()), video_id: "a".into(), ..Default::default() };
        let b = Track { video_id: "b".into(), ..a.clone() };
        assert!(!s.transitions.allows(&a, &b));
        assert!(Options { albums: false, ..s.transitions }.allows(&a, &b));
    }

    #[test]
    fn from_the_middle_the_next_comes_in_when_it_should_and_on_the_beat() {
        let path = format!("{}/TESTDATA/beat-120.webm", env!("CARGO_MANIFEST_DIR"));
        let f = TrackFile::finished(path.as_ref(), crate::formats::Container::WebM, 90_008);
        let p = part(&f, &Arc::default()).unwrap().unwrap();
        for from in [25.0, 40.3, 61.7] {
            for wait in [0.0, 2.2, 3.1] {
                let how = p.over_to(from, from + wait, &p);
                assert!(how.long <= SWITCH && (how.speed - 1.0).abs() < 0.01, "{how:?}");
                let best = (from + wait).max(from + how.long / 2.0);
                assert!(how.out >= from && (how.out + how.long / 2.0 - best).abs() < 0.51, "{from} {wait}: {how:?}");
                // Two a second in both, so they meet when the places are whole beats apart.
                assert!(off(how.out - how.into, 0.5, 0.0) < 0.02, "{how:?}");
            }
        }
    }

    #[test]
    fn a_strong_last_hit_keeps_its_ending() {
        let mut a = Sketch::new(RATE);
        a.level = vec![0.25; 2400];
        a.hits = vec![0.; 2400];
        a.level[2380] = 0.9;
        a.hits[2380] = 4.;
        assert!(automatic(&a, 0., &a, f64::MAX).is_none());
    }

    #[test]
    fn the_beats_of_both_meet() {
        // 120 a minute, over at 27 s of the 30; the next has 122, after 1.2 s of silence.
        let (a, b) = (60.0 / 120.0, 60.0 / 122.0);
        let end = drums(a, 0.13, 0.0, 27.0, 30.0);
        let start = drums(b, 1.5, 1.2, 30.0, 30.0);
        let m = plan(&end, 170.0, &start);
        assert!((m.into - 1.2).abs() < 0.02, "{m:?}");
        assert!((m.long - 16.0 * a).abs() < 0.01, "{m:?}");
        assert!((m.speed - b / a).abs() < 0.002, "{m:?}");
        assert!(m.out + m.long <= 197.05 && m.out + m.long > 194.4, "{m:?}");
        // The next one's beats, as they come out, on those of the first: at the start and at the end.
        for n in [0.0, 8.0, 15.0] {
            let heard = m.out - 170.0 + (1.5 + n * b - m.into) / m.speed;
            assert!(off(heard, a, 0.13) < 0.012, "beat {n} is off by {} s: {m:?}", off(heard, a, 0.13));
        }
    }

    #[test]
    fn a_smooth_follower_has_the_same_beat() {
        let end = drums(0.5, 0.1, 0.0, 30.0, 30.0);
        // Without a final hit that stands out.
        let end = End { sketch: end, at: 100.0 };
        let fits = |sketch| end.fits(&Start { sketch, at: 0.0 });
        let next = |period| fits(drums(period, 0.3, 0.0, 30.0, 30.0));
        let [same, near, half] = [0.5, 0.52, 1.0].map(|p| next(p).unwrap());
        assert!(same > 0.9 && near < same && half > near, "{same} {near} {half}");
        // In another key, and in one so far away that they cannot be heard together for long.
        let key = |hz| fits(song(0.5, 0.3, 0.0, 30.0, 30.0, |_| 1.0, hz));
        assert!(key(|_| 311.13).is_none_or(|other| other < same - 0.2));
        assert!(key(|t| if t < 15.0 { 220.0 } else { 311.13 }).unwrap() < same);
        // With another tempo, and a chord alone.
        assert!(end.steady() && next(0.62).is_none() && fits(drums(100.0, -9.0, 0.0, 30.0, 30.0)).is_none());
        assert!(!End { sketch: drums(100.0, -9.0, 0.0, 30.0, 30.0), at: 0.0 }.steady());
    }

    #[test]
    fn the_last_words_are_waited_for() {
        // Quiet from 32 s on.
        let mut s = song(0.5, 0.0, 0.0, 45.0, 45.0, |t| if t < 32.0 { 1.0 } else { 0.3 }, |_| 220.0);
        let early = s.over();
        let mut over = |until: f64| {
            s.voice =
                Some(Voice { at: 10.0, step: 0.1, sung: (0..350).map(|i| 10.0 + i as f64 * 0.1 < until).collect() });
            s.over()
        };
        assert!(early < 40.0, "{early}");
        assert!((over(early + 5.0) - early - 5.5).abs() < 0.2);
        // One that is sung to for longer fades.
        assert_eq!((over(20.0), over(early + 5.0) > early), (early, true));
        s.voice = Some(Voice { at: 0.0, step: 0.1, sung: vec![true; 450] });
        assert_eq!(s.over() > early, 45.0 - early <= WORDS);
        // Where the bars would have it leave before the last word, it stays for another.
        let (mut end, start) = (drums(0.5, 0.0, 0.0, 41.0, 45.0), drums(0.5, 0.0, 0.0, 24.0, 24.0));
        let free = plan(&end, 0.0, &start);
        let until = free.out + free.long + 0.3;
        end.voice = Some(Voice { at: 0.0, step: 0.1, sung: (0..450).map(|i| (i as f64 * 0.1) < until).collect() });
        let how = plan(&end, 0.0, &start);
        assert!((how.out - free.out - 2.0).abs() < 0.05 || free.out + free.long + 2.0 > 41.5, "{free:?} {how:?}");
    }

    #[test]
    fn a_long_end_without_words_is_left_early() {
        let (mut end, start) = (drums(0.5, 0.0, 0.0, 45.0, 45.0), drums(0.5, 0.0, 0.0, 24.0, 24.0));
        let free = plan(&end, 100.0, &start);
        let mut out = |until: f64| {
            let sung = (0..350).map(|i| 10.0 + i as f64 * 0.1 < until).collect();
            end.voice = Some(Voice { at: 10.0, step: 0.1, sung });
            let how = plan(&end, 100.0, &start);
            assert_eq!(how.long, free.long);
            free.out - how.out
        };
        // Soon after the last word, by whole bars.
        let less = out(27.0);
        assert!((free.out - 100.0 - less - 28.0).abs() < 2.01 && less > 4.0, "{free:?} {less}");
        assert!((less / 2.0 - (less / 2.0).round()).abs() < 0.03, "{less}");
        // Not by more than 16 s, and not for a few seconds, nor when nobody sang.
        assert!((out(12.0) - 16.0).abs() < 0.1);
        assert_eq!((out(free.out - 104.0), out(0.0)), (0.0, 0.0));
    }

    #[test]
    fn a_louder_song_is_brought_in_as_loud_as_the_last() {
        let loud = |g: f32| {
            let mut s = drums(0.5, 0.0, 0.0, 30.0, 30.0);
            s.level.iter_mut().for_each(|l| *l *= g);
            s
        };
        let level = |a, b| automatic(&loud(a), 0.0, &loud(b), 12.0).unwrap().level;
        assert!((level(1.0, 1.0) - 1.0).abs() < 0.05);
        assert!((level(0.7, 1.0) - 0.7).abs() < 0.05);
        assert_eq!((level(0.2, 1.0), level(1.0, 0.2)), (0.5, 1.25));
    }

    #[test]
    fn a_phrase_is_where_the_music_changes() {
        // Two chords in turn, of four bars each, from 3 s on: a bar lasts 2 s.
        let chord = |t: f64| if (t - 3.0).rem_euclid(16.0) < 8.0 { 220.0 } else { 293.66 };
        let s = song(0.5, 1.0, 0.0, 45.0, 45.0, |_| 1.0, chord);
        let bar = Beat { period: 2.0, first: 1.0, sure: 9.0 };
        let p = s.phrase(bar, 0.0, 45.0).unwrap();
        assert_eq!((p.period, (p.first - 3.0).rem_euclid(8.0)), (8.0, 0.0));
        assert!(drums(0.5, 1.0, 0.0, 45.0, 45.0).phrase(bar, 0.0, 45.0).is_none());
    }

    #[test]
    fn two_voices_are_kept_apart_on_the_bar() {
        let voice = |at: f64, from: f64, to: f64| {
            let sung = (0..120).map(|i| (from..to).contains(&(at + i as f64 * 0.1))).collect();
            Some(Voice { at, step: 0.1, sung })
        };
        let (mut end, mut start) = (drums(0.5, 0.0, 0.0, 40.0, 45.0), drums(0.5, 0.0, 0.0, 24.0, 24.0));
        let free = plan(&end, 100.0, &start);
        // Only one of them sings.
        end.voice = voice(28.0, 28.0, 40.0);
        start.voice = voice(0.0, 20.0, 24.0);
        assert_eq!(plan(&end, 100.0, &start), free);
        // The first sings until four seconds before its end, the next from its first second on.
        end.voice = voice(28.0, 28.0, 36.0);
        start.voice = voice(0.0, 1.0, 12.0);
        let mix = plan(&end, 100.0, &start);
        assert!(mix.long < free.long && mix.long >= LEAST, "{free:?} {mix:?}");
        assert!((mix.out + mix.long - free.out - free.long).abs() < 1e-6, "{free:?} {mix:?}");
        let bars = (mix.out - free.out) / 2.0;
        assert!((bars - bars.round()).abs() < 0.03, "{free:?} {mix:?}");
        // No longer than somebody wants it, and still by whole bars.
        (end.voice, start.voice) = (None, None);
        let short = super::plan(&end, 100.0, &start, 5.0);
        assert!(short.long <= 5.0 && short.long > 2.5, "{short:?}");
        let bars = (short.out - free.out) / 2.0;
        assert!((bars - bars.round()).abs() < 0.03, "{free:?} {short:?}");
        // Without a beat too.
        let (mut end, mut start) = (drums(9.0, 5.0, 0.0, 40.0, 45.0), drums(9.0, 5.0, 0.0, 24.0, 24.0));
        let free = plan(&end, 0.0, &start);
        (end.voice, start.voice) = (voice(28.0, 28.0, 40.0), voice(0.0, 0.0, 12.0));
        assert!(plan(&end, 0.0, &start).long < free.long);
        (end.voice, start.voice) = (None, None);
        assert!(super::plan(&end, 0.0, &start, 5.0).long <= 5.0);
    }

    #[test]
    fn half_as_many_beats_meet_too() {
        let m = plan(&drums(0.35, 0.1, 0.0, 30.0, 30.0), 100.0, &drums(0.70, 0.3, 0.0, 30.0, 30.0));
        assert!((m.speed - 1.0).abs() < 0.003, "{m:?}");
        assert!((m.long - 16.0 * 0.35).abs() < 0.02, "{m:?}");
    }

    #[test]
    fn with_another_tempo_the_first_beat_falls_on_a_beat() {
        let m = plan(&drums(0.5, 0.1, 0.0, 30.0, 30.0), 100.0, &drums(0.62, 0.3, 0.0, 30.0, 30.0));
        // It is heard again on its own beat as it leaves.
        assert!(m.speed == 1.0 && (m.echo - 0.25).abs() < 0.01, "{m:?}");
        // A single bar avoids a long overlap between incompatible beats.
        assert!((m.long - 2.0).abs() < 0.05, "{m:?}");
        assert!(off(m.out - 100.0 + 0.3 - m.into, 0.5, 0.1) < 0.012, "{m:?}");
        // Less than a bar may be left out.
        assert!(m.out + m.long > 127.4, "{m:?}");
    }

    #[test]
    fn a_repeated_final_drum_is_not_an_isolated_ending() {
        let mut s = Sketch::new(RATE);
        s.level = vec![0.2; 1000];
        s.hits = vec![0.; 1000];
        for i in (10..1000).step_by(50) {
            s.level[i] = 0.7;
            s.hits[i] = 4.;
        }
        assert!(!strong_end(&s, 0.2));
        s.level[960] = 1.;
        assert!(strong_end(&s, 0.2));
    }

    #[test]
    fn incompatible_sustained_notes_use_a_shorter_aligned_fade() {
        let end = drums(0.5, 0.1, 0., 30., 30.);
        let mut start = drums(0.5, 0.1, 0., 30., 30.);
        let clean = plan(&end, 0., &start);
        for tones in &mut start.tones {
            *tones = [0.; 12];
            tones[6] = 1.;
        }
        let clash = plan(&end, 0., &start);
        assert!(clash.long < clean.long, "{clean:?} {clash:?}");
        assert!((clash.long + clash.out - clean.long - clean.out).abs() < 0.01);
        assert!(off(clash.out, 2., clean.out) < 0.01);
    }

    #[test]
    fn a_bar_meets_a_bar() {
        // Another chord every 2 s, from 1.1 s on in the first and from 0.8 s on in the next.
        let chord = |t: f64| if (t - 1.1).rem_euclid(4.0) < 2.0 { 220.0 } else { 293.66 };
        let next = |t: f64| if (t - 0.8).rem_euclid(4.0) < 2.0 { 220.0 } else { 293.66 };
        let end = song(0.5, 0.1, 0.0, 30.0, 30.0, |_| 1.0, chord);
        let start = song(0.5, 0.3, 0.0, 30.0, 30.0, |_| 1.0, next);
        let m = plan(&end, 100.0, &start);
        assert!(off(m.out - 100.0 + 0.8 - m.into, 2.0, 1.1) < 0.02, "{m:?}");
    }

    #[test]
    fn a_song_that_fades_is_left_as_the_fade_begins() {
        // From 25 s to 40 s of the 45, and one that only ends quietly.
        let fading = song(0.5, 0.1, 0.0, 40.0, 45.0, |t| ((40.0 - t) / 15.0).clamp(0.0, 1.0), |_| 220.0);
        let over = fading.over();
        assert!((31.0..34.0).contains(&over), "{over}");
        let m = plan(&fading, 100.0, &drums(0.5, 0.3, 0.0, 30.0, 30.0));
        assert!((121.0..126.0).contains(&m.out), "{m:?}");
        let quiet =
            song(0.5, 0.1, 0.0, 40.0, 45.0, |t| if t < 20.0 { 1.0 } else { 0.3 + 0.1 * (t * 1.5).sin() }, |_| 220.0);
        assert!((quiet.over() - 34.0).abs() < 0.3, "{}", quiet.over());
    }

    #[test]
    fn a_quiet_beginning_is_heard_under_the_first() {
        let start = song(0.5, 0.1, 0.0, 30.0, 30.0, |t| if t < 12.0 { 0.2 } else { 1.0 }, |_| 220.0);
        let end = drums(0.5, 0.1, 0.0, 45.0, 45.0);
        let loud = start.as_loud_as(&end).unwrap();
        assert!((loud - 11.5).abs() < 0.6, "{loud}");
        let m = plan(&end, 100.0, &start);
        assert!((m.turn - 8.0).abs() < 0.02 && (m.long - 16.0).abs() < 0.04, "{m:?}");
        assert!(m.out + m.long > 141.0 && m.out + m.long <= 145.05, "{m:?}");
    }

    #[test]
    fn without_a_beat_it_is_a_plain_fade() {
        // A chord alone.
        let end = drums(100.0, -9.0, 0.0, 30.0, 30.0);
        let mut start = drums(0.5, 0.3, 0.0, 30.0, 30.0);
        let short = plan(&end, 100.0, &start);
        assert_eq!((short.speed, short.long), (1.0, 2.0));
        for level in &mut start.level[..200] {
            *level *= 0.2;
        }
        let m = plan(&end, 100.0, &start);
        assert_eq!((m.speed, m.long), (1.0, PLAIN));
        assert!((m.out + m.long - 130.0).abs() < 0.05, "{m:?}");
    }

    #[test]
    fn silence_and_very_little_do_no_harm() {
        let nothing = Sketch::new(RATE);
        let m = plan(&nothing, 5.0, &nothing);
        assert!(m.out >= 5.0 && m.long == 0.0 && m.speed == 1.0, "{m:?}");
        let quiet = drums(0.5, 0.0, 9.0, 9.0, 2.0);
        assert!(plan(&quiet, 5.0, &quiet).out >= 5.0);
    }
}
