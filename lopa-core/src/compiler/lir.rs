use {
    crate::{hir, mir},
    la_arena::{Arena, Idx},
};

pub type StmtId = Idx<Stmt>;
pub type ExprId = Idx<Expr>;

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue)]
pub struct FunctionLirContents {
    pub map: LirBodyMap,
}

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue, Default)]
pub struct LirBodyMap {
    pub stmts: Arena<Stmt>,
    pub exprs: Arena<Expr>,
}

pub struct BodyMapCtx<'db> {
    db: &'db dyn salsa::Database,
    mir_body: &'db mir::MirBodyMap<'db>,
    map: LirBodyMap,
}

impl<'db> BodyMapCtx<'db> {
    pub fn new(db: &'db dyn salsa::Database, mir_body: &'db mir::MirBodyMap<'db>) -> Self {
        Self {
            db,
            mir_body,
            map: Default::default(),
        }
    }

    fn fucntion_contents(mut self, _function: hir::FunctionId<'db>) -> FunctionLirContents {
        for stmt in self.mir_body.stmts.iter().map(|(id, _)| id) {
            self.lower_stmt(stmt);
        }
        FunctionLirContents { map: self.map }
    }

    fn lower_stmt(&mut self, stmt: mir::StmtId<'db>) {
        let stmt = &self.mir_body.stmts[stmt];
        let stmt = match stmt {
            mir::Stmt::Let { local, rvalue } => Some(Stmt::Let {
                names: vec![self.local_name(*local)],
                exprs: rvalue.as_ref().map(|r| vec![self.lower_rvalue(r)]),
            }),
            mir::Stmt::Assign { place, rvalue } => Some(Stmt::Assign {
                places: vec![self.lower_place(*place)],
                exprs: vec![self.lower_rvalue(rvalue)],
            }),
            mir::Stmt::Eval(rvalue) => match rvalue {
                mir::Rvalue::Use(_) => None,
                mir::Rvalue::Call(call) => Some(Stmt::Call(self.lower_call(call))),
            },
            mir::Stmt::Noop => None,
        };
        if let Some(stmt) = stmt {
            self.alloc_stmt(stmt);
        }
    }

    fn lower_rvalue(&mut self, rvalue: &mir::Rvalue<'db>) -> ExprId {
        match rvalue {
            mir::Rvalue::Use(operand) => self.lower_operand(*operand),
            mir::Rvalue::Call(call) => {
                let lower_call = self.lower_call(call);
                self.alloc_expr(Expr::Prefix(PrefixExpr::Call(lower_call)))
            }
        }
    }

    fn lower_call(&mut self, call: &mir::Call<'db>) -> Call {
        let callee_expr = self.lower_operand(call.callee);
        let args = call.args.iter().map(|&a| self.lower_operand(a)).collect();
        Call {
            callee: FunctionCallee::Prefix(callee_expr),
            args,
        }
    }

    fn try_builtin_call(&mut self, call: &mir::Call<'db>) -> Option<Call> {
        let mir::Operand::Function(func) = call.callee else {
            return None;
        };
        None
    }

    fn lower_operand(&mut self, operand: mir::Operand<'db>) -> ExprId {
        match operand {
            mir::Operand::Const(cnst) => self.lower_const(cnst),
            mir::Operand::Place(place) => self.lower_place(place),
            mir::Operand::Function(function_id) => {
                self.alloc_expr(Expr::Prefix(PrefixExpr::Place(Place::Name(
                    function_id
                        .name(self.db)
                        .unwrap()
                        .value(self.db)
                        .to_string(),
                ))))
            }
        }
    }

    fn lower_place(&mut self, place: mir::Place<'db>) -> ExprId {
        match place.root {
            mir::PlaceRoot::Local(idx) => self.alloc_expr(Expr::Prefix(PrefixExpr::Place(
                Place::Name(self.local_name(idx)),
            ))),
        }
    }

    fn lower_const(&mut self, cnst: mir::Const) -> ExprId {
        self.alloc_expr(match cnst {
            mir::Const::Nil => Expr::Nil,
            mir::Const::Unit => Expr::Nil,
            mir::Const::Int(int) => Expr::Int(int),
            mir::Const::Bool(bool) => Expr::Bool(bool),
            mir::Const::Float(float) => Expr::Float(float.value(self.db).to_string()),
            mir::Const::String(symbol) => Expr::String(symbol.value(self.db).to_string()),
        })
    }

    fn local_name(&self, local: mir::LocalId<'db>) -> String {
        format!("_{}", local.into_raw().into_u32())
    }

    fn alloc_expr(&mut self, expr: Expr) -> ExprId {
        self.map.exprs.alloc(expr)
    }

