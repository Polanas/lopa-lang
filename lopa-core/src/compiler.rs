mod diagnostics;
mod scope;
mod type_check;
pub(super) mod mir;
pub(super) mod lir;

pub use diagnostics::*;
pub use scope::*;
pub use type_check::*;
