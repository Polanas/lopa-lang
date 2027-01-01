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

#[cfg(test)]
mod test {
    #[ctor::ctor]
    fn init_panic_hook() {
        if std::env::var("RUST_BACKTRACE").as_deref() == Ok("0") {
            return;
        }

        unsafe { std::env::set_var("CLICOLOR_FORCE", "1") }
        better_panic::install();
    }
}
