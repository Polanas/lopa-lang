use std::collections::HashMap;

use la_arena::{Arena, Idx};

use crate::hir::{self, Expr, Pat, Symbol};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScopeBoundary<'db> {
    Block(hir::Expr<'db>),
    Stmt(hir::Stmt<'db>),
    Static,
}

pub struct ScopesCtx<'db> {
    scopes: ScopeMap<'db>,
    scopes_stack: Vec<(ScopeId<'db>, ScopeBoundary<'db>)>,
    pattern_scope: Option<ScopeId<'db>>,
    current_block: Option<hir::Expr<'db>>,
    current_stmt: Option<hir::Stmt<'db>>,
    db: &'db dyn salsa::Database,
}

impl<'db> ScopesCtx<'db> {
    fn new(db: &'db dyn salsa::Database) -> Self {
        let mut ctx = Self {
            scopes: Default::default(),
            db,
            scopes_stack: Default::default(),
            pattern_scope: Default::default(),
            current_block: None,
            current_stmt: None,
        };
        let root = ctx.new_scope(None);
        ctx.scopes_stack.push((root, ScopeBoundary::Static));
        ctx
    }

    fn fn_scopes(mut self, function: hir::FunctionId<'db>) -> ScopeMap<'db> {
        let body = function.body(self.db);
        let expr = body.expr.unwrap();
        self.with_block_boundary(body.expr.unwrap(), |this| {
            for param in function.body(this.db).params.params(this.db) {
                match param.kind(this.db) {
                    hir::FnParamBodyKind::Pat { pat, .. } => {
                        if let Some(pat) = pat {
                            this.traverse_pat(pat);
                        }
                    }
                    hir::FnParamBodyKind::Slf => {}
                }
            }
            this.traverse_expr(expr);
        });
        self.scopes
    }

    fn traverse_expr(&mut self, expr: hir::Expr<'db>) {
        self.scopes.scope_by_expr.insert(expr, self.scope());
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
                for param in params.params(self.db).iter() {
                    self.traverse_pat(param.pat(self.db));
                }
                self.traverse_expr(body);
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
                self.with_block_boundary(expr, |this| this.traverse_block(stmts));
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
            hir::ExprKind::InterpolatedString(expr) => {
                for expr in expr.parts.parts(self.db).iter() {
                    if let hir::InterpolatedStringPart::Expr(expr) = expr {
                        self.traverse_expr(*expr);
                    }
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
                self.push_scope_name(
                    ScopeEntry {
                        name: name_pat.name,
                        pat,
                    },
                    self.block_boundary(),
                );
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

    fn with_block_boundary<R>(
        &mut self,
        expr: hir::Expr<'db>,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let block = self.current_block.replace(expr);
        let r = f(self);
        self.pop_scopes(expr);
        self.current_block = block;
        r
    }

    fn pop_scopes(&mut self, expr: Expr<'db>) {
        self.scopes_stack.truncate(
            self.scopes_stack.len()
                - self
                    .scopes_stack
                    .iter()
                    .rev()
                    .take_while(|&&(_, b)| b == ScopeBoundary::Block(expr))
                    .count(),
        );
    }

    fn push_scope_name(&mut self, entry: ScopeEntry<'db>, boundary: ScopeBoundary<'db>) {
        let scope = self.new_scope(Some(entry));
        self.scopes_stack.push((scope, boundary));
    }

    fn new_scope(&mut self, entry: Option<ScopeEntry<'db>>) -> ScopeId<'db> {
        self.scopes.scopes.alloc(match entry {
            Some(entry) => Scope::from_parent(self.scope(), entry),
            None => Scope::default(),
        })
    }

    fn scope(&self) -> ScopeId<'db> {
        self.scopes_stack.last().unwrap().0
    }

    fn stmt_boundary(&self) -> ScopeBoundary<'db> {
        ScopeBoundary::Stmt(self.current_stmt.unwrap())
    }

    fn block_boundary(&self) -> ScopeBoundary<'db> {
        ScopeBoundary::Block(self.current_block.unwrap())
    }
}

impl<'db> hir::FunctionId<'db> {
    pub fn scope_map(self, db: &'db dyn salsa::Database) -> Option<&'db ScopeMap<'db>> {
        self.0.fn_expr_scopes(db).as_ref()
    }
}

#[salsa::tracked]
impl<'db> hir::ErasedItem<'db> {
    #[salsa::tracked(returns(ref))]
    fn fn_expr_scopes(self, db: &'db dyn salsa::Database) -> Option<ScopeMap<'db>> {
        let id = hir::FunctionId(self);
        let body = id.body(db);
        body.expr?;
        Some(ScopesCtx::new(db).fn_scopes(id))
    }
}

#[derive(Debug, PartialEq, Eq, Default, salsa::SalsaValue, Clone)]
pub struct ScopeMap<'db> {
    scopes: Arena<Scope<'db>>,
    scope_by_expr: HashMap<Expr<'db>, ScopeId<'db>>,
}

impl<'db> ScopeMap<'db> {
    fn root_scope(&self) -> ScopeId<'db> {
        self.scopes.iter().next().unwrap().0
    }

    pub fn scope_for_expr(&self, expr: Expr<'db>) -> Option<ScopeId<'db>> {
        self.scope_by_expr.get(&expr).copied()
    }

    pub fn scope_chain(&self, scope: ScopeId<'db>) -> impl Iterator<Item = ScopeEntry<'db>> {
        std::iter::successors(Some(scope), move |&scope| self.scopes[scope].parent)
            .filter_map(|s| self.scopes[s].entry)
    }

    pub fn resolve_name_in_scope(
        &self,
        scope: ScopeId<'db>,
        name: Symbol,
    ) -> Option<ScopeEntry<'db>> {
        self.scope_chain(scope).find(|entry| entry.name == name)
    }

    pub fn resolve_name(&self, expr: Expr<'db>, name: Symbol) -> Option<ScopeEntry<'db>> {
        let scope = self.scope_for_expr(expr)?;
        self.resolve_name_in_scope(scope, name)
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, salsa::SalsaValue)]
pub struct ScopeEntry<'db> {
    pub name: Symbol,
    pub pat: Pat<'db>,
}

pub type ScopeId<'db> = Idx<Scope<'db>>;

#[derive(Debug, PartialEq, Eq, salsa::SalsaValue, Clone, Default)]
pub struct Scope<'db> {
    parent: Option<ScopeId<'db>>,
    entry: Option<ScopeEntry<'db>>,
}

impl<'db> Scope<'db> {
    fn from_parent(parent: ScopeId<'db>, entry: ScopeEntry<'db>) -> Self {
        Self {
            parent: Some(parent),
            entry: Some(entry),
        }
    }
}

#[cfg(test)]
mod test {
    use crate::{hir::Item, test_helper::test_db};

    use super::*;

    fn stringify_scopes<'db>(db: &'db dyn salsa::Database, scopes: &'db ScopeMap<'db>) -> String {
        struct PrintCtx<'db> {
            db: &'db dyn salsa::Database,
            scopes: &'db ScopeMap<'db>,
            output: String,
            depth: u32,
        }
        impl<'db> PrintCtx<'db> {
            fn new(db: &'db dyn salsa::Database, scopes: &'db ScopeMap<'db>) -> Self {
                Self {
                    db,
                    scopes,
                    output: Default::default(),
                    depth: 0,
                }
            }

            fn visit_scopes(&mut self, mut f: impl FnMut(&mut PrintCtx<'db>, &'db Scope<'db>)) {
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

            fn print_scope(&mut self, scope: &'db Scope<'db>) {
                let names = format!(
                    "[{}]",
                    scope
                        .entry
                        .map(|e| e.name.value(self.db))
                        .unwrap_or_else(|| "")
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
            stringify_scopes(&test_db.db, func.scope_map(&test_db.db).unwrap())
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
        );
        insta::assert_snapshot!(
            "hierarchy",
            scopes(
                "
                fn test() {
                    let y = true;
                    {
                        let y = y;
                    }
                }
                "
            )
        )
    }
}
