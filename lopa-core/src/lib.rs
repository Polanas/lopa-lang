#![allow(dead_code)]

#[macro_use]
pub mod common;
pub mod vfs;
#[macro_use]
pub mod notify_macro;

pub mod compiler;
pub mod hir;
pub mod ide;
pub mod input;
pub mod syntax;

pub(crate) mod test_helper;

pub mod ty {
    pub(crate) use super::hir::ty::*;
}

pub mod lir {
    pub(crate) use super::compiler::lir::*;
}

pub mod mir {
    pub(crate) use super::compiler::mir::*;
}

pub fn builtin_file_src() -> &'static str {
    include_str!("../builtin.lopa")
}
