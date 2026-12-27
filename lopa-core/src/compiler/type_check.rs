// impl TypeChecker {
//     // Expression typing
//     fn infer_expr(&mut self, expr: Expr) -> Type;
//
//     fn check_expr(&mut self, expr: Expr, expected: Type) -> Type;
//
//     // Type relationships
//     fn is_subtype(&self, sub: &Type, sup: &Type) -> bool;
//
//     fn can_coerce(&self, actual: &Type, expected: &Type) -> bool;
//
//     fn join_types(&self, lhs: &Type, rhs: &Type) -> Type;
//
//     // Conditional semantics
//     fn check_condition(&mut self, expr: Expr) -> Type;
//
//     // Flow-sensitive analysis
//     fn refine_type(&self, ty: &Type, condition: Condition) -> Type;
// }
use itertools::{Itertools, Position};

use crate::{
    common, compiler,
    hir::{self, ty},
    input,
};

#[derive(salsa::SalsaValue, Clone, PartialEq, Eq, Debug, Default)]
pub struct TypeMap<'db> {
    expr_types: indexmap::IndexMap<hir::Expr<'db>, ty::Type<'db>>,
    path_resolutions: indexmap::IndexMap<hir::Expr<'db>, ExprPathResolveItem<'db>>,
    call_resolutions: indexmap::IndexMap<hir::Expr<'db>, CallResolveItem<'db>>,
    pat_types: indexmap::IndexMap<hir::Pat<'db>, ty::Type<'db>>,
    ty_expr_types: indexmap::IndexMap<hir::TypeExpr<'db>, ty::Type<'db>>,
    diagnostics: Vec<compiler::Diagnostic<'db>>,
}

impl<'db> TypeMap<'db> {
    pub fn expr_ty(&self, db: &'db dyn salsa::Database, expr: hir::Expr<'db>) -> ty::Type<'db> {
        self.expr_types
            .get(&expr)
            .copied()
            .unwrap_or_else(|| ty::Type::unknown(db))
    }

    pub fn path_resolution(&self, expr: hir::Expr<'db>) -> Option<ExprPathResolveItem<'db>> {
        self.path_resolutions.get(&expr).copied()
    }

    pub fn call_resolution(&self, expr: hir::Expr<'db>) -> Option<&CallResolveItem<'db>> {
        self.call_resolutions.get(&expr)
    }

    pub fn ty_expr_ty(
        &self,
        db: &'db dyn salsa::Database,
        pat_expr: hir::TypeExpr<'db>,
    ) -> ty::Type<'db> {
        self.ty_expr_types
            .get(&pat_expr)
            .copied()
            .unwrap_or_else(|| ty::Type::unknown(db))
    }

    pub fn pat_ty(&self, db: &'db dyn salsa::Database, pat: hir::Pat<'db>) -> ty::Type<'db> {
        self.pat_types
            .get(&pat)
            .copied()
            .unwrap_or_else(|| ty::Type::unknown(db))
    }

    pub fn diagnostics(&self) -> &[compiler::Diagnostic<'db>] {
        &self.diagnostics
    }
}

pub struct TypeMapCtx<'db> {
    db: &'db dyn salsa::Database,
    krate: input::Crate,
    item: TypeMapItem<'db>,
    map: TypeMap<'db>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
