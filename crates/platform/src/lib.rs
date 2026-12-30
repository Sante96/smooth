//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
pub mod agents;
pub mod apps;
pub mod ask;
pub mod audio;
pub mod backdrop;
pub mod badges;
pub mod boxes;
pub mod calendars;
pub mod carry;
pub mod clipboard;
pub mod copilot;
mod counters;
pub mod desks;
pub mod dialogs;
pub mod downloads;
pub mod drives;
pub mod files;
mod find;
pub mod folder;
pub mod glance;
mod gpu;
mod headset;
pub mod hotspot;
pub mod image;
pub mod indicator;
pub mod jumps;
pub mod keyboard;
pub mod keys;
pub mod known;
mod marks;
pub mod media;
pub mod menus;
pub mod net;
pub mod night;
pub mod notify;
pub mod ocr;
pub mod onto;
pub mod opencode;
pub mod place;
pub mod places;
pub mod power;
pub mod privacy;
mod pull;
pub mod right;
mod rubber;
mod scrollbar;
mod slide;
pub mod sqlite;
pub mod stats;
mod subclass;
pub mod taskbar;
pub mod theirs;
mod titles;
pub mod tray;
pub mod util;
pub mod vault;
pub mod vpn;
pub mod wallpaper;
pub mod web;
mod wheel;
pub mod wins;

use std::sync::Arc;

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

pub use wheel::Beat;
pub use windows::core::{Error, Result};
