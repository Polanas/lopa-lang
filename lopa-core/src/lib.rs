#![allow(dead_code)]

#[macro_use]
pub mod common;
pub mod vfs;
#[macro_use]
pub mod notify_macro;

pub mod compiler;
pub mod hir;
pub mod input;
pub mod syntax;
pub mod ide;

pub(crate) mod test_helper;
pub(crate) use compiler::mir;
pub(crate) use hir::ty;

pub fn builtin_file_src() -> &'static str {
    include_str!("../builtin.lopa")
}
