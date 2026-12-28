use std::collections::HashMap;

use crate::{compiler, hir, ty};
use itertools::Itertools as _;
use la_arena::{Arena, Idx};

pub type LocalId<'db> = Idx<Local<'db>>;
pub type StmtId<'db> = Idx<Stmt<'db>>;

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue)]
pub struct FunctionMirContents<'db> {
    map: MirBodyMap<'db>,
    stmts: Vec<StmtId<'db>>,
}


struct BodyMapCtx<'db, 'a> {
    db: &'db dyn salsa::Database,
    map: MirBodyMap<'db>,
    type_map: &'a compiler::TypeMap<'db>,
    scopes: &'db compiler::ScopeMap<'db>,
    locals_by_pats: HashMap<hir::Pat<'db>, LocalId<'db>>,
    stmts: Vec<StmtId<'db>>,
}

impl<'db, 'ty> BodyMapCtx<'db, 'ty> {
    fn new(
        db: &'db dyn salsa::Database,
        type_map: &'ty compiler::TypeMap<'db>,
        scopes: &'db compiler::ScopeMap<'db>,
    ) -> Self {
        Self {
            db,
            type_map,
            map: Default::default(),
            stmts: Default::default(),
            locals_by_pats: Default::default(),
            scopes,
        }
    }

