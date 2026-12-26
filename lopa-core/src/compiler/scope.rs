use std::collections::HashMap;

use la_arena::{Arena, Idx};

use crate::hir::{self, Expr, Pat, Symbol};

pub struct ExprScopesCtx<'db> {
    scopes: ExprScopes<'db>,
    block_scopes: Vec<ScopeId<'db>>,
    pattern_scope: Option<ScopeId<'db>>,
    db: &'db dyn salsa::Database,
}

impl<'db> ExprScopesCtx<'db> {
    fn new(db: &'db dyn salsa::Database) -> Self {
        let mut scopes = Self {
            scopes: Default::default(),
            db,
            block_scopes: Default::default(),
            pattern_scope: Default::default(),
        };
        scopes.root_scope();
        scopes
    }

    fn finish(self) -> ExprScopes<'db> {
        self.scopes
    }

    fn traverse_params(&mut self, params: hir::FnParamBodyList<'db>) {
        for param in params.params(self.db) {
            match param.kind(self.db) {
                hir::FnParamBodyKind::Pat { pat, .. } => {
                    if let Some(pat) = pat {
                        self.traverse_pat(pat);
                    }
                }
                hir::FnParamBodyKind::Slf => {}
            }
        }
    }

    fn traverse(mut self, expr: hir::Expr<'db>) -> ExprScopes<'db> {
        if let hir::ExprKind::Block(hir::BlockExpr { stmts }) = expr.kind(self.db) {
            self.traverse_block(stmts);
            self.finish()
        } else {
            panic!("expected block expression");
        }
    }

    fn traverse_expr(&mut self, expr: hir::Expr<'db>) {
        self.scopes.scope_by_expr.insert(expr, self.pattern_scope());
        match expr.kind(self.db) {
            hir::ExprKind::Unit
            | hir::ExprKind::Lit(_)
            | hir::ExprKind::Path(_)
            | hir::ExprKind::SelfExpr => {}
            hir::ExprKind::As(hir::AsExpr { expr, .. }) => {
                self.traverse_expr(expr);
            }
            hir::ExprKind::Is(hir::IsExpr { expr, pat }) => {
                self.traverse_expr(expr);
                self.traverse_pat(pat);
            }
            hir::ExprKind::IsNot(hir::IsNotExpr { expr, pat }) => {
                self.traverse_expr(expr);
                self.traverse_pat(pat);
            }
            hir::ExprKind::Closure(hir::ClosureExpr { params, body, .. }) => {
                self.with_block_scope(|this| {
                    for param in params.params(this.db).iter() {
                        this.traverse_pat(param.pat(this.db));
                    }
                    this.traverse_expr(body);
                });
            }
            hir::ExprKind::Field(hir::FieldExpr { expr, .. }) => {
                self.traverse_expr(expr);
            }
            hir::ExprKind::Method(hir::MethodExpr { expr, args, .. }) => {
                self.traverse_expr(expr);
                for arg in args.args(self.db).iter() {
                    self.traverse_expr(arg.kind(self.db).value());
                }
            }
            hir::ExprKind::Record(hir::RecordExpr { fields, .. }) => {
                for field in fields.fields(self.db).iter() {
                    self.traverse_expr(field.expr(self.db));
                }
            }
            hir::ExprKind::Binary(hir::BinaryExpr { lhs, rhs, .. }) => {
                self.traverse_expr(lhs);
                self.traverse_expr(rhs);
            }
            hir::ExprKind::Unary(hir::UnaryExpr { expr, .. }) => {
                self.traverse_expr(expr);
            }
            hir::ExprKind::Index(hir::IndexExpr { base, index }) => {
                self.traverse_expr(base);
                self.traverse_expr(index);
            }
            hir::ExprKind::Call(hir::CallExpr { func, args }) => {
                self.traverse_expr(func);
                for arg in args.args(self.db).iter() {
                    self.traverse_expr(arg.kind(self.db).value());
                }
            }
            hir::ExprKind::Block(hir::BlockExpr { stmts }) => {
                self.with_block_scope(|this| {
                    this.traverse_block(stmts);
                });
            }
            hir::ExprKind::Paren(hir::ParenExpr { expr }) => {
                self.traverse_expr(expr);
            }
            hir::ExprKind::Return(hir::ReturnExpr { expr }) => {
                self.traverse_expr(expr);
            }
            hir::ExprKind::If(if_expr) => {
                self.traverse_if_expr(if_expr);
            }
            hir::ExprKind::Loop(hir::LoopExpr { block }) => {
                self.traverse_expr(block);
            }
            hir::ExprKind::While(hir::WhileExpr { cond, block }) => {
                self.traverse_expr(cond);
                self.traverse_expr(block);
            }
            hir::ExprKind::For(hir::ForExpr {
                loop_expr,
                iterable,
                block,
            }) => {
                self.traverse_expr(loop_expr);
                self.traverse_expr(iterable);
                self.traverse_expr(block);
            }
            hir::ExprKind::Tuple(hir::TupleExpr { exprs }) => {
                for expr in exprs.exprs(self.db).iter() {
                    self.traverse_expr(*expr);
                }
            }
        }
    }

    fn traverse_block(&mut self, stmts: hir::StmtList<'db>) {
        for stmt in stmts.stmts(self.db).iter() {
            self.traverse_stmt(*stmt);
        }
    }

    fn traverse_if_expr(&mut self, expr: hir::IfExpr<'db>) {
        self.traverse_expr(expr.cond(self.db));
        self.traverse_expr(expr.if_branch(self.db));
        if let Some(else_branch) = expr.else_branch(self.db) {
            match else_branch {
                hir::ElseBranch::Block(expr) => self.traverse_expr(expr),
                hir::ElseBranch::If(if_expr) => self.traverse_if_expr(if_expr),
            }
        }
    }

    fn traverse_stmt(&mut self, stmt: hir::Stmt<'db>) {
        match stmt.kind(self.db) {
            hir::StmtKind::Let { pat, expr, .. } => {
                self.traverse_expr(expr);
                self.push_pattern_scope();
                self.traverse_pat(pat);
            }
            hir::StmtKind::Expr { expr, .. } => {
                self.traverse_expr(expr);
            }
        }
    }

    fn traverse_pat(&mut self, pat: hir::Pat<'db>) {
        match pat.kind(self.db) {
            hir::PatKind::Name(name_pat) => {
                let scope = self.pattern_scope();
                self.scopes.scopes[scope].entries.push(ScopeEntry {
                    name: name_pat.name,
                    pat,
                });
            }
            hir::PatKind::Wildcard => {}
            hir::PatKind::Path(_) => {}
            hir::PatKind::Paren(pat) => self.traverse_pat(pat),
            hir::PatKind::Tuple(pat_list) => {
                for pat in pat_list.patterns(self.db).iter() {
                    self.traverse_pat(*pat);
                }
            }
        }
    }

    fn root_scope(&mut self) -> ScopeId<'db> {
        if !self.scopes.scopes.is_empty() {
            self.scopes.scopes.iter().next().unwrap().0
        } else {
            let scope = self.scopes.scopes.alloc(ScopeData {
                parent: None,
                entries: vec![],
            });
            self.push_block_scope(scope);
            scope
        }
    }

    fn push_pattern_scope(&mut self) {
        self.pattern_scope = Some(self.new_scope(self.pattern_scope()));
    }

    fn pattern_scope(&self) -> ScopeId<'db> {
        self.pattern_scope.unwrap()
    }

    fn with_block_scope(&mut self, f: impl FnOnce(&mut Self)) {
        let scope = self.new_scope(self.block_scope());
        self.push_block_scope(scope);
        f(self);
        self.pop_block_scope();
    }

    fn push_block_scope(&mut self, scope: ScopeId<'db>) -> ScopeId<'db> {
        self.block_scopes.push(scope);
        self.pattern_scope = Some(self.block_scope());
        scope
    }

    fn pop_block_scope(&mut self) {
        self.block_scopes.pop();
        self.pattern_scope = Some(self.block_scope());
    }

    fn block_scope(&self) -> ScopeId<'db> {
        *self.block_scopes.last().unwrap()
    }

    fn new_scope(&mut self, parent: ScopeId<'db>) -> ScopeId<'db> {
        self.scopes.scopes.alloc(ScopeData::from_parent(parent))
    }
}

