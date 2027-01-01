use std::{collections::HashMap, sync::Arc};

use crate::{
    common,
    hir::*,
    input,
    syntax::{self, AstNode as _, HasCompilerAttribs as _, NodeExt as _},
};

struct BodyCtx<'db> {
    db: &'db dyn salsa::Database,
    source: &'db str,
    file: input::File,
    map_source: Option<BodyMapSource<'db>>,
    map_ctx: BodyMapCtx<'db>,
}

impl<'db> BodyCtx<'db> {
    fn new(db: &'db dyn salsa::Database, source: &'db str, file: input::File) -> Self {
        Self {
            db,
            source,
            file,
            map_source: None,
            map_ctx: BodyMapCtx::new(db),
        }
    }

    fn fn_body(mut self, item: FunctionId<'db>) -> Option<FunctionBody<'db>> {
        self.map_source = Some(BodyMapSource::Function(item));
        let parse = self.file.parse(self.db);

        let ast_item = parse.cast::<syntax::FnItem>(
            self.db,
            self.file
                .ast_id_map(self.db)
                .node_id(item.ast_id(self.db))?,
        )?;
        let expr = ast_item
            .body()
            .map(syntax::Expr::BlockExpr)
            .and_then(|b| self.expr(b));
        let params = ast_item
            .params()
            .map(|p| p.params())
            .into_iter()
            .flatten()
            .filter_map(|p| self.fn_param_body(p))
            .collect_vec();

        Some(FunctionBody {
            map: self.map_ctx.map,
            expr,
            params: FnParamBodyList::new(self.db, params),
        })
    }

    fn field_body(mut self, item: FieldId<'db>) -> Option<FieldBody<'db>> {
        self.map_source = Some(BodyMapSource::Field(item));
        let parse = self.file.parse(self.db);
        let ast_item = parse.cast::<syntax::Field>(
            self.db,
            self.file
                .ast_id_map(self.db)
                .node_id(item.ast_id(self.db))?,
        )?;
        let expr = self.expr(ast_item.default_value()?)?;

        Some(FieldBody {
            map: self.map_ctx.map,
            body: expr,
        })
    }

    fn module_contents(mut self, item: ModuleId<'db>) -> Option<ModuleContents<'db>> {
        let parse = self.file.parse(self.db);
        let ast_item = parse.cast::<syntax::ModItem>(
            self.db,
            self.file
                .ast_id_map(self.db)
                .node_id(item.ast_id(self.db))?,
        )?;
        Some(ModuleContents {
            attribs: self.compiler_attrib_list(ast_item.attribs()),
            visibility: self.visibility(ast_item.visibility()),
        })
    }

    fn impl_contents(mut self, item: ImplId<'db>) -> Option<ImplContents<'db>> {
        self.map_source = Some(BodyMapSource::Impl(item));
        let parse = self.file.parse(self.db);
        let ast_item = parse.cast::<syntax::ImplItem>(
            self.db,
            self.file
                .ast_id_map(self.db)
                .node_id(item.ast_id(self.db))?,
        )?;

        let generics = ast_item
            .generics()
            .and_then(|g| self.generics(g))
            .unwrap_or_else(|| Generics::new(self.db, vec![]));

        let first = ast_item.first_type().and_then(|ty| self.type_expr(ty));
        let second = ast_item.second_type().and_then(|ty| self.type_expr(ty));
        let impl_types = match (first, second) {
            (Some(inherent), None) => ImplTypes::Inherent(inherent),
            (Some(trait_ty), Some(impl_ty)) => ImplTypes::Trait { trait_ty, impl_ty },
            _ => return None,
        };

        Some(ImplContents {
            map: self.map_ctx.map,
            generics,
            impl_types,
        })
    }

    fn use_contents(mut self, item: UseId<'db>) -> Option<UseContents<'db>> {
        self.map_source = Some(BodyMapSource::UseItem(item));
        let parse = self.file.parse(self.db);
        let ast_item = parse.cast::<syntax::UseItem>(
            self.db,
            self.file
                .ast_id_map(self.db)
                .node_id(item.ast_id(self.db))?,
        )?;
        let root = ast_item.use_tree().and_then(|t| self.use_tree(t));

        Some(UseContents {
            visibility: self.visibility(ast_item.visibility()),
            map: self.map_ctx.map,
            root,
        })
    }

    fn trait_contents(mut self, item: TraitId<'db>) -> Option<TraitContents<'db>> {
        self.map_source = Some(BodyMapSource::Trait(item));
        let parse = self.file.parse(self.db);
        let ast_item = parse.cast::<syntax::TraitItem>(
            self.db,
            self.file
                .ast_id_map(self.db)
                .node_id(item.ast_id(self.db))?,
        )?;

        Some(TraitContents {
            attribs: self.compiler_attrib_list(ast_item.attribs()),
            visibility: self.visibility(ast_item.visibility()),
            members: ast_item
                .members()
                .filter_map(|m| self.member_contents(m))
                .map(Into::into)
                .collect_vec(),
            name: self.name(ast_item.name()),
            map: self.map_ctx.map,
        })
    }

    fn class_contents(mut self, item: ClassId<'db>) -> Option<ClassContents<'db>> {
        self.map_source = Some(BodyMapSource::Class(item));
        let parse = self.file.parse(self.db);
        let ast_item = parse.cast::<syntax::ClassItem>(
            self.db,
            self.file
                .ast_id_map(self.db)
                .node_id(item.ast_id(self.db))?,
        )?;

        Some(ClassContents {
            attribs: self.compiler_attrib_list(ast_item.attribs()),
            visibility: self.visibility(ast_item.visibility()),
            members: ast_item
                .members()
                .filter_map(|m| self.member_contents(m))
                .map(Into::into)
                .collect_vec(),
            name: self.name(ast_item.name()),
            map: self.map_ctx.map,
        })
    }

    fn enum_contents(mut self, item: EnumId<'db>) -> Option<EnumContents<'db>> {
        self.map_source = Some(BodyMapSource::Enum(item));
        let parse = self.file.parse(self.db);
        let ast_item = parse.cast::<syntax::EnumItem>(
            self.db,
            self.file
                .ast_id_map(self.db)
                .node_id(item.ast_id(self.db))?,
        )?;

        Some(EnumContents {
            attribs: self.compiler_attrib_list(ast_item.attribs()),
            visibility: self.visibility(ast_item.visibility()),
            members: ast_item
                .members()
                .filter_map(|m| self.member_contents(m))
                .map(Into::into)
                .collect_vec(),
            name: self.name(ast_item.name()),
            map: self.map_ctx.map,
        })
    }

    fn struct_contents(mut self, item: StructId<'db>) -> Option<StructContents<'db>> {
        self.map_source = Some(BodyMapSource::Struct(item));
        let parse = self.file.parse(self.db);
        let ast_item = parse.cast::<syntax::StructItem>(
            self.db,
            self.file
                .ast_id_map(self.db)
                .node_id(item.ast_id(self.db))?,
        )?;

        Some(StructContents {
            attribs: self.compiler_attrib_list(ast_item.attribs()),
            visibility: self.visibility(ast_item.visibility()),
            members: ast_item
                .members()
                .filter_map(|m| self.member_contents(m))
                .map(Into::into)
                .collect_vec(),
            name: self.name(ast_item.name()),
            map: self.map_ctx.map,
        })
    }

    fn fn_contents(mut self, item: FunctionId<'db>) -> Option<FunctionContents<'db>> {
        self.map_source = Some(BodyMapSource::Function(item));
        let parse = self.file.parse(self.db);
        let ast_item = parse.cast::<syntax::FnItem>(
            self.db,
            self.file
                .ast_id_map(self.db)
                .node_id(item.ast_id(self.db))?,
        )?;
        let params = ast_item
            .params()
            .map(|p| p.params())
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(index, p)| self.fn_param_ty(p, index))
            .collect_vec();
        let generics = ast_item
            .generics()
            .and_then(|g| self.generics(g))
            .unwrap_or_else(|| Generics::new(self.db, vec![]));
        let output = ast_item
            .output()
            .and_then(|o| o.ty())
            .and_then(|ty| self.type_expr(ty));

        let expected_args_amount =
            (params.iter().filter(|p| p.is_required(self.db)).count()..params.len()).into();
        let params_by_name = params
            .iter()
            .filter_map(|p| p.label(self.db).map(|l| (l, *p)))
            .collect();

        Some(FunctionContents {
            attribs: self.compiler_attrib_list(ast_item.attribs()),
            visibility: self.visibility(ast_item.visibility()),
            name: self.name(ast_item.name()),
            output,
            params: FnParamTyList::new(self.db, params),
            generics,
            map: self.map_ctx.map,
            expected_args_amount,
            params_by_name,
        })
    }

    fn compiler_attrib_list(
        &mut self,
        attrib_list: Option<syntax::CompilerAttribList>,
    ) -> CompilerAttribList<'db> {
        let Some(attrib_list) = attrib_list else {
            return CompilerAttribList::new(self.db, vec![]);
        };
        let attribs = attrib_list
            .attribs()
            .filter_map(|attrib| self.compiler_attrib(attrib))
            .collect_vec();

        CompilerAttribList::new(self.db, attribs)
    }

    fn compiler_attrib(&mut self, attrib: syntax::CompilerAttrib) -> Option<CompilerAttrib<'db>> {
        let name = self.name(attrib.name())?;
        let items = attrib
            .items()
            .map(|i| self.compiler_attrib_item(i))
            .collect_vec();

        Some(CompilerAttrib::new(self.db, name, items))
    }

    fn compiler_attrib_item(
        &mut self,
        attrib: syntax::CompilerAttribItem,
    ) -> CompilerAttribItem<'db> {
        let lhs = attrib.lhs().and_then(|expr| self.expr(expr));
        let rhs = attrib.rhs().and_then(|expr| self.expr(expr));
        CompilerAttribItem::new(self.db, lhs, rhs)
    }

    fn visibility(&self, visibility: Option<syntax::Visibility>) -> Visibility {
        visibility
            .map(|v| v.visibility())
            .unwrap_or(Visibility::Private)
    }

    fn member_contents(&mut self, ast_member: syntax::Member) -> Option<MemberContents<'db>> {
        let id = self.file.ast_id_map(self.db).ast_id(ast_member.id())?;
        let attribs = self.compiler_attrib_list(ast_member.attribs());
        let member = self
            .file
            .item_tree(self.db)
            .item_by_id(id)?
            .as_member(self.db)?;
        Some(MemberContents {
            data: self.member_data(ast_member)?,
            attribs,
            member,
        })
    }

    fn member_data(&mut self, member: syntax::Member) -> Option<MemberData<'db>> {
        Some(match member.kind()? {
            syntax::MemberKind::Field(field) => MemberData::Field {
                visibility: self.visibility(field.visibility()),
                ty: field.ty().and_then(|ty| self.item_type_expr(ty)),
                name: self.name(field.name()),
            },
            syntax::MemberKind::FnItem(fn_item) => {
                let id = self.file.ast_id_map(self.db).ast_id(fn_item.id())?;
                MemberData::FnItem(FunctionId(self.file.item_tree(self.db).item_by_id(id)?))
            }
            syntax::MemberKind::Variant(variant) => MemberData::Variant {
                ty: variant.ty().and_then(|ty| self.item_type_expr(ty)),
                name: self.name(variant.name()),
            },
        })
    }

    fn use_tree(&mut self, use_tree_ast: syntax::UseTree) -> Option<UseTree<'db>> {
        Some(match use_tree_ast {
            syntax::UseTree::UseRootPath(path) => {
                let use_tree = self.use_tree(path.use_tree()?)?;
                self.alloc_use_tree(UseTreeKind::Root { use_tree }, use_tree_ast)
            }
            syntax::UseTree::UseSuperPath(path) => {
                let use_tree = self.use_tree(path.use_tree()?)?;
                self.alloc_use_tree(UseTreeKind::Super { use_tree }, use_tree_ast)
            }
            syntax::UseTree::UseSelf(_) => self.alloc_use_tree(UseTreeKind::SelfUse, use_tree_ast),
            syntax::UseTree::UsePath(path) => {
                let name = path
                    .name()
                    .and_then(|n| n.text(self.source))
                    .map(|t| Symbol::new(self.db, t))?;
                let use_tree = self.use_tree(path.use_tree()?)?;
                self.alloc_use_tree(UseTreeKind::Path { name, use_tree }, use_tree_ast)
            }
            syntax::UseTree::UseName(path) => {
                let name = path
                    .name()
                    .and_then(|n| n.text(self.source))
                    .map(|t| Symbol::new(self.db, t))?;
                self.alloc_use_tree(UseTreeKind::Name(name), use_tree_ast)
            }
            syntax::UseTree::UseGlobal(_) => self.alloc_use_tree(UseTreeKind::Global, use_tree_ast),
            syntax::UseTree::UseTreeList(path) => {
                let use_trees = path
                    .elements()
                    .filter_map(|tree| self.use_tree(tree))
                    .collect_vec();
                self.alloc_use_tree(
                    UseTreeKind::TreeList(UseTreeList::new(self.db, use_trees)),
                    use_tree_ast,
                )
            }
        })
    }

    fn fn_param_body(&mut self, param: syntax::FnParam) -> Option<FnParamBody<'db>> {
        if param.self_token().is_some() {
            return Some(FnParamBody::new(self.db, FnParamBodyKind::Slf));
        }
        let expr = param.default_value().and_then(|e| self.expr(e));
        let pat = param.pattern().and_then(|p| self.pat(p));
        Some(FnParamBody::new(
            self.db,
            FnParamBodyKind::Pat { pat, expr },
        ))
    }

    fn fn_param_ty(&mut self, param: syntax::FnParam, index: usize) -> Option<FnParamTy<'db>> {
        let attribs = self.compiler_attrib_list(param.attribs());
        if param.self_token().is_some() {
            return Some(FnParamTy::new(self.db, FnParamTyKind::Slf, attribs, index));
        }
        let ty = param.type_expr().and_then(|ty| self.type_expr(ty));
        let pat = param.pattern().and_then(|p| self.pat(p));
        let label = pat.and_then(|p| {
            if let PatKind::Name(name_pat) = p.kind(self.db) {
                Some(name_pat.name)
            } else {
                None
            }
        });
        let has_default_value = param.default_value().is_some();

        Some(FnParamTy::new(
            self.db,
            FnParamTyKind::Pat {
                ty,
                label,
                has_default_value,
            },
            attribs,
            index,
        ))
    }

    fn stmt(&mut self, stmt: syntax::Stmt) -> Option<Stmt<'db>> {
        Some(match stmt {
            syntax::Stmt::LetStmt(let_stmt) => {
                let expr = let_stmt.expr().and_then(|e| self.expr(e))?;
                let pat = let_stmt.pattern().and_then(|p| self.pat(p))?;
                let ty = let_stmt.ty().and_then(|ty| self.type_expr(ty));
                self.alloc_stmt(StmtKind::Let { pat, ty, expr }, stmt)
            }
            syntax::Stmt::ExprStmt(expr_stmt) => {
                let expr = self.expr(expr_stmt.expr()?)?;
                self.alloc_stmt(
                    StmtKind::Expr {
                        expr,
                        semi: expr_stmt.semi_token().map(|_| ()),
                    },
                    stmt,
                )
            }
        })
    }