    fn function_contents(mut self, function: hir::FunctionId<'db>) -> FunctionMirContents<'db> {
        let ty_contents = function.type_contents(self.db);
        let hir_contents = function.contents(self.db);
        let body = function.body(self.db);

        for ((&ty_param, &body_param), &hir_param) in ty_contents
            .params
            .params(self.db)
            .iter()
            .zip(body.params.params(self.db))
            .zip(hir_contents.params.params(self.db))
        {
            //NOTE: self will break when patterns are introduced, like fn test((a,b): (int,int)) {}
            let local = self.push_local(Local::new(
                ty_param.kind(self.db).ty(),
                LocalKind::Pat {
                    pat: match body_param.kind(self.db) {
                        hir::FnParamBodyKind::Slf => todo!(),
                        hir::FnParamBodyKind::Pat { pat, expr } => pat.unwrap(),
                    },
                    name: hir_param.label(self.db).unwrap(),
                },
            ));
            self.push_stmt(Stmt::Let {
                local,
                rvalue: None,
            });
        }
        if let Some(expr) = body.expr {
            let hir::ExprKind::Block(block) = expr.kind(self.db) else {
                unreachable!()
            };
            self.lower_block(block);
        }

        FunctionMirContents {
            stmts: self.stmts,
            map: self.map,
        }
    }

    fn lower_expr(&mut self, expr: hir::Expr<'db>) -> Operand<'db> {
        match expr.kind(self.db) {
            hir::ExprKind::Block(block_expr) => self
                .lower_block(block_expr)
                .unwrap_or(Operand::Const(Const::Unit)),
            hir::ExprKind::Lit(lit_expr) => Operand::Const(match lit_expr.kind {
                hir::LitExprKind::Float(float) => Const::Float(float),
                hir::LitExprKind::Int(int) => Const::Int(int),
                hir::LitExprKind::Bool(bool) => Const::Bool(bool),
                hir::LitExprKind::String(symbol) => Const::String(symbol),
                hir::LitExprKind::Nil => Const::Nil,
            }),
            hir::ExprKind::Unit => Operand::Const(Const::Unit),
            hir::ExprKind::Paren(paren_expr) => self.lower_expr(paren_expr.expr),
            hir::ExprKind::Path(path_expr) => {
                if let [segment] = path_expr.path.segments(self.db)
                    && let Some(local) = self
                        .scopes
                        .resolve_name(expr, segment.as_symbol(self.db).unwrap())
                        .and_then(|e| self.locals_by_pats.get(&e.pat).copied())
                {
                    Operand::Place(Place::from_local(local))
                } else {
                    //TODO: emit something?
                    match self.type_map.path_resolution(expr).unwrap() {
                        compiler::ExprPathResolveItem::Function(item) => Operand::Function(item),
                        compiler::ExprPathResolveItem::Struct(struct_id) => todo!(),
                        compiler::ExprPathResolveItem::Class(class_id) => todo!(),
                        compiler::ExprPathResolveItem::Trait(trait_id) => todo!(),
                        compiler::ExprPathResolveItem::Enum(enum_id) => todo!(),
                    }
                }
            }
            hir::ExprKind::Call(call_expr) => self.lower_call(expr, call_expr),
            _ => {
                todo!()
            }
        }
    }

    fn lower_call(&mut self, expr: hir::Expr<'db>, call_expr: hir::CallExpr<'db>) -> Operand<'db> {
        let callee = self.lower_expr(call_expr.func);
        let call = self.type_map.call_resolution(expr).unwrap();
        let args = call
            .args
            .args(self.db)
            .iter()
            .map(|arg| {
                arg.map(|arg| self.lower_expr(arg.kind(self.db).value()))
                    .unwrap_or_else(|| Operand::Const(Const::Nil))
            })
            .collect_vec();
        self.alloc_temp(call.callable.ty(self.db), Rvalue::Call { callee, args })
    }

    fn lower_block(&mut self, expr: hir::BlockExpr<'db>) -> Option<Operand<'db>> {
        for (pos, &stmt) in expr.stmts.stmts(self.db).iter().with_position() {
            match pos {
                itertools::Position::Last | itertools::Position::Only => {
                    let (operand, _) = self.lower_stmt(stmt);
                    return operand;
                }
                _ => {
                    self.lower_stmt(stmt);
                }
            }
        }
        None
    }

    fn lower_stmt(&mut self, stmt: hir::Stmt<'db>) -> (Option<Operand<'db>>, Option<StmtId<'db>>) {
        match stmt.kind(self.db) {
            hir::StmtKind::Let { pat, expr, .. } => {
                let rvalue = Rvalue::Use(self.lower_expr(expr));
                let local = self.push_local(Local::new(
                    self.type_map.pat_ty(self.db, pat),
                    LocalKind::Pat {
                        pat,
                        name: pat.name(self.db).unwrap(),
                    },
                ));
                let stmt = self.push_stmt(Stmt::Let {
                    local,
                    rvalue: Some(rvalue),
                });
                (None, Some(stmt))
            }
            hir::StmtKind::Expr { expr, semi } => {
                let operand = self.lower_expr(expr);
                if semi.is_none() {
                    (Some(operand), None)
                } else {
                    let stmt = self.push_stmt(Stmt::Eval(Rvalue::Use(operand)));
                    (None, Some(stmt))
                }
            }
        }
    }

    fn alloc_temp(&mut self, ty: ty::Type<'db>, rvalue: Rvalue<'db>) -> Operand<'db> {
        let local = self.map.alloc_local(Local::new(ty, LocalKind::Temp));
        self.push_stmt(Stmt::Let {
            local,
            rvalue: Some(rvalue),
        });
        Operand::from_local(local)
    }

    fn push_local(&mut self, local: Local<'db>) -> LocalId<'db> {
        let local_id = self.map.alloc_local(local);
        if let LocalKind::Pat { pat, .. } = local.kind {
            self.locals_by_pats.insert(pat, local_id);
        }
        local_id
    }

    fn push_stmt(&mut self, stmt: Stmt<'db>) -> StmtId<'db> {
        let id = self.map.alloc_stmt(stmt);
        self.stmts.push(id);
        id
    }
}

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue, Default)]
pub struct MirBodyMap<'db> {
    pub locals: Arena<Local<'db>>,
    pub stmts: Arena<Stmt<'db>>,
}