impl<'db> hir::FunctionId<'db> {
    pub fn expr_scopes(self, db: &'db dyn salsa::Database) -> &'db ExprScopes<'db> {
        self.0.fn_expr_scopes(db)
    }
}

#[salsa::tracked]
impl<'db> hir::ErasedItem<'db> {
    #[salsa::tracked(returns(ref))]
    fn fn_expr_scopes(self, db: &'db dyn salsa::Database) -> ExprScopes<'db> {
        let mut ctx = ExprScopesCtx::new(db);
        let id = hir::FunctionId(self);
        let body = id.body(db);

        ctx.traverse_params(body.params);
        if let Some(expr) = body.expr {
            ctx.traverse(expr)
        } else {
            ctx.finish()
        }
    }
}

#[derive(Debug, PartialEq, Eq, Default, salsa::SalsaValue, Clone)]
pub struct ExprScopes<'db> {
    scopes: Arena<ScopeData<'db>>,
    scope_by_expr: HashMap<Expr<'db>, ScopeId<'db>>,
}

impl<'db> ExprScopes<'db> {
    pub fn entries(&self, scope: ScopeId<'db>) -> &[ScopeEntry<'db>] {
        &self.scopes[scope].entries
    }

    fn root_scope(&self) -> ScopeId<'db> {
        self.scopes.iter().next().unwrap().0
    }

    pub fn scope_for_expr(&self, expr: Expr<'db>) -> Option<ScopeId<'db>> {
        self.scope_by_expr.get(&expr).copied()
    }

    pub fn scope_chain(&self, scope: Option<ScopeId<'db>>) -> impl Iterator<Item = ScopeId<'db>> {
        std::iter::successors(scope, move |&scope| self.scopes[scope].parent)
    }

    pub fn resolve_name_in_scope(
        &self,
        scope: ScopeId<'db>,
        name: Symbol,
    ) -> Option<&ScopeEntry<'db>> {
        self.scope_chain(Some(scope))
            .find_map(|scope| self.entries(scope).iter().rev().find(|it| it.name == name))
    }

    pub fn resolve_name(&self, expr: Expr<'db>, name: Symbol) -> Option<&ScopeEntry<'db>> {
        let scope = self.scope_for_expr(expr)?;
        self.resolve_name_in_scope(scope, name)
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, salsa::SalsaValue)]
pub struct ScopeEntry<'db> {
    name: Symbol,
    pat: Pat<'db>,
}

