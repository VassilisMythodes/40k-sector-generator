//! The files that every program works on.
//!
//! On the desktop this is `std::fs`. A web page has no disk, so there the same calls
//! work on a tree in memory ([`memory`]), which the page keeps in the browser's own
//! storage. Use this module instead of `std::fs`, and [`exists`], [`is_dir`] and
//! [`is_file`] instead of the path methods of the same name: those compile for the
//! browser but always fail there.

use std::path::Path;

#[cfg(any(target_arch = "wasm32", test))]
pub mod memory;
#[cfg(target_arch = "wasm32")]
mod page;

#[cfg(target_arch = "wasm32")]
pub use memory::*;
#[cfg(not(target_arch = "wasm32"))]
pub use std::fs::*;

pub fn exists(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok()
}

pub fn is_dir(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok_and(|m| m.is_dir())
}

pub fn is_file(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok_and(|m| m.is_file())
}
