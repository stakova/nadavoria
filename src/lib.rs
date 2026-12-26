pub mod account;
pub mod cache;
pub mod catalog;
pub mod decode;
pub mod discord;
pub mod engine;
pub mod error;
pub mod fallback;
pub mod formats;
pub mod innertube;
pub mod live;
pub mod log;
pub mod lyrics;
pub mod model;
pub mod net;
pub mod pack;
pub mod parse;
pub mod player;
pub mod queue;
pub mod resolver;
pub mod romaji;
pub mod selftest;
pub mod shop;
pub mod signin;
pub mod store;
#[cfg(test)]
#[allow(dead_code)]
mod testserver;
pub mod theme;
pub mod tone;
pub mod ui;
pub mod update;

slint::include_modules!();
