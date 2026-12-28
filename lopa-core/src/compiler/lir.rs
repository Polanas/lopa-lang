use {
    crate::{hir, mir},
    la_arena::{Arena, Idx},
};

pub type StmtId = Idx<Stmt>;
pub type ExprId = Idx<Expr>;

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue, Default)]
pub struct LirBodyMap {
    pub stmts: Arena<Stmt>,
    pub exprs: Arena<Expr>,
}

pub struct LirBodyCtx<'db> {
    db: &'db dyn salsa::Database,
    mir_body: &'db mir::MirBodyMap<'db>,
    map: LirBodyMap,
}

impl<'db> LirBodyCtx<'db> {
    pub fn new(db: &'db dyn salsa::Database, mir_body: &'db mir::MirBodyMap<'db>) -> Self {
        Self {
            db,
            mir_body,
            map: Default::default(),
        }
    }

    fn build(mut self) -> LirBodyMap {
        self.map
    }
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue)]
pub enum Stmt {
    Let {
        names: Vec<String>,
        exprs: Vec<ExprId>,
    },
    Block {
        stmts: Vec<StmtId>,
    },
    Return {
        exprs: Vec<ExprId>,
    },
    Assign {
        places: Vec<Place>,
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
    Float(ordered_float::OrderedFloat<f64>),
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
    Expr(ExprId),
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
