use std::ops::Range;

use crate::hir;

//TODO: refactor this (add more kinds for each class of error like in rust)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[allow(clippy::enum_variant_names)]
pub enum DiagnosticKind {
    SyntaxError,
    TypeError,
    ModuleError,
}

#[derive(Clone, PartialEq, Debug, Eq, salsa::SalsaValue)]
pub enum DiagnosticLocation<'db> {
    Item(hir::Item<'db>),
    BodyItem {
        item: hir::BodyItem<'db>,
    },
    PathSegment {
        body_item: hir::BodyItem<'db>,
        offset: usize,
    },
    // // Param {
    // //     fn_item_id: FunctionId,
    // //     param_index: usize,
    // // },
    Range(Range<usize>),
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct Diagnostic<'db> {
    pub message: String,
    pub location: DiagnosticLocation<'db>,
    pub kind: DiagnosticKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RenderedDiagnostic {
    pub message: String,
    pub range: Range<usize>,
    pub kind: DiagnosticKind,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl RenderedDiagnostic {
    pub fn severity(&self) -> Severity {
        match &self.kind {
            DiagnosticKind::SyntaxError => Severity::Error,
            DiagnosticKind::TypeError => Severity::Error,
            DiagnosticKind::ModuleError => Severity::Error,
        }
    }

    pub fn code(&self) -> &'static str {
        match &self.kind {
            DiagnosticKind::SyntaxError => "syntax_error",
            DiagnosticKind::TypeError => "type_error",
            DiagnosticKind::ModuleError => "module_error",
        }
    }
}
