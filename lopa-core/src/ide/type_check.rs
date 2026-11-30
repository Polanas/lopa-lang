use std::sync::Arc;

use itertools::Itertools;

use crate::{
    common::PathNodeType,
    def::{
        HirNodeId, ItemContainer, Symbol,
        hir::{
            self, BodyMapSource, Builtin, Class, Enum, Expr, Function, HirNode, ImplBlock,
            ItemTypeExpr, Member, MemberList, Module, Path, Struct, Trait, TraitContents, TypeExpr,
            TypeExprKind,
        },
        mir::{
            self, BareFn, BareFnParam, BareFnParams, ClassTypeContents, EnumTypeContents, FnParam,
            FnParamKind, FnParams, FunctionTypeContents, ImplTypeContents, ImplTypes,
            StructTypeContents, TraitTypeContents, Type, TypeKind, TypeList,
        },
    },
    ide::{Diagnostic, DiagnosticKind, DiagnosticLocation, Root, TypeModuleDefKind},
};

// #[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue, Hash)]
// pub enum TypeSource<'db> {
//     Expr(Expr<'db>),
//     TypeExpr(TypeExpr<'db>),
//     Pat(Pat<'db>),
// }
//
// #[derive(salsa::SalsaValue, PartialEq)]
// pub struct TypeCheckMap<'db> {
//     pub items: indexmap::IndexMap<TypeSource<'db>, Type<'db>>,
//     pub diagnostics: Vec<Diagnostic>,
// }
//
#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue, Hash)]
pub enum ExpectedTypeGotValueSource<'db> {
    Module(Module<'db>),
    Function(Function<'db>),
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub enum TypeDiagnostic<'db> {
    TypeMismatch {
        expected: Type<'db>,
        actual: Type<'db>,
        expr: Expr<'db>,
    },
    UnknownType {
        id: HirNodeId,
        source: BodyMapSource<'db>,
        node_type: PathNodeType,
    },
    UnknownValue {
        name: Symbol,
    },
    NoSelf {
        type_expr: TypeExpr<'db>,
    },
    ExpectedTypeGotValue {
        source: ExpectedTypeGotValueSource<'db>,
    },
    Unsupported,
}
//
// #[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
// enum CheckedItem<'db> {
//     Function(Function<'db>),
// }
//
// #[derive(Clone, PartialEq, salsa::SalsaValue)]
// struct FunctionTypeContents<'db> {
//     pub type_map: Arc<TypeCheckMap<'db>>,
//     pub params: TypeList<'db>,
//     pub output_type: Option<Type<'db>>,
// }
//
// impl<'db> ResolveOutput<'db> {
//     pub fn from_type(ty: ResolveType<'db>) -> Self {
//         Self {
//             ty: Some(ty),
//             value: None,
//         }
//     }
//
//     pub fn from_value(value: ResolveValue<'db>) -> Self {
//         Self {
//             ty: None,
//             value: Some(value),
//         }
//     }
// }
//
#[derive(Debug, Hash, Clone, Copy, PartialEq, Eq, salsa::SalsaValue)]
pub enum ResolveValue<'db> {
    Function(Function<'db>),
    Variant {
        item: Enum<'db>,
        member: Member<'db>,
    },
}

#[derive(Debug, Hash, Clone, Copy, PartialEq, Eq, salsa::SalsaValue)]
pub enum ResolveOutput<'db> {
    ModuleDef(TypeModuleDefKind<'db>),
    Type(Type<'db>),
}
//
// #[derive(Debug, Hash, Clone, Copy, PartialEq, Eq, salsa::SalsaValue, Default)]
// pub struct ResolveOutputType<'db> {
//     pub ty: Option<Type<'db>>,
//     pub value: Option<Type<'db>>,
// }
//
#[derive(salsa::Supertype, PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
pub enum TypeCheckItem<'db> {
    Function(Function<'db>),
    Struct(Struct<'db>),
    Class(Class<'db>),
    Trait(Trait<'db>),
    Enum(Enum<'db>),
    Impl(ImplBlock<'db>),
}

struct TypeCheckCtx<'db> {
    db: &'db dyn salsa::Database,
    root: Root,
    item: TypeCheckItem<'db>,
    module: Module<'db>,
    diagnostics: Vec<Diagnostic>,
}

impl<'db> TypeCheckCtx<'db> {
    pub fn impl_contents(mut self, item: ImplBlock<'db>) -> ImplTypeContents<'db> {
        let types = match item.contents(self.db).impl_types {
            hir::ImplTypes::Inherent(ty) => mir::ImplTypes::Inherent(self.resolve_type_expr(ty)),
            hir::ImplTypes::Trait { trait_ty, impl_ty } => mir::ImplTypes::Trait {
                trait_ty: self.resolve_type_expr(trait_ty),
                impl_ty: self.resolve_type_expr(impl_ty),
            },
        };
        ImplTypeContents {
            types,
            diagnostics: self.diagnostics,
        }
    }

    pub fn function_contents(mut self, item: Function<'db>) -> FunctionTypeContents<'db> {
        let contents = item.contents(self.db);
        FunctionTypeContents {
            params: FnParams::new(
                self.db,
                contents
                    .params
                    .params(self.db)
                    .iter()
                    .enumerate()
                    .map(|(index, p)| {
                        FnParam::new(
                            self.db,
                            match p.kind(self.db) {
                                hir::FnParamKind::Slf => {
                                    FnParamKind::Slf(match item.container(self.db) {
                                        ItemContainer::Module(_) => {
                                            self.diagnostics.push(Diagnostic {
                                                message: String::from("`self` can only be used in associative functions"),
                                                location: DiagnosticLocation::Param {
                                                    fn_item_id: item.id(self.db),
                                                    param_index: index,
                                                },
                                                kind: DiagnosticKind::TypeError,
                                            });
                                            Type::unknown(self.db)
                                        }
                                        ItemContainer::Class(item) => item.ty(self.db),
                                        ItemContainer::Enum(item) => item.ty(self.db),
                                        ItemContainer::Struct(item) => item.ty(self.db),
                                        ItemContainer::Trait(item) => item.ty(self.db),
                                        ItemContainer::Impl(item) => {
                                            item.type_contents(self.db).types.impl_ty()
                                        }
                                    })
                                }
                                hir::FnParamKind::Pat { ty, .. } => FnParamKind::Pat(
                                    ty.map(|t| self.resolve_type_expr(t))
                                        .unwrap_or_else(|| Type::unknown(self.db)),
                                ),
                            },
                        )
                    })
                    .collect_vec(),
            ),
            output: contents
                .output
                .map(|t| self.resolve_type_expr(t))
                .unwrap_or_else(|| Type::unknown(self.db)),
            diagnostics: self.diagnostics,
        }
    }

    pub fn struct_contents(mut self, item: Struct<'db>) -> StructTypeContents<'db> {
        StructTypeContents {
            member_types: self.member_types(item.contents(self.db).members),
            diagnostics: self.diagnostics,
        }
    }

    pub fn class_contents(mut self, item: Class<'db>) -> ClassTypeContents<'db> {
        ClassTypeContents {
            member_types: self.member_types(item.contents(self.db).members),
            diagnostics: self.diagnostics,
        }
    }

    pub fn trait_contents(mut self, item: Trait<'db>) -> TraitTypeContents<'db> {
        TraitTypeContents {
            member_types: self.member_types(item.contents(self.db).members),
            diagnostics: self.diagnostics,
        }
    }

    pub fn enum_contents(mut self, item: Enum<'db>) -> EnumTypeContents<'db> {
        EnumTypeContents {
            member_types: self.member_types(item.contents(self.db).members),
            diagnostics: self.diagnostics,
        }
    }

    pub fn member_types(&mut self, members: MemberList<'db>) -> TypeList<'db> {
        TypeList::new(
            self.db,
            members
                .members(self.db)
                .iter()
                .map(|m| match m.kind(self.db) {
                    hir::MemberKind::Field(field) => field
                        .ty(self.db)
                        .map(|t| self.resolve_item_type_expr(t))
                        .unwrap_or_else(|| Type::new(self.db, TypeKind::Unknown)),
                    hir::MemberKind::Function(function) => function.ty(self.db),
                    hir::MemberKind::Variant(variant) => variant
                        .ty(self.db)
                        .map(|t| self.resolve_item_type_expr(t))
                        .unwrap_or_else(|| Type::new(self.db, TypeKind::Unknown)),
                })
                .collect_vec(),
        )
    }

    fn resolve_item_type_expr(&mut self, type_expr: ItemTypeExpr<'db>) -> Type<'db> {
        match type_expr.kind(self.db) {
            hir::ItemTypeExprKind::TypeExpr(type_expr) => self.resolve_type_expr(type_expr),
            hir::ItemTypeExprKind::Struct(item) => item.ty(self.db),
            hir::ItemTypeExprKind::Enum(item) => item.ty(self.db),
            hir::ItemTypeExprKind::Class(item) => item.ty(self.db),
        }
    }

    fn resolve_type_expr(&mut self, type_expr: TypeExpr<'db>) -> Type<'db> {
        match type_expr.kind(self.db) {
            TypeExprKind::Unit => Type::new(self.db, TypeKind::Unit),
            TypeExprKind::Never => Type::new(self.db, TypeKind::Never),
            TypeExprKind::SelfTy => {
                match self.item {
                    //TODO: finish when all signatures are done, use container()
                    TypeCheckItem::Function(item) => todo!(),
                    TypeCheckItem::Struct(item) => todo!(),
                    TypeCheckItem::Class(item) => todo!(),
                    TypeCheckItem::Trait(item) => todo!(),
                    TypeCheckItem::Enum(item) => todo!(),
                    TypeCheckItem::Impl(item) => match item.type_contents(self.db).types {
                        ImplTypes::Inherent(ty) => ty,
                        ImplTypes::Trait { impl_ty, .. } => impl_ty,
                    },
                }
            }
            TypeExprKind::Tuple(types) | TypeExprKind::Dyn(types) => {
                let types = types
                    .types(self.db)
                    .iter()
                    .map(|ty| self.resolve_type_expr(*ty))
                    .collect_vec();
                Type::new(self.db, TypeKind::Tuple(TypeList::new(self.db, types)))
            }
            TypeExprKind::Path(path) => self.resolve_path(path, type_expr),
            TypeExprKind::Nilable(type_expr) => Type::new(
                self.db,
                TypeKind::nilable(self.db, self.resolve_type_expr(type_expr)),
            ),
            TypeExprKind::Paren(type_expr) => self.resolve_type_expr(type_expr),
            TypeExprKind::Fn { params, output } => Type::new(
                self.db,
                TypeKind::BareFn(BareFn::new(
                    self.db,
                    BareFnParams::new(
                        self.db,
                        params
                            .params(self.db)
                            .iter()
                            .map(|p| {
                                BareFnParam::new(
                                    self.db,
                                    p.name(self.db),
                                    p.ty(self.db)
                                        .map(|ty| self.resolve_type_expr(ty))
                                        .unwrap_or_else(|| Type::new(self.db, TypeKind::Unknown)),
                                )
                            })
                            .collect_vec(),
                    ),
                    output
                        .map(|o| self.resolve_type_expr(o))
                        .unwrap_or_else(|| Type::new(self.db, TypeKind::Unit)),
                )),
            ),
        }
    }

    fn resolve_path<H: HirNode<'db>>(&mut self, path: Path<'db>, node: H) -> Type<'db> {
        let segments = path.segments(self.db).iter().enumerate();
        let mut current = TypeModuleDefKind::Module(self.module);

        for (id, &segment) in segments {
            match segment.kind(self.db) {
                hir::PathSegmentKind::Root => {
                    current = TypeModuleDefKind::Module(self.root.root_module(self.db).unwrap())
                }
                hir::PathSegmentKind::Super => {
                    let Some(parent) = current.parent(self.db) else {
                        self.diagnostics.push(Diagnostic {
                            message: String::from("too many leading `super` keywords"),
                            location: node.location(self.db, id),
                            kind: DiagnosticKind::TypeError,
                        });
                        return Type::new(self.db, TypeKind::Unknown);
                    };
                    current = TypeModuleDefKind::Module(parent);
                }
                hir::PathSegmentKind::Slf => {}
                hir::PathSegmentKind::Symbol(symbol) => match current {
                    TypeModuleDefKind::Module(item) => {
                        match item.scope(self.db).resolve_type(self.db, symbol) {
                            Ok(item) => current = item.kind,
                            Err(message) => {
                                self.diagnostics.push(Diagnostic {
                                    message,
                                    location: node.location(self.db, id),
                                    kind: DiagnosticKind::TypeError,
                                });
                                return Type::new(self.db, TypeKind::Unknown);
                            }
                        }
                    }
                    _ => {
                        self.diagnostics.push(Diagnostic {
                            message: String::from("not implemented yet"),
                            location: node.location(self.db, id),
                            kind: DiagnosticKind::TypeError,
                        });
                        return Type::new(self.db, TypeKind::Unknown);
                    } // TypeModuleDef::Struct(item) => unimplemented!(),
                      // TypeModuleDef::Class(item) => unimplemented!(),
                      // TypeModuleDef::Trait(item) => unimplemented!(),
                      // TypeModuleDef::Enum(item) => unimplemented!(),
                      // TypeModuleDef::Builtin(item) => unimplemented!(),
                },
            }
        }

        match current {
            TypeModuleDefKind::Struct(item) => item.ty(self.db),
            TypeModuleDefKind::Class(item) => item.ty(self.db),
            TypeModuleDefKind::Trait(item) => item.ty(self.db),
            TypeModuleDefKind::Enum(item) => item.ty(self.db),
            TypeModuleDefKind::Builtin(item) => item.ty(self.db),
            TypeModuleDefKind::Module(item) => {
                self.diagnostics.push(Diagnostic {
                    message: format!(
                        "expected type, found module `{}`",
                        item.name(self.db).value(self.db),
                    ),
                    location: node.location(self.db, path.segments(self.db).len() - 1),
                    kind: DiagnosticKind::TypeError,
                });
                return Type::new(self.db, TypeKind::Unknown);
            }
        }
    }

    //
    //     fn resolve_name(
    //         &mut self,
    //         segment: PathSegment<'db>,
    //         parent: TypeModuleDef<'db>,
    //     ) -> Result<ResolveOutput<'db>, String> {
    //         match segment.kind(self.db) {
    //             hir::PathSegmentKind::Root => Ok(ResolveOutput::from_type(ResolveType::Module(
    //                 self.root.root_module(self.db).unwrap(),
    //             ))),
    //             hir::PathSegmentKind::Super => {
    //                 let TypeModuleDef::Module(parent) = parent else {
    //                     return Err(String::from("`super` can only be used on modules"));
    //                 };
    //                 if let Some(parent) = parent.parent(self.db) {
    //                     Ok(ResolveOutput::from_type(ResolveType::Module(parent)))
    //                 } else {
    //                     Err()
    //                 }
    //             }
    //             hir::PathSegmentKind::Slf => {
    //                 let TypeModuleDef::Module(parent) = parent else {
    //                     return Err(String::from("`self` can only be used on modules"));
    //                 };
    //                 Ok(ResolveOutput::from_type(ResolveType::Module(parent)))
    //             }
    //             hir::PathSegmentKind::SelfType => Ok(ResolveOutput::from_type(match self.item {
    //                 Item::Struct(item) => ResolveType::Struct(item),
    //                 Item::Class(item) => ResolveType::Class(item),
    //                 //TODO: should be the concrete impl type, not trait itself
    //                 Item::Trait(item) => ResolveType::Trait(item),
    //                 Item::Enum(item) => ResolveType::Enum(item),
    //                 Item::Module(item) => ResolveType::Module(item),
    //                 Item::Impl(item) => item.type_contents(self.db).
    //                 Item::Use(_) | Item::Function(_) => {
    //                     return Err(String::from("`Self` cannot be used in this context"));
    //                 }
    //             })),
    //             hir::PathSegmentKind::Symbol(symbol) => self
    //                 .module
    //                 .scope(self.db)
    //                 .types
    //                 .get(&symbol)
    //                 .copied()
    //                 .ok_or_else(|| format!("could not find `{}` in this scope", symbol.value(self.db))),
    //         }
    //     }
}
//
#[salsa::tracked]
impl<'db> ImplBlock<'db> {
    #[salsa::tracked(returns(ref))]
    pub fn type_contents(self, db: &'db dyn salsa::Database) -> ImplTypeContents<'db> {
        let parent = self.parent(db);
        let ctx = TypeCheckCtx {
            db,
            root: parent.root(db),
            module: parent,
            diagnostics: Vec::new(),
            item: TypeCheckItem::Impl(self),
        };
        ctx.impl_contents(self)
    }
}

#[salsa::tracked]
impl<'db> Enum<'db> {
    pub fn ty(self, db: &'db dyn salsa::Database) -> Type<'db> {
        Type::new(
            db,
            TypeKind::Enum {
                value: self,
                generics: TypeList::empty(db),
            },
        )
    }

    #[salsa::tracked(returns(ref))]
    pub fn type_contents(self, db: &'db dyn salsa::Database) -> EnumTypeContents<'db> {
        let parent = self.parent(db);
        let ctx = TypeCheckCtx {
            db,
            root: parent.root(db),
            module: parent,
            diagnostics: Vec::new(),
            item: TypeCheckItem::Enum(self),
        };
        ctx.enum_contents(self)
    }
}

#[salsa::tracked]
impl<'db> Function<'db> {
    pub fn ty(self, db: &'db dyn salsa::Database) -> Type<'db> {
        Type::new(
            db,
            TypeKind::Function {
                value: self,
                generics: TypeList::empty(db),
            },
        )
    }

    #[salsa::tracked(returns(ref))]
    pub fn type_contents(self, db: &'db dyn salsa::Database) -> FunctionTypeContents<'db> {
        let parent = self.parent(db);
        let ctx = TypeCheckCtx {
            db,
            root: parent.root(db),
            module: parent,
            diagnostics: Vec::new(),
            item: TypeCheckItem::Function(self),
        };
        ctx.function_contents(self)
    }
}

#[salsa::tracked]
impl<'db> Struct<'db> {
    pub fn ty(self, db: &'db dyn salsa::Database) -> Type<'db> {
        Type::new(
            db,
            TypeKind::Struct {
                value: self,
                generics: TypeList::empty(db),
            },
        )
    }

    #[salsa::tracked(returns(ref))]
    pub fn type_contents(self, db: &'db dyn salsa::Database) -> StructTypeContents<'db> {
        let parent = self.parent(db);
        let ctx = TypeCheckCtx {
            db,
            root: parent.root(db),
            module: parent,
            diagnostics: Vec::new(),
            item: TypeCheckItem::Struct(self),
        };
        ctx.struct_contents(self)
    }
}

#[salsa::tracked]
impl<'db> Class<'db> {
    pub fn ty(self, db: &'db dyn salsa::Database) -> Type<'db> {
        Type::new(
            db,
            TypeKind::Class {
                value: self,
                generics: TypeList::empty(db),
            },
        )
    }

    #[salsa::tracked(returns(ref))]
    pub fn type_contents(self, db: &'db dyn salsa::Database) -> ClassTypeContents<'db> {
        let parent = self.parent(db);
        let ctx = TypeCheckCtx {
            db,
            root: parent.root(db),
            module: parent,
            diagnostics: Vec::new(),
            item: TypeCheckItem::Class(self),
        };
        ctx.class_contents(self)
    }
}

#[salsa::tracked]
impl<'db> Trait<'db> {
    pub fn ty(self, db: &'db dyn salsa::Database) -> Type<'db> {
        Type::new(
            db,
            TypeKind::Trait {
                value: self,
                generics: TypeList::empty(db),
            },
        )
    }

    #[salsa::tracked(returns(ref))]
    pub fn type_contents(self, db: &'db dyn salsa::Database) -> TraitTypeContents<'db> {
        let parent = self.parent(db);
        let ctx = TypeCheckCtx {
            db,
            root: parent.root(db),
            module: parent,
            diagnostics: Vec::new(),
            item: TypeCheckItem::Trait(self),
        };
        ctx.trait_contents(self)
    }
}

impl<'db> Builtin<'db> {
    pub fn ty(self, db: &'db dyn salsa::Database) -> Type<'db> {
        Type::new(db, TypeKind::Builtin(self.kind(db)))
    }
}

impl<'db> Member<'db> {
    pub fn ty(self, db: &'db dyn salsa::Database) -> Type<'db> {
        match self.parent(db) {
            hir::MemberParentItem::Struct(item) => {
                item.type_contents(db).member_types.types(db)[self.index(db)]
            }
            hir::MemberParentItem::Enum(item) => {
                item.type_contents(db).member_types.types(db)[self.index(db)]
            }
            hir::MemberParentItem::Class(item) => {
                item.type_contents(db).member_types.types(db)[self.index(db)]
            }
            hir::MemberParentItem::Trait(item) => {
                item.type_contents(db).member_types.types(db)[self.index(db)]
            }
        }
    }
}

//
// // // //NOTE: currently this only typechecks functions
// // // //TODO: make sure all Bodies are supported, including those attached to fields
// // struct TypeCheckBodyCtx<'db> {
// //     db: &'db dyn salsa::Database,
// //     items: indexmap::IndexMap<TypeSource<'db>, Type<'db>>,
// //     self_ty: Option<Type<'db>>,
// //     path_map: Arc<PathMap<'db>>,
// //     scopes: Arc<ExprScopes<'db>>,
// //     diagnostics: Vec<TypeDiagnostic<'db>>,
// // }
// //
// // impl<'db> HirWalker<'db> for TypeCheckBodyCtx<'db> {
// //     type Context = ();
// //     fn walk_type_expr(
// //         &mut self,
// //         db: &'db dyn salsa::Database,
// //         type_expr: TypeExpr<'db>,
// //         ctx: &mut (),
// //     ) {
// //         let ty = self.infer_type_expr(type_expr);
// //         self.items.insert(TypeSource::TypeExpr(type_expr), ty);
// //         walk_type_expr(db, self, type_expr, ctx);
// //     }
// // }
// //
// // impl<'db> TypeCheckBodyCtx<'db> {
// //     fn new(
// //         db: &'db dyn salsa::Database,
// //         self_ty: Option<Type<'db>>,
// //         path_map: Arc<PathMap<'db>>,
// //         scopes: Arc<ExprScopes<'db>>,
// //     ) -> Self {
// //         Self {
// //             db,
// //             self_ty,
// //             path_map,
// //             scopes,
// //             diagnostics: Default::default(),
// //             items: Default::default(),
// //         }
// //     }
// //
// //     fn check_expr(&mut self, expr: Expr<'db>, expected: Option<Type<'db>>) -> Type<'db> {
// //         todo!()
// //     }
// //     fn infer_expr(&mut self, expr: Expr<'db>) -> Type<'db> {
// //         match expr.kind(self.db) {
// //             ExprKind::Unit => Type::new(self.db, TypeKind::Unit),
// //             ExprKind::Lit(lit_kind) => todo!(),
// //             // ExprKind::Lit(lit_kind) => Type::new(self.db, TypeKind::Lit(lit_kind)),
// //             ExprKind::Path(path) => {
// //                 let symbols = path.as_symbol_list(self.db);
// //                 let Some(scope) = self.scopes.scope_for_expr(expr) else {
// //                     return Type::new(self.db, TypeKind::Unknown);
// //                 };
// //                 if symbols.symbols(self.db).len() == 1
// //                     && let Some(&name) = symbols.symbols(self.db).first()
// //                 {
// //                     let Some(entry) = self.scopes.resolve_name_in_scope(scope, name) else {
// //                         self.error(TypeDiagnostic::UnknownValue { name });
// //                         return Type::new(self.db, TypeKind::Unknown);
// //                     };
// //                     return self
// //                         .pat_ty(TypeSource::Pat(entry.pat()))
// //                         .expect("pat should be resolved at this point");
// //                 }
// //                 //error is handled by the path map
// //                 let Some(item) = self.path_map.items.get(&path.as_symbol_list(self.db)) else {
// //                     return Type::new(self.db, TypeKind::Unknown);
// //                 };
// //                 match item {
// //                     super::ResolveItem::Value(value) | super::ResolveItem::Both { value, .. } => {
// //                         match value {
// //                             super::ValueModuleDef::Function(item) => Type::new(
// //                                 self.db,
// //                                 TypeKind::Function {
// //                                     value: *item,
// //                                     generics: TypeList::new(self.db, []),
// //                                 },
// //                             ),
// //                         }
// //                     }
// //                     super::ResolveItem::Type(_) => {
// //                         self.error(TypeDiagnostic::Unsupported);
// //                         Type::new(self.db, TypeKind::Unknown)
// //                     }
// //                 }
// //             }
// //             ExprKind::As { expr, ty } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Is { expr, pat } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::IsNot { expr, pat } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::SelfExpr => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Closure {
// //                 params,
// //                 body,
// //                 output,
// //             } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Field { name, expr } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Method {
// //                 expr,
// //                 name,
// //                 generic_args,
// //                 args,
// //             } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Record { path, fields } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Binary { lhs, rhs, kind } => {
// //                 let lhs = self.infer_expr(lhs);
// //                 let rhs = self.infer_expr(rhs);
// //                 todo!()
// //             }
// //             ExprKind::Unary { expr, kind } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Index { base, index } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Call { func, args } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Block { stmts } => {
// //                 let mut ty = Type::new(self.db, TypeKind::Unit);
// //                 for (position, stmt) in stmts.stmts(self.db).iter().with_position() {}
// //                 ty
// //             }
// //             ExprKind::Paren(expr) => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Return(expr) => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::If(if_expr) => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Loop { block } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::While { cond, block } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::For {
// //                 loop_expr,
// //                 iterable,
// //                 block,
// //             } => Type::new(self.db, TypeKind::Unknown),
// //             ExprKind::Tuple { exprs } => Type::new(self.db, TypeKind::Unknown),
// //         }
// //     }
// //
// //     fn infer_stmt(&mut self, stmt: Stmt<'db>) -> Option<Type<'db>> {
// //         match stmt.kind(self.db) {
// //             crate::def::hir::StmtKind::Let { pat, ty, expr } => {
// //                 //let x: int? = nil;
// //                 todo!()
// //             }
// //             crate::def::hir::StmtKind::Expr { expr, semi } => {
// //                 let ty = self.infer_expr(expr);
// //                 Some(if semi.is_some() {
// //                     Type::new(self.db, TypeKind::Unit)
// //                 } else {
// //                     ty
// //                 })
// //             }
// //         }
// //     }
// //
// //     fn infer_item_type_expr(&mut self, ty: ItemTypeExpr<'db>) -> Type<'db> {
// //         match ty.kind(self.db) {
// //             crate::def::hir::ItemTypeExprKind::TypeExpr(type_expr) => {
// //                 self.infer_type_expr(type_expr)
// //             }
// //             crate::def::hir::ItemTypeExprKind::Struct(item) => Type::new(
// //                 self.db,
// //                 TypeKind::Struct {
// //                     value: item,
// //                     generics: TypeList::new(self.db, []),
// //                 },
// //             ),
// //             crate::def::hir::ItemTypeExprKind::Enum(item) => Type::new(
// //                 self.db,
// //                 TypeKind::Enum {
// //                     value: item,
// //                     generics: TypeList::new(self.db, []),
// //                 },
// //             ),
// //             crate::def::hir::ItemTypeExprKind::Class(item) => Type::new(
// //                 self.db,
// //                 TypeKind::Class {
// //                     value: item,
// //                     generics: TypeList::new(self.db, []),
// //                 },
// //             ),
// //         }
// //     }
// //
// //     fn infer_type_expr(&mut self, type_expr: TypeExpr<'db>) -> Type<'db> {
// //         match type_expr.kind(self.db) {
// //             TypeExprKind::Any => Type::new(self.db, TypeKind::Any),
// //             TypeExprKind::Unit => Type::new(self.db, TypeKind::Unit),
// //             TypeExprKind::Never => Type::new(self.db, TypeKind::Never),
// //             TypeExprKind::SelfTy => {
// //                 if let Some(self_ty) = self.self_ty {
// //                     self_ty
// //                 } else {
// //                     self.error(TypeDiagnostic::NoSelf { type_expr });
// //                     Type::new(self.db, TypeKind::Unknown)
// //                 }
// //             }
// //             TypeExprKind::Tuple(types) | TypeExprKind::Dyn(types) => {
// //                 let types = types
// //                     .types(self.db)
// //                     .iter()
// //                     .map(|ty| self.infer_type_expr(*ty))
// //                     .collect_vec();
// //                 Type::new(self.db, TypeKind::Tuple(TypeList::new(self.db, types)))
// //             }
// //             TypeExprKind::Lit(lit_kind) => Type::new(self.db, TypeKind::Lit(lit_kind)),
// //             TypeExprKind::Path(path) => {
// //                 self.infer_path(path.as_symbol_list(self.db), type_expr, PathNodeType::Type)
// //             }
// //             TypeExprKind::Nilable(type_expr) => Type::new(
// //                 self.db,
// //                 TypeKind::nilable(self.db, self.infer_type_expr(type_expr)),
// //             ),
// //             TypeExprKind::Paren(type_expr) => self.infer_type_expr(type_expr),
// //             TypeExprKind::Fn { params, output } => Type::new(
// //                 self.db,
// //                 TypeKind::BareFn(BareFn::new(
// //                     self.db,
// //                     BareFnParams::new(
// //                         self.db,
// //                         params
// //                             .params(self.db)
// //                             .iter()
// //                             .map(|p| {
// //                                 BareFnParam::new(
// //                                     self.db,
// //                                     p.name(self.db),
// //                                     p.ty(self.db)
// //                                         .map(|ty| self.infer_type_expr(ty))
// //                                         .unwrap_or_else(|| Type::new(self.db, TypeKind::Unknown)),
// //                                 )
// //                             })
// //                             .collect_vec(),
// //                     ),
// //                     output
// //                         .map(|o| self.infer_type_expr(o))
// //                         .unwrap_or_else(|| Type::new(self.db, TypeKind::Unit)),
// //                 )),
// //             ),
// //         }
// //     }
// //
// //     fn infer_path<H: HirNode<'db>>(
// //         &mut self,
// //         path: SymbolList,
// //         node: H,
// //         node_type: PathNodeType,
// //     ) -> Type<'db> {
// //         let Some(item) = self.path_map.items.get(&path) else {
// //             self.error(TypeDiagnostic::UnknownType {
// //                 id: node.hir_id(self.db),
// //                 source: node.body_map_source(self.db),
// //                 node_type,
// //             });
// //             return Type::new(self.db, TypeKind::Unknown);
// //         };
// //         match item {
// //             super::ResolveItem::Type(ty) | super::ResolveItem::Both { ty, .. } => match ty {
// //                 super::TypeModuleDef::Struct(item) => Type::new(
// //                     self.db,
// //                     TypeKind::Struct {
// //                         value: *item,
// //                         generics: TypeList::new(self.db, []),
// //                     },
// //                 ),
// //                 super::TypeModuleDef::Class(item) => Type::new(
// //                     self.db,
// //                     TypeKind::Class {
// //                         value: *item,
// //                         generics: TypeList::new(self.db, []),
// //                     },
// //                 ),
// //                 super::TypeModuleDef::Trait(item) => Type::new(
// //                     self.db,
// //                     TypeKind::Trait {
// //                         value: *item,
// //                         generics: TypeList::new(self.db, []),
// //                     },
// //                 ),
// //                 super::TypeModuleDef::Enum(item) => Type::new(
// //                     self.db,
// //                     TypeKind::Enum {
// //                         value: *item,
// //                         generics: TypeList::new(self.db, []),
// //                     },
// //                 ),
// //                 super::TypeModuleDef::Module(item) => {
// //                     self.error(TypeDiagnostic::ExpectedTypeGotValue {
// //                         source: ExpectedTypeGotValueSource::Module(*item),
// //                     });
// //
// //                     Type::new(self.db, TypeKind::Unknown)
// //                 }
// //             },
// //             super::ResolveItem::Value(def) => match def {
// //                 super::ValueModuleDef::Function(item) => {
// //                     self.error(TypeDiagnostic::ExpectedTypeGotValue {
// //                         source: ExpectedTypeGotValueSource::Function(*item),
// //                     });
// //                     Type::new(self.db, TypeKind::Unknown)
// //                 }
// //             },
// //         }
// //     }
// //
// //     fn error(&mut self, diagnostic: TypeDiagnostic<'db>) {
// //         self.diagnostics.push(diagnostic);
// //     }
// //
// //     fn insert_expr_ty(&mut self, expr: Expr<'db>, ty: Type<'db>) {
// //         self.items.insert(TypeSource::Expr(expr), ty);
// //     }
// //
// //     fn insert_pat_ty(&mut self, pat: Pat<'db>, ty: Type<'db>) {
// //         self.items.insert(TypeSource::Pat(pat), ty);
// //     }
// //
// //     fn pat_ty(&self, pat: TypeSource<'db>) -> Option<Type<'db>> {
// //         self.items.get(&pat).cloned()
// //     }
// //
// //     fn expr_ty(&self, expr: TypeSource<'db>) -> Option<Type<'db>> {
// //         self.items.get(&expr).cloned()
// //     }
// // }
// //
// // #[salsa::tracked]
// // impl<'db> Function<'db> {
// //     #[salsa::tracked(returns(ref))]
// //     fn type_contents(self, db: &'db dyn salsa::Database) -> FunctionTypeContents<'db> {
// //         // let ctx = TypeCheckCtx {
// //         //     db,
// //         //     items: todo!(),
// //         //     checked_item: CheckedItem::Function(self),
// //         //     self_ty: None,
// //         //     path_map: self.path_map(db),
// //         //     scopes: todo,
// //         //     diagnostics: todo!(),
// //         // };
// //         FunctionTypeContents {
// //             type_map: todo!(),
// //             params: todo!(),
// //             output_type: todo!(),
// //         }
// //     }
// // }
// //
// // // #[salsa::tracked]
// // // impl<'db> ImplBlock<'db> {
// // //     #[salsa::tracked(return(copy))]
// // //     pub fn types(self, db: &'db dyn salsa::Database) -> mir::ImplTypes<'db> {
// // //         let ctx = TypeCheckCtx::new(db, None,)
// // //     }
// // // }
// //
// // mod test {
// //     // fn infer_types(source: &str) -> String {
// //     //
// //     // }
// // }
// //
// // // #[salsa::tracked]
// // // impl<'db> Function<'db> {
// // //     #[salsa::tracked(returns(ref))]
// // //     fn type_check(self, db: &'db dyn salsa::Database) -> TypeCheckMap<'db> {
// // //         let mut ctx = TypeCheckCtx {
// // //             db,
// // //             func: self,
// // //             pattern_ty_map: Default::default(),
// // //             expr_ty_map: Default::default(),
// // //             diagnostics: Default::default(),
// // //         };
// // //         ctx.check_fn();
// // //         TypeCheckMap {
// // //             pattern_ty_map: ctx.pattern_ty_map,
// // //             expr_ty_map: ctx.expr_ty_map,
// // //             diagnostics: ctx.diagnostics,
// // //         }
// // //     }
// // // }
// // //
// // //
// // // impl<'db> TypeCheckCtx<'db> {
// // //     fn check_fn(&mut self) {
// // //         for param in self.func.contents(self.db).params.params(self.db) {
// // //             self.check_param(param);
// // //         }
// // //     }
// // //
// // //     fn check_param(&mut self, param: &FnParam<'db>) {
// // //         match param.kind(self.db) {
// // //             rate::def::hir::FnParamKind::Pat { ty, pat, expr } => {
// // //                 if let Some(ty) = ty
// // //                     && let Some(pat) = pat
// // //                 {
// // //                     //TODO: verify expression type
// // //                     //Also, checking that the pattern conforms the type needs to happen here
// // //                     // self.pattern_ty_map.insert(pat.id(self.db), ty)
// // //                 }
// // //             }
// // //             crate::def::hir::FnParamKind::SelfParam => {}
// // //         }
// // //     }
// // //
// // //     fn check_expr(&mut self, expr: Expr<'db>) -> Option<Type<'db>> {
// // //         if let Some(ty) = self.expr_ty(expr.id(self.db)) {
// // //             return Some(ty);
// // //         };
// // //         match expr.kind(self.db) {
// // //             crate::def::hir::ExprKind::Unit => {
// // //                 let ty = Type::new(self.db, TypeKind::Unit);
// // //                 self.insert_expr_ty(expr, ty);
// // //                 Some(ty)
// // //             }
// // //             crate::def::hir::ExprKind::Lit(lit_kind) => todo!(),
// // //             crate::def::hir::ExprKind::Path(path) => todo!(),
// // //             crate::def::hir::ExprKind::As { expr, ty } => todo!(),
// // //             crate::def::hir::ExprKind::Is { expr, pat } => todo!(),
// // //             crate::def::hir::ExprKind::IsNot { expr, pat } => todo!(),
// // //             crate::def::hir::ExprKind::SelfExpr => todo!(),
// // //             crate::def::hir::ExprKind::Closure {
// // //                 params,
// // //                 body,
// // //                 output,
// // //             } => todo!(),
// // //             crate::def::hir::ExprKind::Field { name, expr } => todo!(),
// // //             crate::def::hir::ExprKind::Method {
// // //                 expr,
// // //                 name,
// // //                 generic_args,
// // //                 args,
// // //             } => todo!(),
// // //             crate::def::hir::ExprKind::Record { path, fields } => todo!(),
// // //             crate::def::hir::ExprKind::Binary { lhs, rhs, kind } => todo!(),
// // //             crate::def::hir::ExprKind::Unary { expr, kind } => todo!(),
// // //             crate::def::hir::ExprKind::Index { base, index } => todo!(),
// // //             crate::def::hir::ExprKind::Call { func, args } => todo!(),
// // //             crate::def::hir::ExprKind::Block { stmts } => todo!(),
// // //             crate::def::hir::ExprKind::Paren(expr) => todo!(),
// // //             crate::def::hir::ExprKind::Return(expr) => todo!(),
// // //             crate::def::hir::ExprKind::If(if_expr) => todo!(),
// // //             crate::def::hir::ExprKind::Loop { block } => todo!(),
// // //             crate::def::hir::ExprKind::While { cond, block } => todo!(),
// // //             crate::def::hir::ExprKind::For {
// // //                 loop_expr,
// // //                 iterable,
// // //                 block,
// // //             } => todo!(),
// // //             crate::def::hir::ExprKind::Tuple { exprs } => todo!(),
// // //         }
// // //     }
// // //
// // // }
// // //
// // // fn path_type<'db>(
// // //     db: &'db dyn salsa::Database,
// // //     path: SymbolList,
// // //     path_map: &PathMap<'db>,
// // // ) -> Result<Type<'db>, Diagnostic> {
// // //     // let Some(item) = path_map.items.get(&path) else {
// // //     //     return Err(Diagnostic {
// // //     //         message: format!("cannot find type `{}` in this scope"),
// // //     //         location: todo!(),
// // //     //         kind: todo!(),
// // //     //     });
// // //     // };
// // //     todo!()
// // // }
