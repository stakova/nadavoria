pub mod account;
pub mod cache;
pub mod catalog;
pub mod decode;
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
pub mod parse;
pub mod player;
pub mod queue;
pub mod resolver;
pub mod selftest;
pub mod store;
pub mod theme;
#[cfg(test)]
#[allow(dead_code)]
mod testserver;
pub mod ui;

slint::include_modules!();