pub enum TypePathResolveItem<'db> {
    Struct(hir::StructId<'db>),
    Class(hir::ClassId<'db>),
    Trait(hir::TraitId<'db>),
    Enum(hir::EnumId<'db>),
    Module(hir::Module<'db>),
    Builtin(hir::Builtin),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
pub enum ExprPathResolveItem<'db> {
    Function(hir::FunctionId<'db>),
    Struct(hir::StructId<'db>),
    Class(hir::ClassId<'db>),
    Trait(hir::TraitId<'db>),
    Enum(hir::EnumId<'db>),
    //associated function, static, enum variant
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
pub enum PathResolveItem<'db> {
    Function(hir::FunctionId<'db>),
    Struct(hir::StructId<'db>),
    Class(hir::ClassId<'db>),
    Trait(hir::TraitId<'db>),
    Enum(hir::EnumId<'db>),
    Module(hir::Module<'db>),
    Builtin(hir::Builtin),
    //associated function, static
}

impl<'db> PathResolveItem<'db> {
    fn parent(&self, db: &'db dyn salsa::Database) -> Option<hir::Module<'db>> {
        Some(match self {
            Self::Struct(item) => item.parent(db),
            Self::Class(item) => item.parent(db),
            Self::Trait(item) => item.parent(db),
            Self::Enum(item) => item.parent(db),
            Self::Function(item) => item.parent(db),
            Self::Module(item) => return item.parent(db),
            Self::Builtin(_) => return None,
        })
    }

    fn item_name(&self) -> &str {
        match self {
            Self::Struct(_) => "struct",
            Self::Class(_) => "class",
            Self::Trait(_) => "trait",
            Self::Enum(_) => "enum",
            Self::Module(_) => "module",
            Self::Builtin(_) => "builtin",
            Self::Function(_) => "function",
        }
    }

    fn name(&self, db: &'db dyn salsa::Database) -> Option<hir::Symbol> {
        match self {
            Self::Struct(item) => item.contents(db).name,
            Self::Class(item) => item.contents(db).name,
            Self::Trait(item) => item.contents(db).name,
            Self::Enum(item) => item.contents(db).name,
            Self::Function(item) => item.contents(db).name,
            Self::Module(item) => Some(item.name(db)),
            Self::Builtin(item) => Some(item.name(db)),
        }
    }

    fn as_module(&self) -> Option<hir::Module<'db>> {
        if let Self::Module(module) = self {
            Some(*module)
        } else {
            None
        }
    }

    fn from_module_def(def: hir::TypeModuleDefKind<'db>) -> Self {
        match def {
            hir::TypeModuleDefKind::Struct(item) => Self::Struct(item),
            hir::TypeModuleDefKind::Class(item) => Self::Class(item),
            hir::TypeModuleDefKind::Trait(item) => Self::Trait(item),
            hir::TypeModuleDefKind::Enum(item) => Self::Enum(item),
            hir::TypeModuleDefKind::Module(item) => Self::Module(item),
            hir::TypeModuleDefKind::Builtin(item) => Self::Builtin(item),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
struct PathSegmentError {
    message: String,
    offset: usize,
}

impl<'db> TypePathResolveItem<'db> {
    fn parent(&self, db: &'db dyn salsa::Database) -> Option<hir::Module<'db>> {
        Some(match self {
            Self::Struct(item) => item.parent(db),
            Self::Class(item) => item.parent(db),
            Self::Trait(item) => item.parent(db),
            Self::Enum(item) => item.parent(db),
            Self::Module(item) => return item.parent(db),
            Self::Builtin(_) => return None,
        })
    }

    fn item_name(&self) -> &str {
        match self {
            Self::Struct(_) => "struct",
            Self::Class(_) => "class",
            Self::Trait(_) => "trait",
            Self::Enum(_) => "enum",
            Self::Module(_) => "module",
            Self::Builtin(_) => "builtin",
        }
    }

    fn name(&self, db: &'db dyn salsa::Database) -> Option<hir::Symbol> {
        match self {
            Self::Struct(item) => item.contents(db).name,
            Self::Class(item) => item.contents(db).name,
            Self::Trait(item) => item.contents(db).name,
            Self::Enum(item) => item.contents(db).name,
            Self::Module(item) => Some(item.name(db)),
            Self::Builtin(builtin) => Some(builtin.name(db)),
        }
    }

    fn as_module(&self) -> Option<hir::Module<'db>> {
        if let Self::Module(module) = self {
            Some(*module)
        } else {
            None
        }
    }

    fn from_module_def(def: hir::TypeModuleDefKind<'db>) -> Self {
        match def {
            hir::TypeModuleDefKind::Struct(item) => Self::Struct(item),
            hir::TypeModuleDefKind::Class(item) => Self::Class(item),
            hir::TypeModuleDefKind::Trait(item) => Self::Trait(item),
            hir::TypeModuleDefKind::Enum(item) => Self::Enum(item),
            hir::TypeModuleDefKind::Module(item) => Self::Module(item),
            hir::TypeModuleDefKind::Builtin(item) => Self::Builtin(item),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
pub enum Callable<'db> {
    Function(hir::FunctionId<'db>),
    Closure(hir::Expr<'db>),
}

impl<'db> Callable<'db> {
    pub fn ty(&self, db: &'db dyn salsa::Database) -> ty::Type<'db> {
        match self {
            Callable::Function(func) => func.type_contents(db).output,
            Callable::Closure(expr) => todo!(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
pub struct CallResolveItem<'db> {
    pub args: hir::OptionalArgs<'db>,
    pub callable: Callable<'db>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
pub enum TypeDiagnostic<'db> {
    ExpectedFn {
        ty: ty::Type<'db>,
        expr: hir::Expr<'db>,
    },
    DuplicateLabel {
        arg: hir::Arg<'db>,
        label: hir::Symbol,
    },
    UnknownLabel {
        arg: hir::Arg<'db>,
        label: hir::Symbol,
    },
    TooManyArgs {
        expr: hir::Expr<'db>,
        expected: std::range::Range<usize>,
        found: usize,
    },
    MissingArgs {
        expr: hir::Expr<'db>,
        params: Vec<hir::FnParamTy<'db>>,
    },
    TypeMismatch {
        expr: hir::Expr<'db>,
        expected: ty::Type<'db>,
        found: ty::Type<'db>,
    },
    NilTypeMismatch {
        expr: hir::Expr<'db>,
        expected: ty::Type<'db>,
    },
    CannotInferNil {
        expr: hir::Expr<'db>,
    },
    CannotAssign {
        expr: hir::Expr<'db>,
    },
    LocalNotFound {
        expr: hir::Expr<'db>,
        name: hir::Symbol,
    },
    CannotAssignImmutable {
        expr: hir::Expr<'db>,
        name: hir::Symbol,
    },
}

impl<'db> TypeMapCtx<'db> {
    fn new(db: &'db dyn salsa::Database, item: TypeMapItem<'db>) -> Self {
        Self {
            db,
            map: Default::default(),
            krate: item.parent(db).krate(db),
            item,
        }
    }

    fn fn_type_contents(mut self, item: hir::FunctionId<'db>) -> ty::FunctionTypeContents<'db> {
        ty::FunctionTypeContents {
            output: item
                .contents(self.db)
                .output
                .map(|ty| self.resolve_type_expr(ty))
                .unwrap_or_else(|| ty::Type::unit(self.db)),
            params: self.fn_params(item.contents(self.db).params),
            type_map: self.map,
        }
    }

    fn fn_params(&mut self, params: hir::FnParamTyList<'db>) -> ty::FnParams<'db> {
        ty::FnParams::new(
            self.db,
            params
                .params(self.db)
                .iter()
                .map(|p| self.param(*p))
                .collect_vec(),
        )
    }

    fn param(&mut self, param: hir::FnParamTy<'db>) -> ty::FnParam<'db> {
        ty::FnParam::new(
            self.db,
            match param.kind(self.db) {
                hir::FnParamTyKind::Slf => ty::FnParamKind::Slf(self.item.as_type(self.db)),
                hir::FnParamTyKind::Pat { ty, .. } => ty::FnParamKind::Pat(
                    ty.map(|ty| self.resolve_type_expr(ty))
                        .unwrap_or_else(|| ty::Type::unit(self.db)),
                ),
            },
        )
    }

    fn member(&mut self, member: hir::Member<'db>) -> ty::Type<'db> {
        todo!()
        // match member {
        //     hir::Member::Field(field) => self.resolve_type_expr(field.body()),
        //     hir::Member::Variant(variant) => todo!(),
        //     hir::Member::Function(function) => todo!(),
        // }
    }

    fn resolve_item_type_expr(&mut self, type_expr: hir::ItemTypeExpr<'db>) -> ty::Type<'db> {
        ty::Type::new(
            self.db,
            match type_expr.kind(self.db) {
                hir::ItemTypeExprKind::Struct(item) => ty::TypeKind::Struct {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                hir::ItemTypeExprKind::Enum(item) => ty::TypeKind::Enum {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                hir::ItemTypeExprKind::Class(item) => ty::TypeKind::Class {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                hir::ItemTypeExprKind::TypeExpr(type_expr) => {
                    return self.resolve_type_expr(type_expr);
                }
            },
        )
    }

    fn resolve_type_expr(&mut self, type_expr: hir::TypeExpr<'db>) -> ty::Type<'db> {
        let ty = match type_expr.kind(self.db) {
            hir::TypeExprKind::Unit => ty::Type::unit(self.db),
            hir::TypeExprKind::Tuple(types) => ty::Type::new(
                self.db,
                ty::TypeKind::Tuple(ty::TypeList::new(
                    self.db,
                    types
                        .types(self.db)
                        .iter()
                        .map(|t| self.resolve_type_expr(*t))
                        .collect_vec(),
                )),
            ),
            hir::TypeExprKind::Nilable(ty) => {
                ty::Type::nilable(self.db, self.resolve_type_expr(ty))
            }
            hir::TypeExprKind::Paren(ty) => self.resolve_type_expr(ty),
            hir::TypeExprKind::Fn { params, output } => ty::Type::unknown(self.db),
            hir::TypeExprKind::SelfTy => ty::Type::unknown(self.db),
            hir::TypeExprKind::Path(path) => match self.resolve_type_path(path) {
                Ok(ty) => ty,
                Err(err) => {
                    self.add_diagnostic(compiler::Diagnostic {
                        message: err.message,
                        location: compiler::DiagnosticLocation::PathSegment {
                            body_item: hir::BodyItem::TypeExpr(type_expr),
                            offset: err.offset,
                        },
                        kind: compiler::DiagnosticKind::TypeError,
                    });
                    ty::Type::unknown(self.db)
                }
            },
        };
        self.insert_type_expr(type_expr, ty);
        ty
    }

    fn resolve_expr_path_ty(
        &mut self,
        expr: hir::Expr<'db>,
        path_expr: hir::PathExpr<'db>,
    ) -> Result<ty::Type<'db>, PathSegmentError> {
        let Some(resolve_item) = self.resolve_expr_path(expr, path_expr)? else {
            return Ok(ty::Type::unknown(self.db));
        };

        Ok(ty::Type::new(
            self.db,
            match resolve_item {
                ExprPathResolveItem::Function(item) => ty::TypeKind::Function {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                ExprPathResolveItem::Struct(item) => ty::TypeKind::Struct {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                ExprPathResolveItem::Class(item) => ty::TypeKind::Class {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                ExprPathResolveItem::Trait(item) => ty::TypeKind::Trait {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                ExprPathResolveItem::Enum(item) => ty::TypeKind::Enum {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
            },
        ))
    }

    fn resolve_expr_path(
        &mut self,
        expr: hir::Expr<'db>,
        path_expr: hir::PathExpr<'db>,
    ) -> Result<Option<ExprPathResolveItem<'db>>, PathSegmentError> {
        let path = path_expr.path;
        let item_module = self.item.parent(self.db);
        let len = path.segments(self.db).len();

        let segments = path.segments(self.db).iter().enumerate();
        let mut current = PathResolveItem::Module(item_module);
        for (id, &segment) in segments {
            match segment.kind(self.db) {
                hir::PathSegmentKind::Root => {
                    current = PathResolveItem::Module(
                        item_module.root(self.db).root_module(self.db).unwrap(),
                    );
                }
                hir::PathSegmentKind::Super => {
                    let Some(parent) = current.parent(self.db) else {
                        return Ok(None);
                    };
                    current = PathResolveItem::Module(parent);
                }
                hir::PathSegmentKind::Symbol(symbol) => match current {
                    PathResolveItem::Function(_) => {
                        return Err(PathSegmentError {
                            message: format!(
                                "could not find `{}` in this scope",
                                symbol.value(self.db)
                            ),
                            offset: id,
                        });
                    }
                    PathResolveItem::Module(item) => {
                        let (type_def, value_def) = (
                            item.resolve_type(self.db, symbol),
                            item.resolve_value(self.db, symbol),
                        );

                        match (type_def, value_def) {
                            (_, Ok(value)) => match value.kind {
                                hir::ValueModuleDefKind::Function(item) => {
                                    current = PathResolveItem::Function(item);
                                }
                            },
                            (Ok(ty), _) => {
                                current = PathResolveItem::from_module_def(ty.kind);
                            }
                            (Err(message), _) => {
                                return Err(PathSegmentError {
                                    message,
                                    offset: id,
                                });
                            }
                        }
                    }
                    PathResolveItem::Struct(item) => todo!(),
                    PathResolveItem::Class(item) => todo!(),
                    PathResolveItem::Trait(item) => todo!(),
                    PathResolveItem::Enum(item) => todo!(),
                    PathResolveItem::Builtin(item) => todo!(),
                },
                hir::PathSegmentKind::Slf => {}
            }
        }

        let item = match current {
            PathResolveItem::Function(item) => ExprPathResolveItem::Function(item),
            PathResolveItem::Struct(item) => ExprPathResolveItem::Struct(item),
            PathResolveItem::Class(item) => ExprPathResolveItem::Class(item),
            PathResolveItem::Trait(item) => ExprPathResolveItem::Trait(item),
            PathResolveItem::Enum(item) => ExprPathResolveItem::Enum(item),
            PathResolveItem::Module(item) => {
                return Err(PathSegmentError {
                    message: format!(
                        "expected value, got module `{}`",
                        item.name(self.db).value(self.db)
                    ),
                    offset: len - 1,
                });
            }
            PathResolveItem::Builtin(item) => {
                return Err(PathSegmentError {
                    message: format!(
                        "expected value, got builtin `{}`",
                        item.name(self.db).value(self.db)
                    ),
                    offset: len - 1,
                });
            }
        };

        self.insert_path_resolution(expr, item);
        Ok(Some(item))
    }

    //NOTE: at some point hir::Path should transition to ty::Path. this becomes relevant for
    //generics
    fn resolve_type_path(&self, path: hir::Path<'db>) -> Result<ty::Type<'db>, PathSegmentError> {
        let segments = path.segments(self.db).iter().enumerate().with_position();
        let item_module = self.item.parent(self.db);
        let mut current = TypePathResolveItem::Module(item_module);

        for (pos, (id, &segment)) in segments {
            match segment.kind(self.db) {
                hir::PathSegmentKind::Root => {
                    current = TypePathResolveItem::Module(
                        item_module.root(self.db).root_module(self.db).unwrap(),
                    );
                }
                hir::PathSegmentKind::Super => {
                    let Some(parent) = current.parent(self.db) else {
                        return Ok(ty::Type::unknown(self.db));
                    };
                    current = TypePathResolveItem::Module(parent);
                }
                hir::PathSegmentKind::Symbol(symbol) => {
                    let module_def = match current
                        .as_module()
                        .expect("should be module")
                        .resolve_type(self.db, symbol)
                    {
                        Ok(def) => def,
                        Err(message) => {
                            return Err(PathSegmentError {
                                message,
                                offset: id,
                            });
                        }
                    };

                    let item = TypePathResolveItem::from_module_def(module_def.kind);

                    match item {
                        TypePathResolveItem::Module(_) => {
                            current = item;
                        }
                        _ => {
                            if matches!(pos, Position::Last | Position::Only) {
                                current = item;
                            } else {
                                return Err(PathSegmentError {
                                    message: format!(
                                        "expected module, got {} `{}`",
                                        item.item_name(),
                                        item.name(self.db)
                                            .expect("can never be a module")
                                            .value(self.db)
                                    ),
                                    offset: id,
                                });
                            }
                            break;
                        }
                    }
                }
                hir::PathSegmentKind::Slf => {}
            }
        }

        Ok(ty::Type::new(
            self.db,
            match current {
                TypePathResolveItem::Struct(item) => ty::TypeKind::Struct {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                TypePathResolveItem::Class(item) => ty::TypeKind::Class {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                TypePathResolveItem::Trait(item) => ty::TypeKind::Trait {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                TypePathResolveItem::Enum(item) => ty::TypeKind::Enum {
                    value: item,
                    generics: ty::TypeList::empty(self.db),
                },
                TypePathResolveItem::Module(item) => {
                    return Err(PathSegmentError {
                        message: format!(
                            "expected type, got module `{}`",
                            item.name(self.db).value(self.db)
                        ),
                        offset: path.segments(self.db).len() - 1,
                    });
                }
                TypePathResolveItem::Builtin(item) => ty::TypeKind::Builtin(item),
            },
        ))
    }

    fn add_ty_diagnostic(&mut self, diagnostic: TypeDiagnostic<'db>) {
        let diagnostic = match diagnostic {
            TypeDiagnostic::ExpectedFn { ty, expr } => compiler::Diagnostic {
                message: format!(
                    "expected function, got `{}`",
                    ty.stringify(self.db).value(self.db)
                ),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(expr),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
            TypeDiagnostic::DuplicateLabel { arg, label } => compiler::Diagnostic {
                message: format!(
                    "parameter labeled `{}` was already provided",
                    label.value(self.db)
                ),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(arg.kind(self.db).value()),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
            TypeDiagnostic::UnknownLabel { arg, label } => compiler::Diagnostic {
                message: format!(
                    "could not find parameter with label `{}`",
                    label.value(self.db)
                ),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(arg.kind(self.db).value()),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
            TypeDiagnostic::TooManyArgs {
                expr,
                expected,
                found: provided,
            } => compiler::Diagnostic {
                message: format!(
                    "too many arguments: expected {}, found {}",
                    if expected.start != expected.end {
                        format!("{} to {}", expected.start, expected.end)
                    } else {
                        format!("{}", expected.end)
                    },
                    provided
                ),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(expr),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
            TypeDiagnostic::MissingArgs { expr, params } => compiler::Diagnostic {
                message: format!(
                    "missing arguments for parameters: {}",
                    params
                        .iter()
                        .map(|p| if let Some(label) = p.label(self.db) {
                            format!("`{}`", label.value(self.db))
                        } else {
                            format!("`{}`", p.index(self.db))
                        })
                        .join(", ")
                ),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(expr),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
            TypeDiagnostic::TypeMismatch {
                expr,
                expected,
                found,
            } => compiler::Diagnostic {
                message: format!(
                    "type mismatch: expected `{}`, found `{}`",
                    expected.stringify(self.db).value(self.db),
                    found.stringify(self.db).value(self.db)
                ),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(expr),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
            TypeDiagnostic::NilTypeMismatch { expr, expected } => compiler::Diagnostic {
                message: format!(
                    "`nil` is not a valid value for type `{}`",
                    expected.stringify(self.db).value(self.db)
                ),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(expr),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
            TypeDiagnostic::CannotInferNil { expr } => compiler::Diagnostic {
                message: "cannot infer the type of `nil`".to_string(),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(expr),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
            TypeDiagnostic::CannotAssign { expr } => compiler::Diagnostic {
                message: "invalid left-hand side of assignment".to_string(),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(expr),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
            TypeDiagnostic::LocalNotFound { expr, name } => compiler::Diagnostic {
                message: format!("could not find `{}` in this scope", name.value(self.db)),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(expr),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
            TypeDiagnostic::CannotAssignImmutable { expr, name } => compiler::Diagnostic {
                message: format!(
                    "cannot assign more than once to immutable variable `{}`",
                    name.value(self.db)
                ),
                location: compiler::DiagnosticLocation::BodyItem {
                    item: hir::BodyItem::Expr(expr),
                },
                kind: compiler::DiagnosticKind::TypeError,
            },
        };
        self.add_diagnostic(diagnostic);
    }

    fn add_diagnostic(&mut self, diagnostic: compiler::Diagnostic<'db>) {
        self.map.diagnostics.push(diagnostic);
    }

    fn pat_ty(&self, pat: hir::Pat<'db>) -> Option<ty::Type<'db>> {
        self.map.pat_types.get(&pat).copied()
    }

    fn insert_call_resolution(&mut self, expr: hir::Expr<'db>, item: CallResolveItem<'db>) {
        self.map.call_resolutions.insert(expr, item);
    }

    fn insert_path_resolution(&mut self, expr: hir::Expr<'db>, item: ExprPathResolveItem<'db>) {
        self.map.path_resolutions.insert(expr, item);
    }

    fn insert_expr(&mut self, expr: hir::Expr<'db>, ty: ty::Type<'db>) {
        self.map.expr_types.insert(expr, ty);
    }

    fn insert_pat(&mut self, pat: hir::Pat<'db>, ty: ty::Type<'db>) {
        self.map.pat_types.insert(pat, ty);
    }

    fn insert_type_expr(&mut self, type_expr: hir::TypeExpr<'db>, ty: ty::Type<'db>) {
        self.map.ty_expr_types.insert(type_expr, ty);
    }
}

#[derive(Debug, Hash, Clone, Copy, PartialEq, Eq, salsa::SalsaValue)]
pub enum TypeMapItem<'db> {
    Function(hir::FunctionId<'db>),
}

impl<'db> TypeMapItem<'db> {
    fn parent(&self, db: &'db dyn salsa::Database) -> hir::Module<'db> {
        match self {
            TypeMapItem::Function(item) => item.parent(db),
        }
    }

    fn as_type(&self, db: &'db dyn salsa::Database) -> ty::Type<'db> {
        match self {
            TypeMapItem::Function(item) => item.as_type(db),
        }
    }
}

impl<'db> TypeMapItem<'db> {
    fn scope(&self, db: &'db dyn salsa::Database) -> &compiler::ScopeMap<'db> {
        match self {
            TypeMapItem::Function(item) => item.scope_map(db).unwrap(),
        }
    }
}

pub struct TypeMapBodyCtx<'db> {
    db: &'db dyn salsa::Database,
    ctx: TypeMapCtx<'db>,
}

impl<'db> std::ops::DerefMut for TypeMapBodyCtx<'db> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.ctx
    }
}

impl<'db> std::ops::Deref for TypeMapBodyCtx<'db> {
    type Target = TypeMapCtx<'db>;

    fn deref(&self) -> &Self::Target {
        &self.ctx
    }
}

#[derive(Debug, Hash, Clone, Copy, PartialEq, Eq, salsa::SalsaValue)]
enum InferOutput<'db> {
    Type(ty::Type<'db>),
    NeedsContext(InferContext),
}

#[derive(Debug, Hash, Clone, Copy, PartialEq, Eq, salsa::SalsaValue)]
pub enum InferContext {
    Nil,
}

impl<'db> TypeMapBodyCtx<'db> {
    fn new(db: &'db dyn salsa::Database, item: TypeMapItem<'db>) -> Self {
        Self {
            db,
            ctx: TypeMapCtx::new(db, item),
        }
    }

    fn fn_body(mut self, function: hir::FunctionId<'db>) -> ty::FunctionTypeBodyContents<'db> {
        if let Some(expr) = function.body(self.db).expr {
            //TODO: check that it aligns with output type
            _ = self.infer_expr(expr);
        }
        ty::FunctionTypeBodyContents {
            type_map: self.ctx.map,
        }
    }

    fn infer_expr(&mut self, expr: hir::Expr<'db>) -> Result<InferOutput<'db>, ()> {
        let ty = 'outer: {
            InferOutput::Type(
                match expr.kind(self.db) {
                    hir::ExprKind::Path(path_expr) => {
                        if let [segment] = path_expr.path.segments(self.db) {
                            let hir::PathSegmentKind::Symbol(name) = segment.kind(self.db) else {
                                return Err(());
                            };
                            if let Some(pat_ty) = self
                                .item
                                .scope(self.db)
                                .resolve_name(expr, name)
                                .and_then(|e| self.pat_ty(e.pat))
                            {
                                break 'outer InferOutput::Type(
                                    pat_ty.kind(self.db).to_type(self.db),
                                );
                            }
                        }

                        let item = self.resolve_expr_path_ty(expr, path_expr);
                        match item {
                            Ok(ty) => ty.kind(self.db),
                            Err(err) => {
                                self.add_diagnostic(compiler::Diagnostic {
                                    message: err.message,
                                    location: compiler::DiagnosticLocation::PathSegment {
                                        body_item: hir::BodyItem::Expr(expr),
                                        offset: err.offset,
                                    },
                                    kind: compiler::DiagnosticKind::TypeError,
                                });
                                return Err(());
                            }
                        }
                    }
                    hir::ExprKind::Lit(lit_expr) => ty::TypeKind::Builtin(match lit_expr.kind {
                        hir::LitExprKind::Float(_) | hir::LitExprKind::Int(_) => {
                            hir::Builtin::Number
                        }
                        hir::LitExprKind::String(_) => hir::Builtin::String,
                        hir::LitExprKind::Bool(_) => hir::Builtin::Bool,
                        hir::LitExprKind::Nil => {
                            return Ok(InferOutput::NeedsContext(InferContext::Nil));
                        }
                    }),
                    hir::ExprKind::Block(block_expr) => return self.infer_block(block_expr),
                    hir::ExprKind::Call(call_expr) => {
                        return self.infer_call(expr, call_expr);
                    }
                    hir::ExprKind::Binary(binary_expr) => match binary_expr.kind {
                        common::BinaryOpKind::Equal => {
                            return self.infer_assign(expr, binary_expr.lhs, binary_expr.rhs);
                        }
                        _ => ty::TypeKind::Unknown,
                    },
                    hir::ExprKind::Paren(paren_expr) => return self.infer_expr(paren_expr.expr),
                    _ => ty::TypeKind::Unknown,
                }
                .to_type(self.db),
            )
        };

        if let InferOutput::Type(ty) = ty {
            self.insert_expr(expr, ty);
        }

        Ok(ty)
    }

    fn infer_assign(
        &mut self,
        expr: hir::Expr<'db>,
        lhs: hir::Expr<'db>,
        rhs: hir::Expr<'db>,
    ) -> Result<InferOutput<'db>, ()> {
        let hir::ExprKind::Path(path_expr) = lhs.kind(self.db) else {
            self.add_ty_diagnostic(TypeDiagnostic::CannotAssign { expr: lhs });
            return Err(());
        };
        let [segment] = path_expr.path.segments(self.db) else {
            self.add_ty_diagnostic(TypeDiagnostic::CannotAssign { expr: lhs });
            return Err(());
        };
        //TODO: make sure there are no generics in segment
        let hir::PathSegmentKind::Symbol(name) = segment.kind(self.db) else {
            self.add_ty_diagnostic(TypeDiagnostic::CannotAssign { expr: lhs });
            return Err(());
        };

        let Some(pat) = self
            .item
            .scope(self.db)
            .resolve_name(lhs, name)
            .map(|e| e.pat)
        else {
            self.add_ty_diagnostic(TypeDiagnostic::LocalNotFound { expr: lhs, name });

            return Err(());
        };
        let hir::PatKind::Name(hir::NamePat { is_mut, .. }) = pat.kind(self.db) else {
            unreachable!()
        };
        if !is_mut {
            self.add_ty_diagnostic(TypeDiagnostic::CannotAssignImmutable { expr, name });
            return Err(());
        }

        let lhs_ty = self.infer_expr(lhs)?;
        let InferOutput::Type(lhs_ty) = lhs_ty else {
            return Ok(lhs_ty);
        };

        let Ok(_) = self.check_expr(rhs, lhs_ty) else {
            return Ok(InferOutput::Type(ty::Type::unknown(self.db)));
        };

        Ok(InferOutput::Type(ty::Type::unit(self.db)))
    }

    fn infer_call(
        &mut self,
        expr: hir::Expr<'db>,
        call_expr: hir::CallExpr<'db>,
    ) -> Result<InferOutput<'db>, ()> {
        let func_ty = self.infer_expr(call_expr.func)?;
        let InferOutput::Type(func_ty) = func_ty else {
            return Ok(InferOutput::Type(ty::Type::unknown(self.db)));
        };

        Ok(InferOutput::Type(match func_ty.kind(self.db) {
            ty::TypeKind::Function { value, .. } => {
                self.resolve_args(expr, call_expr.args, value);
                let args = self
                    .map
                    .call_resolution(expr)
                    .unwrap()
                    .args
                    .clone()
                    .args(self.db);

                for (&arg, &param) in args
                    .iter()
                    .zip(value.type_contents(self.db).params.params(self.db).iter())
                {
                    if let Some(arg) = arg {
                        _ = self.check_expr(arg.kind(self.db).value(), param.kind(self.db).ty());
                    }
                }

                value.type_contents(self.db).output
            }
            _ => {
                self.add_ty_diagnostic(TypeDiagnostic::ExpectedFn { ty: func_ty, expr });
                ty::Type::unknown(self.db)
            }
        }))
    }

    fn resolve_args(
        &mut self,
        expr: hir::Expr<'db>,
        args: hir::Args<'db>,
        function: hir::FunctionId<'db>,
    ) {
        let mut bindings: Vec<Option<hir::Arg<'db>>> =
            vec![None; function.contents(self.db).params.params(self.db).len()];
        let params_by_name = function.params_by_name(self.db);
        let mut non_labeled_amount = 0;
        let mut labeled_amount = 0;

        for &arg in args.args(self.db).iter() {
            match arg.kind(self.db) {
                hir::ArgKind::Labeled { label, .. } => {
                    labeled_amount += 1;

                    let Some(&param) = params_by_name.get(&label) else {
                        self.add_ty_diagnostic(TypeDiagnostic::UnknownLabel { arg, label });
                        continue;
                    };

                    if bindings[param.index(self.db)].is_some() {
                        self.add_ty_diagnostic(TypeDiagnostic::DuplicateLabel { arg, label });
                        continue;
                    }

                    bindings[param.index(self.db)] = Some(arg);
                }
                hir::ArgKind::NonLabeled { .. } => {
                    let amount = non_labeled_amount;
                    non_labeled_amount += 1;

                    let Some(param) = function
                        .contents(self.db)
                        .params
                        .params(self.db)
                        .get(amount)
                    else {
                        continue;
                    };

                    if let Some(Some(_)) = bindings.get(amount) {
                        let label = param.label(self.db).expect("should be present");
                        self.add_ty_diagnostic(TypeDiagnostic::DuplicateLabel { arg, label });
                        continue;
                    }

                    bindings[amount] = Some(arg);
                }
            }
        }

        let total_args_amount = non_labeled_amount + labeled_amount;

        let expected_args_amount = function.expected_args_amount(self.db);
        if total_args_amount > expected_args_amount.end {
            self.add_ty_diagnostic(TypeDiagnostic::TooManyArgs {
                expr,
                expected: expected_args_amount,
                found: total_args_amount,
            });
        }

        let missing_params = bindings
            .iter()
            .zip(function.contents(self.db).params.params(self.db).iter())
            .filter_map(|(&arg, &param)| {
                if arg.is_none() && param.is_required(self.db) {
                    Some(param)
                } else {
                    None
                }
            })
            .collect_vec();

        if !missing_params.is_empty() {
            self.add_ty_diagnostic(TypeDiagnostic::MissingArgs {
                expr,
                params: missing_params,
            });
        }

        let args = hir::OptionalArgs::new(self.db, bindings);
        self.insert_call_resolution(
            expr,
            CallResolveItem {
                args,
                callable: Callable::Function(function),
            },
        );
    }

    fn infer_block(&mut self, block: hir::BlockExpr<'db>) -> Result<InferOutput<'db>, ()> {
        Ok({
            for (pos, stmt) in block.stmts.stmts(self.db).iter().with_position() {
                match pos {
                    itertools::Position::Last | itertools::Position::Only => {
                        let ty = self.infer_stmt(*stmt)?;
                        if let hir::StmtKind::Expr { semi, .. } = stmt.kind(self.db)
                            && semi.is_none()
                        {
                            return Ok(ty);
                        }
                    }
                    _ => {
                        _ = self.infer_stmt(*stmt);
                    }
                }
            }

            InferOutput::Type(ty::Type::unknown(self.db))
        })
    }

    fn infer_stmt(&mut self, stmt: hir::Stmt<'db>) -> Result<InferOutput<'db>, ()> {
        Ok(InferOutput::Type(match stmt.kind(self.db) {
            hir::StmtKind::Let { pat, ty, expr } => {
                if let Some(ty) = ty {
                    let ty = self.resolve_type_expr(ty);
                    let Ok(ty) = self.check_expr(expr, ty) else {
                        return Ok(InferOutput::Type(ty::Type::unknown(self.db)));
                    };
                    self.insert_pat(pat, ty);
                } else {
                    let ty = match self.infer_expr(expr)? {
                        InferOutput::Type(ty) => ty,
                        InferOutput::NeedsContext(_) => {
                            self.add_ty_diagnostic(TypeDiagnostic::CannotInferNil { expr });
                            return Ok(InferOutput::Type(ty::Type::unknown(self.db)));
                        }
                    };
                    self.insert_pat(pat, ty);
                }
                ty::TypeKind::Unit.to_type(self.db)
            }
            hir::StmtKind::Expr { expr, .. } => return self.infer_expr(expr),
        }))
    }

    fn check_stmt(
        &mut self,
        stmt: hir::Stmt<'db>,
        expected: ty::Type<'db>,
    ) -> Result<ty::Type<'db>, ()> {
        match stmt.kind(self.db) {
            hir::StmtKind::Expr { expr, .. } => self.check_expr(expr, expected),
            hir::StmtKind::Let { .. } => self.infer_stmt(stmt).map(|ty| match ty {
                InferOutput::Type(ty) => ty,
                InferOutput::NeedsContext(_) => ty::Type::unknown(self.db),
            }),
        }
    }

    fn check_expr(
        &mut self,
        expr: hir::Expr<'db>,
        expected: ty::Type<'db>,
    ) -> Result<ty::Type<'db>, ()> {
        let ty = 'outer: {
            match expr.kind(self.db) {
                hir::ExprKind::Lit(lit) if matches!(lit.kind, hir::LitExprKind::Nil) => {
                    if expected.is_nilable(self.db) {
                        break 'outer expected;
                    } else {
                        self.add_ty_diagnostic(TypeDiagnostic::NilTypeMismatch { expr, expected });
                        return Err(());
                    }
                }
                hir::ExprKind::Block(block) => return self.check_block(block, expected),
                _ => {
                    let InferOutput::Type(actual) = self.infer_expr(expr)? else {
                        return Err(());
                    };

                    if !self.can_coerce(actual, expected) {
                        self.add_ty_diagnostic(TypeDiagnostic::TypeMismatch {
                            expr,
                            expected,
                            found: actual,
                        });
                        return Err(());
                    }

                    expected
                }
            }
        };
        self.insert_expr(expr, ty);
        Ok(ty)
    }

    fn can_coerce(&mut self, from: ty::Type<'db>, to: ty::Type<'db>) -> bool {
        match (from.kind(self.db), to.kind(self.db)) {
            (_, ty::TypeKind::Builtin(hir::Builtin::Any)) => true,
            (ty::TypeKind::Nilable(from), ty::TypeKind::Nilable(to)) => self.can_coerce(from, to),
            (_, ty::TypeKind::Nilable(to)) => self.can_coerce(from, to),
            _ => from == to,
        }
    }

    fn check_block(
        &mut self,
        block: hir::BlockExpr<'db>,
        expected: ty::Type<'db>,
    ) -> Result<ty::Type<'db>, ()> {
        Ok({
            for (pos, stmt) in block.stmts.stmts(self.db).iter().with_position() {
                match pos {
                    itertools::Position::Last | itertools::Position::Only => {
                        let ty = self.check_stmt(*stmt, expected)?;
                        if let hir::StmtKind::Expr { semi, .. } = stmt.kind(self.db)
                            && semi.is_none()
                        {
                            return Ok(ty);
                        }
                    }
                    _ => {
                        _ = self.infer_stmt(*stmt);
                    }
                }
            }
            ty::Type::unknown(self.db)
        })
    }
}

impl<'db> hir::EnumId<'db> {
    pub fn as_type(&self, db: &'db dyn salsa::Database) -> ty::Type<'db> {
        ty::Type::new(
            db,
            ty::TypeKind::Enum {
                value: *self,
                generics: ty::TypeList::empty(db),
            },
        )
    }
}

impl<'db> hir::ClassId<'db> {
    pub fn as_type(&self, db: &'db dyn salsa::Database) -> ty::Type<'db> {
        ty::Type::new(
            db,
            ty::TypeKind::Class {
                value: *self,
                generics: ty::TypeList::empty(db),
            },
        )
    }
}

impl<'db> hir::TraitId<'db> {
    pub fn as_type(&self, db: &'db dyn salsa::Database) -> ty::Type<'db> {
        ty::Type::new(
            db,
            ty::TypeKind::Trait {
                value: *self,
                generics: ty::TypeList::empty(db),
            },
        )
    }
}

impl<'db> hir::StructId<'db> {
    pub fn as_type(&self, db: &'db dyn salsa::Database) -> ty::Type<'db> {
        ty::Type::new(
            db,
            ty::TypeKind::Struct {
                value: *self,
                generics: ty::TypeList::empty(db),
            },
        )
    }
}

impl<'db> hir::FunctionId<'db> {
    pub fn type_contents(&self, db: &'db dyn salsa::Database) -> &ty::FunctionTypeContents<'db> {
        self.0.fn_type_contents(db)
    }

    pub fn type_body_contents(
        &self,
        db: &'db dyn salsa::Database,
    ) -> &ty::FunctionTypeBodyContents<'db> {
        self.0.fn_type_body_contents(db)
    }

    pub fn as_type(&self, db: &'db dyn salsa::Database) -> ty::Type<'db> {
        ty::Type::new(
            db,
            ty::TypeKind::Function {
                value: *self,
                generics: ty::TypeList::empty(db),
            },
        )
    }
}

#[salsa::tracked]
impl<'db> hir::ErasedItem<'db> {
    #[salsa::tracked(returns(ref))]
    fn fn_type_body_contents(
        self,
        db: &'db dyn salsa::Database,
    ) -> ty::FunctionTypeBodyContents<'db> {
        let item = hir::FunctionId(self);
        TypeMapBodyCtx::new(db, TypeMapItem::Function(item)).fn_body(item)
    }

    #[salsa::tracked(returns(ref))]
    fn fn_type_contents(self, db: &'db dyn salsa::Database) -> ty::FunctionTypeContents<'db> {
        let item = hir::FunctionId(self);
        TypeMapCtx::new(db, TypeMapItem::Function(item)).fn_type_contents(item)
    }

    // #[salsa::tracked]
    // fn fn_as_bare_fn(self, db: &'db dyn salsa::Database) -> ty::BareFn<'db> {
    //     todo!()
    //     // let item = hir::FunctionId(self);
    //     // let type_contents = item.typeco
    //     // let params = ty::BareFnParams::new(db, item.)
    //     // ty::BareFn::new(db ,)
    // }
}

#[cfg(test)]
mod test {
    use crate::{
        compiler::TypeMap,
        hir::{BodyMap, Item},
        input,
        syntax::NodeExt,
        test_helper::test_db,
    };

    pub fn stringify_type_map<'db>(
        db: &'db dyn salsa::Database,
        map: &'db TypeMap<'db>,
        body_map: &'db BodyMap<'db>,
        file: input::File,
    ) -> String {
        struct PrintCtx<'db> {
            db: &'db dyn salsa::Database,
            map: &'db TypeMap<'db>,
            body_map: &'db BodyMap<'db>,
            output: String,
            depth: u32,
            file: input::File,
        }

        impl<'db> PrintCtx<'db> {
            fn print_type_map(mut self) -> String {
                self.print_line("pats: ");
                self.add_depth(|this| {
                    this.print_pats();
                });

                // self.print_line("type_exprs: ");
                // self.add_depth(|this| {
                //     this.print_type_exprs();
                // });
                //
                self.print_line("errors: ");
                self.add_depth(|this| {
                    this.print_diagnostics();
                });
                self.output
            }

            fn print_diagnostics(&mut self) {
                for diagnostic in self.map.diagnostics.iter() {
                    self.print_line(&diagnostic.message);
                }
            }

            fn print_exprs(&mut self) {
                for (expr, ty) in self.map.expr_types.iter() {
                    let node_id = self.body_map[*expr];
                    let node = self.file.tree(self.db).get(node_id).unwrap();
                    self.print_line(&format!(
                        "{}: {}",
                        node.text(self.file.contents(self.db)),
                        ty.stringify(self.db).value(self.db).replace("\n", "")
                    ));
                }
            }

            fn print_type_exprs(&mut self) {
                for (type_expr, ty) in self.map.ty_expr_types.iter() {
                    let node_id = self.body_map[*type_expr];
                    let node = self.file.tree(self.db).get(node_id).unwrap();
                    self.print_line(&format!(
                        "{}: {}",
                        node.text(self.file.contents(self.db)),
                        ty.stringify(self.db).value(self.db).replace("\n", "")
                    ));
                }
            }

            fn print_pats(&mut self) {
                for (pat, ty) in self.map.pat_types.iter() {
                    let node_id = self.body_map[*pat];
                    let node = self.file.tree(self.db).get(node_id).unwrap();
                    self.print_line(&format!(
                        "{}: {}",
                        node.text(self.file.contents(self.db)),
                        ty.stringify(self.db).value(self.db)
                    ));
                }
            }

            fn add_depth(&mut self, f: impl FnOnce(&mut Self)) {
                self.depth += 1;
                f(self);
                self.depth -= 1;
            }

            fn print_line(&mut self, line: &str) {
                (0..self.depth).for_each(|_| self.output.push_str("  "));
                self.output.push_str(line);
                self.output.push('\n');
            }
        }

        PrintCtx {
            db,
            map,
            body_map,
            output: Default::default(),
            depth: 0,
            file,
        }
        .print_type_map()
    }

    fn type_contents(source: &str) -> String {
        let mut test_db = test_db();
        let file = test_db.file(source);
        let func = file
            .item_tree(&test_db.db)
            .items()
            .items(&test_db.db)
            .iter()
            .find_map(|i| {
                if let Item::Function(func) = i {
                    Some(*func)
                } else {
                    None
                }
            })
            .unwrap();
        salsa::attach(&test_db.db, || {
            let type_map = &func.fn_type_contents(&test_db.db).type_map;
            let body_map = &func.contents(&test_db.db).map;
            stringify_type_map(&test_db.db, type_map, body_map, file)
        })
    }

    fn type_body_contents(source: &str) -> String {
        let mut test_db = test_db();
        let file = test_db.file(source);
        let func = file
            .item_tree(&test_db.db)
            .items()
            .items(&test_db.db)
            .iter()
            .find_map(|i| {
                if let Item::Function(func) = i
                    && let Some(name) = func.name(&test_db.db)
                    && name.value(&test_db.db) == "test"
                {
                    Some(*func)
                } else {
                    None
                }
            })
            .unwrap();
        salsa::attach(&test_db.db, || {
            let type_map = &func.type_body_contents(&test_db.db).type_map;
            let body_map = &func.body(&test_db.db).map;
            stringify_type_map(&test_db.db, type_map, body_map, file)
        })
    }

    #[test]
    fn primitives() {
        insta::assert_snapshot!(
            "block",
            type_body_contents(
                "fn test() {
                    let x = {
                        let z = 2;
                        z
                    }
                    let y = { true };
                }"
            )
        );
        insta::assert_snapshot!(
            "args_mismatch",
            type_body_contents(
                "
                fn test() {
                    func(10, 10);
                }

                fn func(a: builtin::Number, b: builtin::Bool) { }
                "
            )
        );
        insta::assert_snapshot!(
            "intrisinc_call",
            type_body_contents(
                "
                use builtin::op::add;

                fn test() {
                    add(1,2);
                }
                "
            )
        );
        insta::assert_snapshot!(
            "let_stmt",
            type_body_contents(
                "
                use builtin::Number;
                fn test() {
                    let a: Number = 1;
                    let b: Number? = 1;
                    let c: Number? = nil;
                    let d = 1;
                    let e = nil;
                    let f = {
                        let a = 1;
                        a
                    };
                }
                "
            )
        );
        insta::assert_snapshot!(
            "assign",
            type_body_contents(
                "
                fn test() {
                    let mut a = 1;
                    a = 2;
                    a = \"2\";
                    b = 3;

                    let c = 1;
                    c = 2;

                    let mut d = 1;
                    let d: () = (d = 2);

                    let e = 1;
                    let e = e;
                }
                "
            )
        );
        insta::assert_snapshot!(
            "scope_hierarchy",
            type_body_contents(
                "
            fn test() {
                let y = true;
                {
                    let y = y;
                }
            }
            "
            )
        );
        //TODO: figure out why glob imports fail here
        insta::assert_snapshot!(
            "func_result",
            type_body_contents(
                "
                use builtin::*;
                use builtin::{Number, Bool};
                fn test() {
                    let s = example(
                        foo: true,
                    );
                }

                fn example(foo: Bool = true, bar: Bool = false) -> builtin::String {

                }
                "
            )
        );
    }
}