impl<'db> MirBodyMap<'db> {
    fn alloc_stmt(&mut self, stmt: Stmt<'db>) -> StmtId<'db> {
        self.stmts.alloc(stmt)
    }

    fn alloc_local(&mut self, local: Local<'db>) -> LocalId<'db> {
        self.locals.alloc(local)
    }
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum Stmt<'db> {
    Let {
        local: LocalId<'db>,
        rvalue: Option<Rvalue<'db>>,
    },
    Assign {
        place: Place<'db>,
        rvalue: Rvalue<'db>,
    },
    Eval(Rvalue<'db>),
    Noop,
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum Rvalue<'db> {
    Use(Operand<'db>),
    Call {
        callee: Operand<'db>,
        args: Vec<Operand<'db>>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum Operand<'db> {
    Const(Const),
    Place(Place<'db>),
    Function(hir::FunctionId<'db>),
}

impl<'db> Operand<'db> {
    pub fn from_local(local: LocalId<'db>) -> Self {
        Self::Place(Place::from_local(local))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub struct Place<'db> {
    pub root: PlaceRoot<'db>,
    //projections...
}

impl<'db> Place<'db> {
    pub fn from_local(local: LocalId<'db>) -> Self {
        Self {
            root: PlaceRoot::Local(local),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum PlaceRoot<'db> {
    Local(LocalId<'db>),
    //Static, etc.
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub struct Local<'db> {
    pub ty: ty::Type<'db>,
    pub kind: LocalKind<'db>,
}

impl<'db> Local<'db> {
    fn new(ty: ty::Type<'db>, kind: LocalKind<'db>) -> Self {
        Self { ty, kind }
    }

    fn name(&self) -> Option<hir::Symbol> {
        match self.kind {
            LocalKind::Temp => None,
            LocalKind::Pat { name, .. } => Some(name),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum LocalKind<'db> {
    Temp,
    Pat {
        pat: hir::Pat<'db>,
        name: hir::Symbol,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum Const {
    Nil,
    Unit,
    Int(i32),
    Bool(bool),
    Float(ordered_float::OrderedFloat<f64>),
    String(hir::Symbol),
}

impl<'db> hir::FunctionId<'db> {
    pub fn mir_contents(
        self,
        db: &'db dyn salsa::Database,
    ) -> Option<&'db FunctionMirContents<'db>> {
        self.0.fn_mir_contents(db).as_ref()
    }
}

#[salsa::tracked]
impl<'db> hir::ErasedItem<'db> {
    #[salsa::tracked(returns(ref))]
    fn fn_mir_contents(self, db: &'db dyn salsa::Database) -> Option<FunctionMirContents<'db>> {
        let func = hir::FunctionId(self);
        let ctx = BodyMapCtx::new(
            db,
            &func.type_body_contents(db).type_map,
            func.scope_map(db)?,
        );
        Some(ctx.function_contents(func))
    }
}

#[cfg(test)]
mod test {
    use itertools::Itertools;

    use crate::{
        hir,
        mir::{Const, LocalId, Operand, Place, PlaceRoot, Rvalue, Stmt, StmtId},
        test_helper::test_db,
    };

    pub fn stringify_mir_body<'db>(
        db: &'db dyn salsa::Database,
        map: &'db super::MirBodyMap<'db>,
        stmts: &'db [StmtId<'db>],
    ) -> String {
        struct PrintCtx<'db> {
            db: &'db dyn salsa::Database,
            map: &'db super::MirBodyMap<'db>,
            stmts: &'db [StmtId<'db>],
            output: String,
            depth: u32,
        }

        impl<'db> PrintCtx<'db> {
            fn new(
                db: &'db dyn salsa::Database,
                map: &'db super::MirBodyMap<'db>,
                stmts: &'db [StmtId<'db>],
            ) -> Self {
                let mut x;
                if true {
                    x = 1;
                } else {
                    x = 2;
                }
                Self {
                    db,
                    map,
                    stmts,
                    output: Default::default(),
                    depth: Default::default(),
                }
            }

            fn print_map(mut self) -> String {
                self.print_line("{");
                self.add_depth(|this| {
                    for &stmt in self.stmts.iter() {
                        this.print_stmt(stmt);
                    }
                });
                self.print_line("}");
                self.output
            }

            fn print_stmt(&mut self, stmt: StmtId<'db>) {
                let stmt = &self.map.stmts[stmt];
                match stmt {
                    Stmt::Let { local, rvalue } => self.print_line(&format!(
                        "let {}: {}{};",
                        self.local(*local),
                        self.map.locals[*local].ty.stringify(self.db).value(self.db),
                        rvalue
                            .as_ref()
                            .map(|r| format!(" = {}", self.r_value(r)))
                            .unwrap_or_default()
                    )),
                    Stmt::Assign { place, rvalue } => self.print_line(&format!(
                        "{} = {};",
                        self.place(*place),
                        self.r_value(rvalue)
                    )),
                    Stmt::Eval(rvalue) => self.print_line(&format!("{};", self.r_value(rvalue))),
                    Stmt::Noop => self.print_line("noop;"),
                }
            }

            fn r_value(&self, r_value: &Rvalue<'db>) -> String {
                match r_value {
                    Rvalue::Use(operand) => self.operand(*operand),
                    Rvalue::Call { callee, args } => format!(
                        "{}({})",
                        self.operand(*callee),
                        args.iter().map(|&a| self.operand(a)).join(", ")
                    ),
                }
            }

            fn operand(&self, operand: Operand<'db>) -> String {
                match operand {
                    Operand::Const(cnst) => match cnst {
                        Const::Nil => "nil".to_string(),
                        Const::Unit => "()".to_string(),
                        Const::Int(int) => int.to_string(),
                        Const::Bool(bool) => bool.to_string(),
                        Const::Float(float) => float.to_string(),
                        Const::String(symbol) => symbol.value(self.db).to_string(),
                    },
                    Operand::Place(place) => self.place(place),
                    Operand::Function(function) => function
                        .path(self.db)
                        .symbols(self.db)
                        .iter()
                        .map(|s| s.value(self.db))
                        .join("::"),
                }
            }

            fn place(&self, place: Place<'_>) -> String {
                match place.root {
                    PlaceRoot::Local(local_id) => self.local(local_id),
                }
            }

            fn local(&self, local_id: LocalId<'db>) -> String {
                let local = self.map.locals[local_id];
                local
                    .name()
                    .map(|n| n.value(self.db).to_string())
                    .unwrap_or_else(|| format!("_{}", local_id.into_raw().into_u32()))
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

        PrintCtx::new(db, map, stmts).print_map()
    }

    fn mir_body(source: &str) -> String {
        let mut test_db = test_db();
        let file = test_db.file(source);
        let func = file
            .item_tree(&test_db.db)
            .items()
            .items(&test_db.db)
            .iter()
            .find_map(|i| {
                if let hir::Item::Function(func) = i {
                    Some(*func)
                } else {
                    None
                }
            })
            .unwrap();
        salsa::attach(&test_db.db, || {
            let mir_body = func.fn_mir_contents(&test_db.db).as_ref().unwrap();
            let body_contents = &func.type_body_contents(&test_db.db);
            if !body_contents.type_map.diagnostics().is_empty() {
                return format!(
                    "type errors:\n{}",
                    body_contents
                        .type_map
                        .diagnostics()
                        .iter()
                        .map(|d| format!("  {}", d.message.to_string()))
                        .join(",\n")
                );
            }
            stringify_mir_body(&test_db.db, &mir_body.map, &mir_body.stmts)
        })
    }

    #[test]
    fn mir() {
        insta::assert_snapshot!(
            "let_stmts",
            mir_body(
                "
                fn test() {
                    let y = true;
                    {
                        let y = y;
                    }
                    let z = y;
                }
                "
            )
        );
        insta::assert_snapshot!(
            "expr_blocks",
            mir_body(
                "
                use builtin::op::num_add;
                fn test() {
                    let x = {
                        num_add(1, {
                            let y = 1;
                            num_add(y,2)
                        })
                    };
                }
                "
            )
        );
        insta::assert_snapshot!(
            "calls",
            mir_body(
                r#"
                fn test() {
                    func(1, true, "hi");
                    func(c: "bye", b: false,  0);
                    let result= func(a: 2)
                }

                fn func(a: builtin::Number, b: builtin::Bool?, c: builtin::String = "hello") -> 10 {

                }
                "#
            )
        );
    }
}
