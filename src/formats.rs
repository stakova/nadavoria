//! Which of a player answer's audio formats to play.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::net::query;

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub enum Quality {
    #[default]
    Best,
    DataSaver,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Container {
    WebM,
    M4a,
    /// Bare AAC frames, as live streams have them.
    Aac,
}

impl Container {
    pub fn ext(self) -> &'static str {
        match self {
            Container::WebM => "webm",
            Container::M4a => "m4a",
            Container::Aac => "aac",
        }
    }
}

#[derive(Debug)]
pub struct Picked {
    pub url: String,
    pub itag: u32,
    pub container: Container,
    pub bitrate: u32,
    pub size: Option<u64>,
    pub duration_ms: u64,
}

/// YouTube writes 64-bit numbers as strings.
fn number(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0)
}

/// Plays as it comes: whole, stereo at most, not processed, and with no challenge to solve.
fn plain(f: &Value, length_ms: u64) -> bool {
    let empty = |v: &Value| match v {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        Value::String(s) => s.is_empty(),
        _ => false,
    };
    let duration = number(&f["approxDurationMs"]);
    f["isDrc"] != Value::Bool(true)
        && empty(&f["drmFamilies"])
        && f["type"] != "FORMAT_STREAM_TYPE_OTF"
        && f["targetDurationSec"].as_f64().unwrap_or(0.0) == 0.0
        && number(&f["audioChannels"]) <= 2
        && empty(&f["spatialAudioType"])
        && f["url"].as_str().is_some_and(|u| u.starts_with("http") && query(u, "n").is_none())
        && (duration == 0 || duration * 2 >= length_ms)
}

/// 0 for the original audio, more for what should only play when nothing better is there.
fn track_rank(f: &Value) -> u8 {
    let track = &f["audioTrack"];
    let name = track["displayName"].as_str().unwrap_or("").to_lowercase();
    if name.contains("descriptive") {
        3
    } else if track.is_null() || name.ends_with("original") {
        0
    } else if track["audioIsDefault"] == Value::Bool(true) {
        1
    } else {
        2
    }
}

pub fn pick_audio(answer: &Value, q: Quality) -> Option<Picked> {
    let length_ms = number(&answer["videoDetails"]["lengthSeconds"]) * 1000;
    let mut best: Option<((u8, u8, i64), &Value, Container)> = None;
    for f in answer["streamingData"]["adaptiveFormats"].as_array()? {
        let mime = f["mimeType"].as_str().unwrap_or("");
        let container = if mime.starts_with("audio/webm") && mime.contains("opus") {
            Container::WebM
        } else if mime.starts_with("audio/mp4") && mime.contains("mp4a.40.2") {
            Container::M4a
        } else {
            continue; // HE-AAC (itag 139) among others: the decoder has no SBR
        };
        if !plain(f, length_ms) {
            continue;
        }
        let bitrate = number(&f["bitrate"]) as i64;
        let key =
            (track_rank(f), u8::from(container == Container::M4a), if q == Quality::Best { -bitrate } else { bitrate });
        if best.as_ref().is_none_or(|(k, ..)| key < *k) {
            best = Some((key, f, container));
        }
    }
    let (_, f, container) = best?;
    let duration = number(&f["approxDurationMs"]);
    Some(Picked {
        url: f["url"].as_str()?.into(),
        itag: number(&f["itag"]) as u32,
        container,
        bitrate: number(&f["bitrate"]) as u32,
        size: Some(number(&f["contentLength"])).filter(|s| *s > 0),
        duration_ms: if duration > 0 { duration } else { length_ms },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::fixture;

    fn load(name: &str) -> Value {
        fixture(name, "https://m.test")
    }

    fn keep(mut v: Value, f: impl Fn(&Value) -> bool) -> Value {
        v["streamingData"]["adaptiveFormats"].as_array_mut().unwrap().retain(|x| f(x));
        v
    }

    #[test]
    fn best_opus_and_smallest_opus() {
        let v = load("visionos-player");
        let p = pick_audio(&v, Quality::Best).unwrap();
        assert_eq!((p.itag, p.bitrate, p.size, p.container), (251, 128000, Some(2000000), Container::WebM));
        assert!((200_379..=200_401).contains(&p.duration_ms));
        assert!(p.url.starts_with("https://m.test/videoplayback"));
        assert_eq!(pick_audio(&v, Quality::DataSaver).unwrap().itag, 249);
    }

    #[test]
    fn never_the_drc_twin() {
        let p = pick_audio(&load("visionos-player-drc"), Quality::Best).unwrap();
        assert_eq!((p.itag, p.bitrate), (251, 96000));
    }

    #[test]
    fn original_track_of_a_dubbed_video() {
        let p = pick_audio(&load("visionos-player-dubbed"), Quality::Best).unwrap();
        assert_eq!((p.itag, p.bitrate), (251, 140000));
    }

    #[test]
    fn aac_when_no_opus_and_never_he_aac() {
        let aac = keep(load("visionos-player"), |f| !f["mimeType"].as_str().unwrap().contains("opus"));
        let p = pick_audio(&aac, Quality::Best).unwrap();
        assert_eq!((p.itag, p.container), (140, Container::M4a));
        assert!(pick_audio(&keep(aac, |f| f["itag"] == 139), Quality::Best).is_none());
    }

    #[test]
    fn truncated_streams_lose() {
        let mut v = load("visionos-player");
        for f in v["streamingData"]["adaptiveFormats"].as_array_mut().unwrap() {
            f["approxDurationMs"] = "60000".into();
        }
        assert!(pick_audio(&v, Quality::Best).is_none());
    }
}
