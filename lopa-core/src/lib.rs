#![allow(dead_code)]

use salsa::Setter;

#[macro_use]
pub mod common;
pub mod vfs;
#[macro_use]
pub mod notify_macro;

pub mod compiler;
pub mod hir;
pub mod input;
pub mod syntax;

pub(crate) mod test_helper;

pub fn builtin_file_src() -> &'static str {
    include_str!("../builtin.lopa")
}
