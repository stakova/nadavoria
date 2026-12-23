pub mod catalog;
pub mod error;
pub mod formats;
pub mod innertube;
pub mod log;
pub mod model;
pub mod net;
pub mod parse;
pub mod resolver;
pub mod selftest;
#[cfg(test)]
#[allow(dead_code)]
mod testserver;

slint::include_modules!();