impl<'db> ScopeEntry<'db> {
    pub fn name(&self) -> Symbol {
        self.name
    }

    pub fn pat(&self) -> Pat<'db> {
        self.pat
    }
}

pub type ScopeId<'db> = Idx<ScopeData<'db>>;

#[derive(Debug, PartialEq, Eq, salsa::SalsaValue, Clone)]
pub struct ScopeData<'db> {
    parent: Option<ScopeId<'db>>,
    entries: Vec<ScopeEntry<'db>>,
}

impl<'db> ScopeData<'db> {
    fn from_parent(parent: ScopeId<'db>) -> Self {
        Self {
            parent: Some(parent),
            entries: Default::default(),
        }
    }
}

#[cfg(test)]
mod test {
    use itertools::Itertools;

    use crate::{hir::Item, test_helper::test_db};

    use super::*;

    fn stringify_scopes<'db>(db: &'db dyn salsa::Database, scopes: &'db ExprScopes<'db>) -> String {
        struct PrintCtx<'db> {
            db: &'db dyn salsa::Database,
            scopes: &'db ExprScopes<'db>,
            output: String,
            depth: u32,
        }
        impl<'db> PrintCtx<'db> {
            fn new(db: &'db dyn salsa::Database, scopes: &'db ExprScopes<'db>) -> Self {
                Self {
                    db,
                    scopes,
                    output: Default::default(),
                    depth: 0,
                }
            }

            fn visit_scopes(&mut self, mut f: impl FnMut(&mut PrintCtx<'db>, &'db ScopeData<'db>)) {
                let mut ancestors = vec![];

                for (scope_id, scope) in self.scopes.scopes.iter() {
                    while let Some(parent) = ancestors.last() {
                        if scope.parent.map(|p| p == *parent).unwrap_or(true) {
                            break;
                        }
                        ancestors.pop();
                    }

                    self.depth = ancestors.len() as u32;
                    f(self, scope);

                    ancestors.push(scope_id);
                }
            }

            fn print_scopes(&mut self) {
                self.visit_scopes(|this, scope| {
                    this.print_scope(scope);
                });
            }

            fn print_scope(&mut self, scope: &'db ScopeData<'db>) {
                let names = format!(
                    "[{}]",
                    scope
                        .entries
                        .iter()
                        .map(|e| e.name.value(self.db))
                        .join(", ")
                );
                self.print_line(&names);
            }

            fn print_line(&mut self, line: &str) {
                (0..self.depth).for_each(|_| self.output.push_str("  "));
                self.output.push_str(line);
                self.output.push('\n');
            }
        }

        let mut ctx = PrintCtx::new(db, scopes);
        ctx.print_scopes();
        ctx.output
    }

    fn scopes(source: &str) -> String {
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
            stringify_scopes(&test_db.db, func.expr_scopes(&test_db.db))
        })
    }

    #[test]
    fn expr_scopes() {
        insta::assert_snapshot!(
            "simple_scopes",
            scopes(
                "
            fn test(arg1: int, arg2: string) {
                let (x,y) = (1,2);
                {
                    let x = 3;
                    let z = 4;
                }
                if true {
                    let inner = 5;
                }
            }
            ",
            )
        );
        insta::assert_snapshot!(
            "shadowing",
            scopes(
                "
                fn test() {
                    let b = 1;
                    let b = 2;
                }
                "
            )
        )
    }
}