    fn alloc_stmt(&mut self, stmt: Stmt) -> StmtId {
        self.map.stmts.alloc(stmt)
    }
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum Stmt {
    Let {
        names: Vec<String>,
        exprs: Option<Vec<ExprId>>,
    },
    Block {
        stmts: Vec<StmtId>,
    },
    Return {
        exprs: Vec<ExprId>,
    },
    Assign {
        places: Vec<ExprId>,
        exprs: Vec<ExprId>,
    },
    While {
        condition: ExprId,
        stmts: Vec<StmtId>,
    },
    Function {
        local: Option<()>,
        name: String,
        body: FunctionBody,
    },
    If {
        cond: ExprId,
        if_stmts: Vec<StmtId>,
        else_ifs: Vec<ElseIf>,
        else_stmts: Vec<StmtId>,
    },
    For(For),
    Call(Call),
    Noop,
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub struct ElseIf {
    cond: ExprId,
    stmts: Vec<StmtId>,
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum For {
    Generic {
        names: Vec<String>,
        exprs: Vec<ExprId>,
        stmts: Vec<StmtId>,
    },
    Numerical {
        name: String,
        from: ExprId,
        to: Option<ExprId>,
        stmts: Vec<StmtId>,
    },
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub struct FunctionBody {
    pub params: Vec<String>,
    pub block: Vec<StmtId>,
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum Expr {
    Nil,
    Bool(bool),
    Int(i32),
    Float(String),
    String(String),
    UnaryOp {
        op: UnaryOp,
        expr: ExprId,
    },
    BinaryOp {
        op: BinaryOp,
        lhs: ExprId,
        rhs: ExprId,
    },
    Function(FunctionBody),
    TableConstructor {
        fields: Vec<TableField>,
    },
    Prefix(PrefixExpr),
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub struct TableField {
    pub key: Option<TableKey>,
    pub value: ExprId,
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum TableKey {
    index(ExprId),
    Name(String),
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub struct Call {
    pub callee: FunctionCallee,
    pub args: Vec<ExprId>,
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum PrefixExpr {
    Parenthesized(ExprId),
    Place(Place),
    Call(Call),
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum FunctionCallee {
    Prefix(ExprId),
    Method { prefix: ExprId, name: String },
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum Place {
    Name(String),
    Field { prefix: ExprId, index: VarField },
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum VarField {
    Index(ExprId),
    Name(String),
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum UnaryOp {
    Not,
    Len,
    Sub,
}

impl UnaryOp {
    pub fn as_string(&self) -> &str {
        match self {
            UnaryOp::Not => "not ",
            UnaryOp::Len => "#",
            UnaryOp::Sub => "-",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum BinaryOp {
    Or,
    And,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    NotEqual,
    Equal,
    Concat,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
}

impl BinaryOp {
    pub fn as_string(&self) -> &str {
        match self {
            BinaryOp::Or => "or",
            BinaryOp::And => "and",
            BinaryOp::Less => "<",
            BinaryOp::Greater => ">",
            BinaryOp::LessEqual => "<=",
            BinaryOp::GreaterEqual => ">=",
            BinaryOp::NotEqual => "~=",
            BinaryOp::Equal => "==",
            BinaryOp::Concat => "..",
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Rem => "%",
            BinaryOp::Pow => "^",
        }
    }
}

impl<'db> hir::FunctionId<'db> {
    pub fn lir_contents(self, db: &'db dyn salsa::Database) -> Option<&'db FunctionLirContents> {
        self.0.fn_lir_contents(db).as_ref()
    }
}

#[salsa::tracked]
impl<'db> hir::ErasedItem<'db> {
    #[salsa::tracked(returns(ref))]
    fn fn_lir_contents(self, db: &'db dyn salsa::Database) -> Option<FunctionLirContents> {
        let func = hir::FunctionId(self);
        let ctx = BodyMapCtx::new(db, &func.mir_contents(db)?.map);
        Some(ctx.fucntion_contents(func))
    }
}

#[cfg(test)]
mod test {
    use itertools::Itertools;

    use super::*;
    use crate::{
        lir::{LirBodyMap, Stmt, StmtId},
        test_helper::test_db,
    };

    fn stringify_lir_body<'db>(db: &'db dyn salsa::Database, map: &'db LirBodyMap) -> String {
        struct PrintCtx<'db> {
            db: &'db dyn salsa::Database,
            map: &'db LirBodyMap,
            output: String,
            depth: u32,
        }

        impl<'db> PrintCtx<'db> {
            fn new(db: &'db dyn salsa::Database, map: &'db LirBodyMap) -> Self {
                Self {
                    db,
                    map,
                    output: Default::default(),
                    depth: Default::default(),
                }
            }

            fn print_map(mut self) -> String {
                format!(
                    "{}",
                    self.map
                        .stmts
                        .iter()
                        .map(|(id, _)| self.stmt(id))
                        .join("\n")
                )
            }

            fn stmt(&mut self, stmt: StmtId) -> String {
                let stmt = &self.map.stmts[stmt];
                match stmt {
                    Stmt::Let { names, exprs } => {
                        format!(
                            "local {}{}",
                            names.join(", "),
                            exprs
                                .as_ref()
                                .map(|exprs| exprs.iter().map(|e| self.expr(*e)).join(", "))
                                .map(|e| format!(" = {e}"))
                                .unwrap_or_else(|| "".to_string())
                        )
                    }
                    Stmt::Block { stmts } => format!(
                        "do {} end",
                        self.add_depth(|this| stmts
                            .iter()
                            .map(|s| this.stmt(*s))
                            .collect::<Vec<_>>()
                            .into_iter()
                            .join(&format!(",{}", this.ident())))
                    ),
                    Stmt::Return { exprs } => todo!(),
                    Stmt::Assign { places, exprs } => {
                        format!(
                            "{} = {}",
                            places.iter().map(|e| self.expr(*e)).join(", "),
                            exprs.iter().map(|e| self.expr(*e)).join(", ")
                        )
                    }
                    Stmt::While { condition, stmts } => todo!(),
                    Stmt::Function { local, name, body } => todo!(),
                    Stmt::If {
                        cond,
                        if_stmts,
                        else_ifs,
                        else_stmts,
                    } => todo!(),
                    Stmt::For(_) => todo!(),
                    Stmt::Call(call) => self.call(call),
                    Stmt::Noop => ";".to_string(),
                }
            }

            fn expr(&mut self, expr: ExprId) -> String {
                let expr = &self.map.exprs[expr];
                match expr {
                    Expr::Nil => "nil".to_string(),
                    Expr::Bool(bool) => bool.to_string(),
                    Expr::Int(int) => int.to_string(),
                    Expr::Float(float) => float.to_string(),
                    Expr::String(string) => string.to_string(),
                    Expr::UnaryOp { op, expr } => format!("{}{}", op.as_string(), self.expr(*expr)),
                    Expr::BinaryOp { op, lhs, rhs } => {
                        format!("{} {} {}", self.expr(*lhs), op.as_string(), self.expr(*rhs))
                    }
                    Expr::Function(body) => {
                        format!("function({}) {} end", body.params.join(", "), todo!())
                    }
                    Expr::TableConstructor { fields } => format!(
                        "{{{}}}",
                        fields
                            .iter()
                            .map(|f| format!(
                                "{}{}",
                                match &f.key {
                                    Some(key) => match key {
                                        TableKey::index(idx) => format!("[{}] = ", self.expr(*idx)),
                                        TableKey::Name(name) => format!("{} = ", name),
                                    },
                                    None => "".to_string(),
                                },
                                self.expr(f.value)
                            ))
                            .join(", ")
                    ),
                    Expr::Prefix(expr) => self.prefix_expr(expr),
                }
            }

            fn prefix_expr(&mut self, expr: &PrefixExpr) -> String {
                match expr {
                    PrefixExpr::Parenthesized(expr) => format!("({})", self.expr(*expr)),
                    PrefixExpr::Place(place) => self.place(place),
                    PrefixExpr::Call(call) => self.call(call),
                }
            }

            fn call(&mut self, expr: &Call) -> String {
                format!(
                    "{}({}",
                    match &expr.callee {
                        FunctionCallee::Prefix(idx) => self.expr(*idx),
                        FunctionCallee::Method { prefix, name } => todo!(),
                    },
                    expr.args.iter().map(|e| self.expr(*e)).join(", ")
                )
            }

            fn place(&mut self, place: &Place) -> String {
                match place {
                    Place::Name(name) => name.to_string(),
                    Place::Field { prefix, index } => match index {
                        VarField::Index(idx) => {
                            format!("{}[{}]", self.expr(*prefix), self.expr(*idx))
                        }
                        VarField::Name(field_name) => {
                            format!("{}.{}", self.expr(*prefix), field_name)
                        }
                    },
                }
            }

            fn add_depth<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
                self.depth += 1;
                let r = f(self);
                self.depth -= 1;
                r
            }

            fn ident(&self) -> String {
                (0..self.depth).map(|_| "  ").collect()
            }

            fn print_line(&mut self, line: &str) {
                (0..self.depth).for_each(|_| self.output.push_str("  "));
                self.output.push_str(line);
                self.output.push('\n');
            }
        }

        PrintCtx::new(db, map).print_map()
    }

    fn lir_body(source: &str) -> String {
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
            let lir_body = func.fn_lir_contents(&test_db.db).as_ref().unwrap();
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
            stringify_lir_body(&test_db.db, &lir_body.map)
        })
    }

    #[test]
    fn lir() {
        insta::assert_snapshot!(lir_body(
            "use builtin::op::num_add;
            fn test() {
                let x = {
                    num_add(1, {
                        let y = 1;
                        num_add(y,2)
                    })
                };
            }"
        ))
    }
}
