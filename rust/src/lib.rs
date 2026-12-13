pub mod convert;
pub mod db;
pub mod install;
pub mod model;
pub mod os;
pub mod pkg;
pub mod recipe;
pub mod repo;
pub mod resolve;
pub mod search;
pub mod tui;
pub mod util;
pub mod vercmp;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