    fn expr(&mut self, expr: syntax::Expr) -> Option<Expr<'db>> {
        Some(match expr {
            syntax::Expr::AsExpr(as_expr) => {
                let inner_expr = as_expr.expr().and_then(|e| self.expr(e))?;
                let ty = as_expr.type_expr().and_then(|ty| self.type_expr(ty))?;
                self.alloc_expr(
                    ExprKind::As(AsExpr {
                        expr: inner_expr,
                        ty,
                    }),
                    expr,
                )
            }
            syntax::Expr::IsExpr(is_expr) => {
                let pat = is_expr.pat().and_then(|p| self.pat(p))?;
                let inner_expr = is_expr.expr().and_then(|e| self.expr(e))?;
                self.alloc_expr(
                    ExprKind::Is(IsExpr {
                        expr: inner_expr,
                        pat,
                    }),
                    expr,
                )
            }
            syntax::Expr::IsNotExpr(is_not_expr) => {
                let pat = is_not_expr.pat().and_then(|p| self.pat(p))?;
                let inner_expr = is_not_expr.expr().and_then(|e| self.expr(e))?;
                self.alloc_expr(
                    ExprKind::IsNot(IsNotExpr {
                        expr: inner_expr,
                        pat,
                    }),
                    expr,
                )
            }
            syntax::Expr::SelfExpr(_) => self.alloc_expr(ExprKind::SelfExpr, expr),
            syntax::Expr::ClosureExpr(closure_expr) => {
                let body = closure_expr.body().and_then(|e| self.expr(e))?;
                let output = closure_expr
                    .return_type()
                    .and_then(|o| o.ty())
                    .and_then(|ty| self.type_expr(ty));
                let params = closure_expr
                    .params()
                    .map(|p| p.params())
                    .into_iter()
                    .flatten()
                    .filter_map(|p| self.closure_param(p))
                    .collect_vec();
                self.alloc_expr(
                    ExprKind::Closure(ClosureExpr {
                        params: ClosureParams::new(self.db, params),
                        body,
                        output,
                    }),
                    expr,
                )
            }
            syntax::Expr::FieldExpr(field_expr) => {
                let inner_expr = field_expr.expr().and_then(|e| self.expr(e))?;
                let name = field_expr.name().and_then(|n| n.text(self.source))?;
                self.alloc_expr(
                    ExprKind::Field(FieldExpr {
                        name: Symbol::new(self.db, name),
                        expr: inner_expr,
                    }),
                    expr,
                )
            }
            syntax::Expr::MethodExpr(method_expr) => {
                let inner_expr = method_expr.expr().and_then(|e| self.expr(e))?;
                let name = method_expr.name().and_then(|n| n.text(self.source))?;
                let generics = method_expr
                    .generic_args()
                    .map(|args| args.types())
                    .into_iter()
                    .flatten()
                    .map(|ty| self.type_expr(ty))
                    .collect_vec();
                let args = method_expr.args().filter_map(|a| self.arg(a)).collect_vec();
                self.alloc_expr(
                    ExprKind::Method(MethodExpr {
                        expr: inner_expr,
                        name: Symbol::new(self.db, name),
                        generic_args: GenericArgs::new(self.db, generics),
                        args: Args::new(self.db, args),
                    }),
                    expr,
                )
            }
            syntax::Expr::RecordExpr(record_expr) => {
                let path = record_expr.path().and_then(|p| self.path(p))?;
                let fields = record_expr
                    .fields_list()
                    .filter_map(|f| self.record_field(f))
                    .collect_vec();
                self.alloc_expr(
                    ExprKind::Record(RecordExpr {
                        path,
                        fields: RecordFields::new(self.db, fields),
                    }),
                    expr,
                )
            }
            syntax::Expr::UnitExpr(_) => self.alloc_expr(ExprKind::Unit, expr),
            syntax::Expr::PathExpr(path_expr) => {
                let path = path_expr.path().and_then(|p| self.path(p))?;
                self.alloc_expr(ExprKind::Path(PathExpr { path }), expr)
            }
            syntax::Expr::BinaryExpr(binary_expr) => {
                let lhs = binary_expr.lhs().and_then(|e| self.expr(e))?;
                let rhs = binary_expr.rhs().and_then(|e| self.expr(e))?;
                let kind = binary_expr.op_kind()?;
                self.alloc_expr(ExprKind::Binary(BinaryExpr { lhs, rhs, kind }), expr)
            }
            syntax::Expr::UnaryExpr(unary_expr) => {
                let unary = unary_expr.expr().and_then(|e| self.expr(e))?;
                let kind = unary_expr.op_kind()?;
                self.alloc_expr(ExprKind::Unary(UnaryExpr { expr: unary, kind }), expr)
            }
            syntax::Expr::BlockExpr(block_expr) => self.block_expr(block_expr),
            syntax::Expr::IndexExpr(index_expr) => {
                let base = index_expr.base().and_then(|e| self.expr(e))?;
                let index = index_expr.index().and_then(|e| self.expr(e))?;
                self.alloc_expr(ExprKind::Index(IndexExpr { base, index }), expr)
            }
            syntax::Expr::CallExpr(call_expr) => {
                let func = call_expr.func().and_then(|e| self.expr(e))?;
                let args = call_expr.args().filter_map(|a| self.arg(a)).collect_vec();
                self.alloc_expr(
                    ExprKind::Call(CallExpr {
                        func,
                        args: Args::new(self.db, args),
                    }),
                    expr,
                )
            }
            syntax::Expr::ParenExpr(paren_expr) => {
                let inner_expr = paren_expr.expr().and_then(|e| self.expr(e))?;
                self.alloc_expr(ExprKind::Paren(ParenExpr { expr: inner_expr }), expr)
            }
            syntax::Expr::ReturnExpr(return_expr) => {
                let inner_expr = return_expr.expr().and_then(|e| self.expr(e))?;
                self.alloc_expr(ExprKind::Return(ReturnExpr { expr: inner_expr }), expr)
            }
            syntax::Expr::LitExpr(lit_expr) => {
                let kind = lit_expr.kind(self.source)?;
                self.alloc_expr(
                    ExprKind::Lit(LitExpr {
                        kind: LitExprKind::from_lit_kind(self.db, kind),
                    }),
                    expr,
                )
            }
            syntax::Expr::IfExpr(if_expr) => {
                let kind = self.if_expr(if_expr)?;
                self.alloc_expr(ExprKind::If(kind), expr)
            }
            syntax::Expr::TupleExpr(tuple_expr) => {
                let exprs = tuple_expr
                    .exprs()
                    .filter_map(|e| self.expr(e))
                    .collect_vec();
                self.alloc_expr(
                    ExprKind::Tuple(TupleExpr {
                        exprs: ExprList::new(self.db, exprs),
                    }),
                    expr,
                )
            }
            syntax::Expr::InterpolatedStringExpr(interpolated_expr) => {
                let interpolated_string = self.interpolated_string(interpolated_expr);
                self.alloc_expr(ExprKind::InterpolatedString(interpolated_string), expr)
            }
        })
    }

    fn interpolated_string(
        &mut self,
        expr: syntax::InterpolatedStringExpr,
    ) -> InterpolatedStringExpr<'db> {
        InterpolatedStringExpr {
            parts: InterpolatedStringPartList::new(
                self.db,
                expr.parts()
                    .filter_map(|p| self.interpolated_string_part(p))
                    .collect_vec(),
            ),
        }
    }

    fn interpolated_string_part(
        &mut self,
        part: syntax::InterpolatedStringPart,
    ) -> Option<InterpolatedStringPart<'db>> {
        Some(match part {
            syntax::InterpolatedStringPart::String(string) => {
                InterpolatedStringPart::String(Symbol::new(self.db, string.text(self.source)))
            }
            syntax::InterpolatedStringPart::Expr(expr) => {
                InterpolatedStringPart::Expr(self.expr(expr)?)
            }
        })
    }

    fn if_expr(&mut self, expr: syntax::IfExpr) -> Option<IfExpr<'db>> {
        let cond = expr.if_condition().and_then(|e| self.expr(e))?;
        let if_branch = expr.if_branch().and_then(|b| self.expr(b))?;
        let else_branch =
            expr.else_token()
                .and_then(|_| match (expr.else_branch(), expr.else_if_expr()) {
                    (Some(else_branch), None) => self.expr(else_branch).map(ElseBranch::Block),
                    (None, Some(else_if_expr)) => self.if_expr(else_if_expr).map(ElseBranch::If),
                    _ => None,
                });
        Some(IfExpr::new(self.db, cond, if_branch, else_branch))
    }

    fn record_field(&mut self, field: syntax::RecordField) -> Option<RecordField<'db>> {
        let name = field.name().and_then(|n| n.text(self.source))?;
        let expr = field.expr().and_then(|e| self.expr(e))?;
        Some(RecordField::new(self.db, Symbol::new(self.db, name), expr))
    }

    fn arg(&mut self, arg: syntax::Arg) -> Option<Arg<'db>> {
        let value = arg.value().and_then(|e| self.expr(e))?;
        Some(
            if let Some(label) = arg.label().and_then(|n| n.text(self.source)) {
                Arg::new(
                    self.db,
                    ArgKind::Labeled {
                        label: Symbol::new(self.db, label),
                        value,
                    },
                )
            } else {
                Arg::new(self.db, ArgKind::NonLabeled { value })
            },
        )
    }

    fn block_expr(&mut self, block: syntax::BlockExpr) -> Expr<'db> {
        let stmts = block.stmts().filter_map(|s| self.stmt(s)).collect_vec();
        self.alloc_expr(
            ExprKind::Block(BlockExpr {
                stmts: StmtList::new(self.db, stmts),
            }),
            syntax::Expr::BlockExpr(block),
        )
    }

    fn closure_param(&mut self, param: syntax::ClosureParam) -> Option<ClosureParam<'db>> {
        let pat = param.pattern().and_then(|p| self.pat(p))?;
        let ty = param.ty().and_then(|ty| self.type_expr(ty));
        Some(ClosureParam::new(self.db, pat, ty))
    }

    fn pat(&mut self, pat: syntax::Pattern) -> Option<Pat<'db>> {
        Some(match pat {
            syntax::Pattern::NamePattern(name_pattern) => {
                let name = name_pattern
                    .name()
                    .and_then(|n| n.text(self.source))
                    .map(|name| Symbol::new(self.db, name))?;
                let is_mut = name_pattern.mut_token().is_some();
                self.alloc_pat(PatKind::Name(NamePat { name, is_mut }), pat)
            }
            syntax::Pattern::PathPattern(path_pattern) => {
                let path = path_pattern.path().and_then(|p| self.path(p))?;
                self.alloc_pat(PatKind::Path(path), pat)
            }
            syntax::Pattern::WildcardPattern(_) => self.alloc_pat(PatKind::Wildcard, pat),
            syntax::Pattern::ParenPattern(paren_pattern) => {
                let paren = paren_pattern.pattern().and_then(|p| self.pat(p))?;
                self.alloc_pat(PatKind::Paren(paren), pat)
            }
            syntax::Pattern::TuplePattern(tuple_pattern) => {
                let patterns = tuple_pattern
                    .patterns()
                    .filter_map(|ty| self.pat(ty))
                    .collect_vec();
                self.alloc_pat(PatKind::Tuple(PatList::new(self.db, patterns)), pat)
            }
        })
    }
    fn generics(&mut self, generics: syntax::Generics) -> Option<Generics<'db>> {
        Some(Generics::new(
            self.db,
            generics
                .params()
                .filter_map(|p| self.generic_param(p))
                .collect_vec(),
        ))
    }

    fn generic_param(&mut self, param: syntax::TypeParam) -> Option<GenericParam<'db>> {
        Some(GenericParam::new(
            self.db,
            Symbol::new(self.db, param.name().and_then(|n| n.text(self.source))?),
            param
                .bounds()
                .filter_map(|b| self.type_expr(b))
                .collect_vec(),
        ))
    }

    fn item_type_expr(
        &mut self,
        item_type_expr: syntax::ItemTypeExpr,
    ) -> Option<ItemTypeExpr<'db>> {
        Some(match item_type_expr {
            syntax::ItemTypeExpr::StructItem(struct_item) => {
                let item_id = self.file.ast_id_map(self.db).ast_id(struct_item.id())?;
                let item = self.file.item_tree(self.db).item_by_id(item_id)?;
                self.alloc_item_type_expr(ItemTypeExprKind::Struct(StructId(item)), item_type_expr)
            }
            syntax::ItemTypeExpr::EnumItem(enum_item) => {
                let item_id = self.file.ast_id_map(self.db).ast_id(enum_item.id())?;
                let item = self.file.item_tree(self.db).item_by_id(item_id)?;
                self.alloc_item_type_expr(ItemTypeExprKind::Enum(EnumId(item)), item_type_expr)
            }
            syntax::ItemTypeExpr::ClassItem(class_item) => {
                let item_id = self.file.ast_id_map(self.db).ast_id(class_item.id())?;
                let item = self.file.item_tree(self.db).item_by_id(item_id)?;
                self.alloc_item_type_expr(ItemTypeExprKind::Class(ClassId(item)), item_type_expr)
            }
            syntax::ItemTypeExpr::TypeExpr(type_expr) => {
                let ty = self.type_expr(type_expr)?;
                self.alloc_item_type_expr(
                    ItemTypeExprKind::TypeExpr(ty),
                    syntax::ItemTypeExpr::TypeExpr(type_expr),
                )
            }
        })
    }

    fn type_expr(&mut self, type_expr: syntax::TypeExpr) -> Option<TypeExpr<'db>> {
        Some(match type_expr {
            syntax::TypeExpr::ParenType(paren_type) => {
                let ty = paren_type.type_expr().and_then(|ty| self.type_expr(ty))?;
                self.alloc_type_expr(TypeExprKind::Paren(ty), type_expr)
            }
            syntax::TypeExpr::PathType(path_type) => {
                let path = self.path(path_type.path()?)?;
                self.alloc_type_expr(TypeExprKind::Path(path), type_expr)
            }
            syntax::TypeExpr::NilableType(nilable_type) => {
                let ty = nilable_type
                    .ty()
                    .and_then(|nilable| self.type_expr(nilable))?;
                self.alloc_type_expr(TypeExprKind::Nilable(ty), type_expr)
            }
            syntax::TypeExpr::FnType(fn_type) => {
                let output = fn_type
                    .output()
                    .and_then(|o| o.ty().and_then(|ty| self.type_expr(ty)));
                let params = fn_type
                    .param_list()
                    .map(|p| p.params())
                    .into_iter()
                    .flatten()
                    .map(|p| self.fn_type_param(p))
                    .collect_vec();
                self.alloc_type_expr(
                    TypeExprKind::Fn {
                        params: FnTypeParamList::new(self.db, params),
                        output,
                    },
                    type_expr,
                )
            }
            syntax::TypeExpr::UnitType(_) => self.alloc_type_expr(TypeExprKind::Unit, type_expr),
            syntax::TypeExpr::SelfType(_) => self.alloc_type_expr(TypeExprKind::SelfTy, type_expr),
            syntax::TypeExpr::TupleType(tuple_type) => {
                let types = tuple_type
                    .types()
                    .filter_map(|ty| self.type_expr(ty))
                    .collect_vec();
                self.alloc_type_expr(
                    TypeExprKind::Tuple(TypeExprList::new(self.db, types)),
                    type_expr,
                )
            }
        })
    }

    fn fn_type_param(&mut self, param: syntax::FnTypeParam) -> FnTypeParam<'db> {
        let name = param
            .name()
            .and_then(|n| n.text(self.source))
            .map(|n| Symbol::new(self.db, n));
        FnTypeParam::new(self.db, name, param.ty().and_then(|ty| self.type_expr(ty)))
    }

    fn path(&mut self, path: syntax::Path) -> Option<Path<'db>> {
        let segments = path
            .segments()
            .filter_map(|s| self.path_segment(s))
            .collect_vec();
        if segments.is_empty() {
            return None;
        }
        Some(Path::new(self.db, segments))
    }

    fn path_segment(&mut self, path_segment: syntax::PathSegment) -> Option<PathSegment<'db>> {
        Some(PathSegment::new(
            self.db,
            match path_segment.ident(self.source)? {
                common::PathSegmentIdent::Root => PathSegmentKind::Root,
                common::PathSegmentIdent::Super => PathSegmentKind::Super,
                common::PathSegmentIdent::Slf => PathSegmentKind::Slf,
                common::PathSegmentIdent::Symbol(s) => {
                    PathSegmentKind::Symbol(Symbol::new(self.db, s))
                }
            },
            GenericArgs::new(
                self.db,
                path_segment
                    .generic_args()
                    .map(|args| args.types())
                    .into_iter()
                    .flatten()
                    .map(|ty| self.type_expr(ty))
                    .collect_vec(),
            ),
        ))
    }

    fn name(&self, name: Option<syntax::Name>) -> Option<Symbol> {
        Some(Symbol::new(self.db, name?.ident()?.text(self.source)))
    }

    fn alloc_use_tree(
        &mut self,
        use_tree: UseTreeKind<'db>,
        use_tree_ast: syntax::UseTree,
    ) -> UseTree<'db> {
        let use_tree = UseTree::new(self.db, self.map_source.unwrap(), use_tree);
        self.map_ctx.insert_use_tree(use_tree, use_tree_ast);
        use_tree
    }

    fn alloc_item_type_expr(
        &mut self,
        type_expr: ItemTypeExprKind<'db>,
        type_expr_ast: syntax::ItemTypeExpr,
    ) -> ItemTypeExpr<'db> {
        let type_expr = ItemTypeExpr::new(self.db, type_expr);
        self.map_ctx.insert_item_type_expr(type_expr, type_expr_ast);
        type_expr
    }

    fn alloc_type_expr(
        &mut self,
        type_expr: TypeExprKind<'db>,
        type_expr_ast: syntax::TypeExpr,
    ) -> TypeExpr<'db> {
        let type_expr = TypeExpr::new(self.db, self.map_source.unwrap(), type_expr);
        self.map_ctx.insert_type_expr(type_expr, type_expr_ast);
        type_expr
    }

    fn alloc_pat(&mut self, pat: PatKind<'db>, pat_ast: syntax::Pattern) -> Pat<'db> {
        let pat = Pat::new(self.db, self.map_source.unwrap(), pat);
        self.map_ctx.insert_pat(pat, pat_ast);
        pat
    }

    fn alloc_expr(&mut self, expr: ExprKind<'db>, expr_ast: syntax::Expr) -> Expr<'db> {
        let expr = Expr::new(self.db, self.map_source.unwrap(), expr);
        self.map_ctx.insert_expr(expr, expr_ast);
        expr
    }

    fn alloc_stmt(&mut self, kind: StmtKind<'db>, ast: syntax::Stmt) -> Stmt<'db> {
        let stmt = Stmt::new(self.db, self.map_source.unwrap(), kind);
        self.map_ctx.insert_stmt(stmt, ast);
        stmt
    }
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct FunctionBody<'db> {
    pub map: BodyMap<'db>,
    pub expr: Option<Expr<'db>>,
    pub params: FnParamBodyList<'db>,
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct FieldBody<'db> {
    pub map: BodyMap<'db>,
    pub body: Expr<'db>,
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct ModuleContents<'db> {
    pub visibility: Visibility,
    pub attribs: CompilerAttribList<'db>,
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct FunctionContents<'db> {
    pub map: BodyMap<'db>,
    pub attribs: CompilerAttribList<'db>,
    pub name: Option<Symbol>,
    pub generics: Generics<'db>,
    pub output: Option<TypeExpr<'db>>,
    pub params: FnParamTyList<'db>,
    pub visibility: Visibility,

    pub expected_args_amount: std::range::Range<usize>,
    pub params_by_name: HashMap<Symbol, FnParamTy<'db>>,
}

// pub struct BuiltinContents<'db> {
//
// }

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct StructContents<'db> {
    pub map: BodyMap<'db>,
    pub attribs: CompilerAttribList<'db>,
    pub name: Option<Symbol>,
    pub members: Vec<Arc<MemberContents<'db>>>,
    pub visibility: Visibility,
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct ClassContents<'db> {
    pub map: BodyMap<'db>,
    pub attribs: CompilerAttribList<'db>,
    pub name: Option<Symbol>,
    pub members: Vec<Arc<MemberContents<'db>>>,
    pub visibility: Visibility,
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct TraitContents<'db> {
    pub map: BodyMap<'db>,
    pub attribs: CompilerAttribList<'db>,
    pub name: Option<Symbol>,
    pub members: Vec<Arc<MemberContents<'db>>>,
    pub visibility: Visibility,
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct EnumContents<'db> {
    pub map: BodyMap<'db>,
    pub attribs: CompilerAttribList<'db>,
    pub name: Option<Symbol>,
    pub members: Vec<Arc<MemberContents<'db>>>,
    pub visibility: Visibility,
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct ImplContents<'db> {
    pub map: BodyMap<'db>,
    pub generics: Generics<'db>,
    pub impl_types: ImplTypes<'db>,
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct MemberContents<'db> {
    pub member: Member<'db>,
    pub attribs: CompilerAttribList<'db>,
    pub data: MemberData<'db>,
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub enum MemberData<'db> {
    Field {
        visibility: Visibility,
        ty: Option<ItemTypeExpr<'db>>,
        name: Option<Symbol>,
    },
    Variant {
        ty: Option<ItemTypeExpr<'db>>,
        name: Option<Symbol>,
    },
    FnItem(FunctionId<'db>),
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
pub enum ImplTypes<'db> {
    Inherent(TypeExpr<'db>),
    Trait {
        trait_ty: TypeExpr<'db>,
        impl_ty: TypeExpr<'db>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, salsa::SalsaValue)]
pub struct UseContents<'db> {
    pub map: BodyMap<'db>,
    pub root: Option<UseTree<'db>>,
    pub visibility: Visibility,
}

#[salsa::tracked(debug)]
pub struct FnParamTyList<'db> {
    #[returns(deref)]
    pub params: Vec<FnParamTy<'db>>,
}

#[salsa::tracked(debug)]
pub struct FnParamTy<'db> {
    #[returns(copy)]
    pub kind: FnParamTyKind<'db>,
    #[returns(copy)]
    pub attribs: CompilerAttribList<'db>,
    #[returns(copy)]
    pub index: usize,
}

impl<'db> FnParamTy<'db> {
    pub fn label(self, db: &'db dyn salsa::Database) -> Option<Symbol> {
        let pat_label = if let FnParamTyKind::Pat { label, .. } = self.kind(db) {
            label
        } else {
            None
        };
        let attrib_label = self.attribs(db).find(db, "label").map(|a| a.name(db));
        attrib_label.or(pat_label)
    }

    pub fn is_required(self, db: &'db dyn salsa::Database) -> bool {
        match self.kind(db) {
            FnParamTyKind::Slf => true,
            FnParamTyKind::Pat {
                ty,
                has_default_value,
                ..
            } => {
                !(has_default_value
                    || ty
                        .map(|ty| matches!(ty.kind(db), TypeExprKind::Nilable(_)))
                        .unwrap_or(false))
            }
        }
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
pub enum FnParamTyKind<'db> {
    Slf,
    Pat {
        ty: Option<TypeExpr<'db>>,
        label: Option<Symbol>,
        has_default_value: bool,
    },
}

#[salsa::tracked(debug)]
pub struct FnParamBodyList<'db> {
    #[returns(deref)]
    pub params: Vec<FnParamBody<'db>>,
}

#[salsa::tracked(debug)]
pub struct FnParamBody<'db> {
    #[returns(copy)]
    pub kind: FnParamBodyKind<'db>,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
pub enum FnParamBodyKind<'db> {
    Slf,
    Pat {
        pat: Option<Pat<'db>>,
        expr: Option<Expr<'db>>,
    },
}

impl<'db> FunctionId<'db> {
    pub fn contents(&self, db: &'db dyn salsa::Database) -> &'db FunctionContents<'db> {
        self.0.fn_contents(db)
    }

    pub fn body(&self, db: &'db dyn salsa::Database) -> &FunctionBody<'db> {
        self.0.fn_body(db)
    }

    pub fn member_contents(&self, db: &'db dyn salsa::Database) -> Arc<MemberContents<'db>> {
        self.0.member_contents(db)
    }

    pub fn params_by_name(
        self,
        db: &'db dyn salsa::Database,
    ) -> &'db HashMap<Symbol, FnParamTy<'db>> {
        &self.contents(db).params_by_name
    }

    pub fn expected_args_amount(self, db: &'db dyn salsa::Database) -> std::range::Range<usize> {
        self.contents(db).expected_args_amount
    }

    pub fn builtin_attrib(&self, db: &'db dyn salsa::Database) -> Option<CompilerAttrib<'db>> {
        self.contents(db).attribs.find(db, "builtin")
    }

    pub fn builtin_contents(&self, db: &'db dyn salsa::Database) -> Option<&BuiltinContents> {
        self.0.fn_builtin_contents(db).as_ref()
    }
}

impl<'db> FieldId<'db> {
    pub fn body(&self, db: &'db dyn salsa::Database) -> &FieldBody<'db> {
        self.0.field_body(db)
    }

    pub fn contents(&self, db: &'db dyn salsa::Database) -> Arc<MemberContents<'db>> {
        self.0.member_contents(db)
    }
}

impl<'db> VariantId<'db> {
    pub fn contents(&self, db: &'db dyn salsa::Database) -> Arc<MemberContents<'db>> {
        self.0.member_contents(db)
    }
}

impl<'db> Member<'db> {
    pub fn contents(&self, db: &'db dyn salsa::Database) -> Arc<MemberContents<'db>> {
        match self {
            Member::Field(member) => member.contents(db),
            Member::Variant(member) => member.contents(db),
            Member::Function(member) => member.member_contents(db),
        }
    }
}

impl<'db> StructId<'db> {
    pub fn contents(&self, db: &'db dyn salsa::Database) -> &'db StructContents<'db> {
        self.0.struct_contents(db)
    }

    pub fn is_builtin(&self, db: &'db dyn salsa::Database) -> bool {
        let contents = self.contents(db);
        contents.attribs.find(db, "builtin").is_some()
    }
}

impl<'db> ClassId<'db> {
    pub fn contents(&self, db: &'db dyn salsa::Database) -> &'db ClassContents<'db> {
        self.0.class_contents(db)
    }
}

impl<'db> EnumId<'db> {
    pub fn contents(&self, db: &'db dyn salsa::Database) -> &'db EnumContents<'db> {
        self.0.enum_contents(db)
    }
}

impl<'db> TraitId<'db> {
    pub fn contents(&self, db: &'db dyn salsa::Database) -> &'db TraitContents<'db> {
        self.0.trait_contents(db)
    }
}

impl<'db> UseId<'db> {
    pub fn contents(&self, db: &'db dyn salsa::Database) -> &'db UseContents<'db> {
        self.0.use_contents(db)
    }
}

impl<'db> ImplId<'db> {
    pub fn contents(&self, db: &'db dyn salsa::Database) -> &'db ImplContents<'db> {
        self.0.impl_contents(db)
    }
}

impl<'db> ModuleId<'db> {
    pub fn contents(&self, db: &'db dyn salsa::Database) -> &'db ModuleContents<'db> {
        self.0.module_contents(db)
    }
}

fn body_ctx<'db>(db: &'db dyn salsa::Database, file: input::File) -> BodyCtx<'db> {
    let source = file.contents(db);
    BodyCtx::new(db, source, file)
}

#[salsa::tracked]
impl<'db> ErasedItem<'db> {
    #[salsa::tracked(returns(ref))]
    fn fn_contents(self, db: &'db dyn salsa::Database) -> FunctionContents<'db> {
        let ctx = body_ctx(db, self.file(db));
        ctx.fn_contents(FunctionId(self)).unwrap()
    }

    #[salsa::tracked(returns(ref))]
    fn fn_body(self, db: &'db dyn salsa::Database) -> FunctionBody<'db> {
        let ctx = body_ctx(db, self.file(db));
        ctx.fn_body(FunctionId(self)).unwrap()
    }

    #[salsa::tracked(returns(ref))]
    fn struct_contents(self, db: &'db dyn salsa::Database) -> StructContents<'db> {
        let ctx = body_ctx(db, self.file(db));
        ctx.struct_contents(StructId(self)).unwrap()
    }

    #[salsa::tracked(returns(ref))]
    fn enum_contents(self, db: &'db dyn salsa::Database) -> EnumContents<'db> {
        let ctx = body_ctx(db, self.file(db));
        ctx.enum_contents(EnumId(self)).unwrap()
    }

    #[salsa::tracked(returns(ref))]
    fn trait_contents(self, db: &'db dyn salsa::Database) -> TraitContents<'db> {
        let ctx = body_ctx(db, self.file(db));
        ctx.trait_contents(TraitId(self)).unwrap()
    }

    #[salsa::tracked(returns(ref))]
    fn class_contents(self, db: &'db dyn salsa::Database) -> ClassContents<'db> {
        let ctx = body_ctx(db, self.file(db));
        ctx.class_contents(ClassId(self)).unwrap()
    }

    #[salsa::tracked(returns(ref))]
    fn use_contents(self, db: &'db dyn salsa::Database) -> UseContents<'db> {
        let ctx = body_ctx(db, self.file(db));
        ctx.use_contents(UseId(self)).unwrap()
    }

    #[salsa::tracked(returns(ref))]
    fn impl_contents(self, db: &'db dyn salsa::Database) -> ImplContents<'db> {
        let ctx = body_ctx(db, self.file(db));
        ctx.impl_contents(ImplId(self)).unwrap()
    }

    #[salsa::tracked(returns(ref))]
    fn module_contents(self, db: &'db dyn salsa::Database) -> ModuleContents<'db> {
        let ctx = body_ctx(db, self.file(db));
        ctx.module_contents(ModuleId(self)).unwrap()
    }

    #[salsa::tracked(returns(ref))]
    fn field_body(self, db: &'db dyn salsa::Database) -> FieldBody<'db> {
        let ctx = body_ctx(db, self.file(db));
        ctx.field_body(FieldId(self)).unwrap()
    }

    fn member_contents(&self, db: &'db dyn salsa::Database) -> Arc<MemberContents<'db>> {
        match self.container(db) {
            ItemContainer::Class(item) => item
                .contents(db)
                .members
                .iter()
                .find(|m| m.member.erased().id(db) == self.id(db))
                .cloned(),
            ItemContainer::Enum(item) => item
                .contents(db)
                .members
                .iter()
                .find(|m| m.member.erased().id(db) == self.id(db))
                .cloned(),
            ItemContainer::Struct(item) => item
                .contents(db)
                .members
                .iter()
                .find(|m| m.member.erased().id(db) == self.id(db))
                .cloned(),
            ItemContainer::Trait(item) => item
                .contents(db)
                .members
                .iter()
                .find(|m| m.member.erased().id(db) == self.id(db))
                .cloned(),
            ItemContainer::Module(_) => unreachable!(),
            ItemContainer::Impl(_) => unreachable!(),
        }
        .unwrap()
    }

    #[salsa::tracked(returns(ref))]
    fn fn_builtin_contents(self, db: &'db dyn salsa::Database) -> Option<BuiltinContents> {
        let substitution = FunctionId(self)
            .builtin_attrib(db)?
            .items(db)
            .iter()
            .next()
            .and_then(|i| i.lhs(db))
            .and_then(|e| {
                if let ExprKind::InterpolatedString(string) = e.kind(db) {
                    Some(string)
                } else {
                    None
                }
            })?;

        Some(BuiltinContents {
            binding: BuiltinBinding::new(db, substitution),
        })
    }
}

pub use builtin::*;

mod builtin {
    use super::*;

    #[derive(salsa::SalsaValue, PartialEq, Clone, Debug)]
    pub struct BuiltinBinding {
        strings: Vec<Symbol>,
    }

    impl BuiltinBinding {
        pub(super) fn new<'db>(
            db: &'db dyn salsa::Database,
            string: InterpolatedStringExpr<'db>,
        ) -> Self {
            Self {
                strings: string
                    .parts
                    .parts(db)
                    .iter()
                    .filter_map(|p| match p {
                        InterpolatedStringPart::String(symbol) => Some(*symbol),
                        InterpolatedStringPart::Expr(_) => None,
                    })
                    .collect_vec(),
            }
        }

        pub fn replace(&self, db: &dyn salsa::Database, substitutions: &[&str]) -> String {
            self.strings
                .iter()
                .map(|s| s.value(db))
                .interleave(substitutions.iter().copied())
                .join("")
        }
    }

    #[derive(salsa::SalsaValue, PartialEq, Clone, Debug)]
    pub struct BuiltinContents {
        pub binding: BuiltinBinding,
    }
}

#[cfg(test)]
mod test {
    use crate::{hir::Item, test_helper};

    fn func_substituition(source: &str, subs: &[&str]) -> String {
        let mut test_db = test_helper::test_db();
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

        func.builtin_contents(&test_db.db)
            .unwrap()
            .binding
            .replace(&test_db.db, subs)
    }

    #[test]
    fn builtin_contents() {
        insta::assert_snapshot!(
            func_substituition(
                r#"
            @builtin($"{} + {}")
            fn add();
            "#,
                &["a", "b"]
            ),
            "a + b"
        )
    }
}
