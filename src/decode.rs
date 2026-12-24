//! A track file to stereo samples, with seeks that land where asked.

use std::{sync::LazyLock, time::Duration};

use symphonia::core::{
    codecs::{
        audio::{AudioDecoder, AudioDecoderOptions},
        registry::CodecRegistry,
    },
    errors::Error as MediaError,
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType, probe::Hint},
    io::{MediaSource, MediaSourceStream},
    meta::MetadataOptions,
    units::{Time, TimeBase, Timestamp},
};

use crate::{
    error::{Error, Result},
    formats::Container,
};

/// Opus needs this much run-up before its output is right.
const PRE_ROLL: f64 = 0.08;
/// Longer than a WebM cluster: a seek ends up anywhere in the cluster of its target.
const BACK_OFF: f64 = 10.0;

static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
    let mut r = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut r);
    r.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
    r
});

pub type MakeSource = Box<dyn Fn() -> Box<dyn MediaSource> + Send>;

pub struct Decoder {
    make: MakeSource,
    container: Container,
    open: Open,
    /// Decoded by a seek already, and not given out.
    ready: Option<Vec<f32>>,
}

struct Open {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    base: TimeBase,
    rate: u32,
    channels: usize,
    raw: Vec<f32>,
}

fn problem(e: MediaError) -> Error {
    match e {
        MediaError::IoError(e) => Error::Io(e),
        _ => Error::Unplayable("The audio of this track could not be read".into()),
    }
}

impl Open {
    fn new(make: &MakeSource, c: Container) -> Result<Open> {
        let mut hint = Hint::new();
        hint.with_extension(c.ext());
        let source = MediaSourceStream::new(make(), Default::default());
        let reader = symphonia::default::get_probe()
            .probe(&hint, source, FormatOptions::default(), MetadataOptions::default())
            .map_err(problem)?;
        let odd = || Error::Unplayable("This track has no audio this app can play".into());
        let track = reader.first_track(TrackType::Audio).ok_or_else(odd)?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(odd)?;
        let decoder = CODECS.make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(problem)?;
        let (rate, base) = (params.sample_rate.ok_or_else(odd)?, track.time_base.ok_or_else(odd)?);
        let channels = params.channels.as_ref().map_or(2, |c| c.count()).max(1);
        Ok(Open { track: track.id, base, rate, channels, decoder, reader, raw: vec![] })
    }

    fn secs(&self, ts: i64) -> f64 {
        self.base.calc_time_saturating(Timestamp::new(ts)).as_secs_f64()
    }

    /// The next packet's start time and stereo samples, which are empty when it ends before
    /// `skip_to`. `None` at the end.
    fn next(&mut self, skip_to: f64, out: &mut Vec<f32>) -> Result<Option<f64>> {
        loop {
            let packet = match self.reader.next_packet() {
                Ok(Some(p)) if p.track_id == self.track => p,
                Ok(Some(_)) => continue,
                Ok(None) => return Ok(None),
                Err(MediaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
                Err(e) => return Err(problem(e)),
            };
            let at = self.secs(packet.pts.get());
            out.clear();
            if self.secs(packet.pts.get().saturating_add_unsigned(packet.dur.get())) <= skip_to {
                return Ok(Some(at));
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    self.channels = buf.spec().channels().count().max(1);
                    self.rate = buf.spec().rate();
                    buf.copy_to_vec_interleaved::<f32>(&mut self.raw);
                }
                // One damaged packet is a click, not the end of the song.
                Err(MediaError::DecodeError(_)) => continue,
                Err(e) => return Err(problem(e)),
            }
            // shortcut: of more than two channels only the first two are heard; the formats asked for are stereo.
            let right = usize::from(self.channels > 1);
            out.extend(self.raw.chunks_exact(self.channels).flat_map(|f| [f[0], f[right]]));
            return Ok(Some(at));
        }
    }
}

impl Decoder {
    /// `make` opens the bytes anew; it is called again for every seek.
    pub fn open(make: MakeSource, container: Container) -> Result<Decoder> {
        let open = Open::new(&make, container)?;
        Ok(Decoder { make, container, open, ready: None })
    }

    pub fn rate(&self) -> u32 {
        self.open.rate
    }

    /// Fills `out` with the next stereo samples; `false` at the end.
    pub fn next(&mut self, out: &mut Vec<f32>) -> Result<bool> {
        if let Some(v) = self.ready.take() {
            *out = v;
            return Ok(!out.is_empty());
        }
        loop {
            match self.open.next(f64::MIN, out)? {
                None => return Ok(false),
                Some(_) if !out.is_empty() => return Ok(true),
                Some(_) => {} // all of it was encoder delay
            }
        }
    }

