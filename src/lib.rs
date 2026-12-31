pub mod account;
pub mod app;
pub mod blend;
#[cfg(windows)]
pub mod browser;
pub mod cache;
pub mod catalog;
pub mod decode;
#[cfg(windows)]
pub mod discord;
pub mod engine;
pub mod equalizer;
pub mod error;
pub mod fallback;
pub mod formats;
pub mod genres;
pub mod innertube;
pub mod live;
pub mod log;
pub mod lyrics;
pub mod matching;
pub mod model;
pub mod net;
pub mod os;
pub mod pack;
pub mod parse;
pub mod player;
pub mod plays;
pub mod queue;
pub mod rate;
pub mod recap;
pub mod resolver;
pub mod romaji;
pub mod room;
pub mod selftest;
pub mod shop;
#[cfg(windows)]
pub mod signin;
pub mod skips;
pub mod spotify;
pub mod store;
pub mod stretch;
#[cfg(test)]
#[allow(dead_code)]
mod testserver;
pub mod theme;
pub mod tone;
pub mod ui;
pub mod update;

slint::include_modules!();