    /// Goes to `to` and says where it landed; past the end, `next` is at its end.
    pub fn seek(&mut self, to: Duration) -> Result<Duration> {
        let target = to.as_secs_f64();
        let mut ask = if self.container == Container::WebM { target - BACK_OFF } else { target };
        loop {
            // Anew each time: a reader neither seeks after its end nor always forgets what it had read.
            self.open = Open::new(&self.make, self.container)?;
            if ask <= 0.0 {
                break;
            }
            let time = Time::try_new(ask as i64, (ask.fract() * 1e9) as u32).unwrap_or_default();
            let o = &mut self.open;
            match o.reader.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(o.track) }) {
                Ok(s) if o.secs(s.actual_ts.get()) <= target => break,
                Err(MediaError::IoError(e)) if e.kind() != std::io::ErrorKind::UnexpectedEof => return Err(e.into()),
                _ => ask -= BACK_OFF,
            }
        }
        let mut out = vec![];
        while let Some(at) = self.open.next(target - PRE_ROLL, &mut out)? {
            let early = ((target - at).max(0.0) * self.open.rate as f64) as usize * 2;
            if early < out.len() {
                out.drain(..early);
                self.ready = Some(out);
                return Ok(Duration::from_secs_f64(target));
            }
        }
        self.ready = Some(vec![]);
        Ok(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(name: &'static str) -> Decoder {
        let c = if name.ends_with("webm") { Container::WebM } else { Container::M4a };
        let make = move || -> Box<dyn MediaSource> {
            Box::new(std::fs::File::open(format!("{}/TESTDATA/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap())
        };
        Decoder::open(Box::new(make), c).unwrap()
    }
    fn rest(d: &mut Decoder) -> Vec<f32> {
        let (mut all, mut buf) = (vec![], vec![]);
        while d.next(&mut buf).unwrap() {
            all.extend_from_slice(&buf);
        }
        all
    }
    fn secs(d: &Decoder, v: &[f32]) -> f64 {
        v.len() as f64 / 2.0 / d.rate() as f64
    }
    const BOTH: [(&str, u32); 2] = [("tone.webm", 48000), ("tone.m4a", 44100)];

    #[test]
    fn whole_file_in_stereo() {
        for (name, rate) in BOTH {
            let mut d = open(name);
            let v = rest(&mut d);
            assert_eq!(d.rate(), rate);
            assert!((secs(&d, &v) - 12.0).abs() < 0.05, "{name} {}", secs(&d, &v));
            let apart = v.chunks(2).map(|f| (f[0] - f[1]).abs()).fold(0.0, f32::max);
            assert!(apart < 1e-3, "{name} {apart}");
            let from = 5 * rate as usize;
            let second: Vec<f32> = v.chunks(2).skip(from).take(rate as usize).map(|f| f[0]).collect();
            let ups = second.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!((438..=442).contains(&ups), "{name} {ups}");
        }
    }

    #[test]
    fn mono_plays_on_both_sides() {
        let mut d = open("tone-mono.webm");
        let v = rest(&mut d);
        assert!((secs(&d, &v) - 1.0).abs() < 0.05 && v.chunks(2).all(|f| f[0] == f[1]));
        assert!(v.iter().any(|s| s.abs() > 0.05));
    }

    #[test]
    fn seek_lands_on_target() {
        for (name, _) in BOTH {
            let mut d = open(name);
            for t in [0.0, 0.02, 3.0, 5.0, 7.3, 11.0, 2.0] {
                let landed = d.seek(Duration::from_secs_f64(t)).unwrap().as_secs_f64();
                assert!(landed <= t + 1e-6 && t - landed <= 0.03, "{name}: {t} -> {landed}");
                let v = rest(&mut d);
                assert!((secs(&d, &v) - (12.0 - landed)).abs() < 0.05, "{name}: {t} left {}", secs(&d, &v));
            }
        }
    }

    #[test]
    fn seek_past_the_end_is_the_end() {
        for (name, _) in BOTH {
            let mut d = open(name);
            d.seek(Duration::from_secs(60)).unwrap();
            assert!(!d.next(&mut vec![]).unwrap());
            d.seek(Duration::from_secs(1)).unwrap();
            assert!(d.next(&mut vec![]).unwrap());
        }
    }

    #[test]
    fn not_audio_is_an_error() {
        let make = || -> Box<dyn MediaSource> { Box::new(std::io::Cursor::new(vec![7u8; 5000])) };
        assert!(Decoder::open(Box::new(make), Container::WebM).is_err());
    }
}
