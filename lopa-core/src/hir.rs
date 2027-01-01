mod ast_id_map;
mod body_map;
mod contents;
mod def_map;
mod item_tree;
mod module_tree;

pub(super) mod ty;

pub use ast_id_map::*;
pub use body_map::*;
pub use contents::*;
pub use def_map::*;
pub use item_tree::*;
pub use module_tree::*;

use itertools::Itertools as _;

use crate::input;

#[salsa::interned(no_lifetime, debug)]
pub struct Symbol {
    #[returns(deref)]
    pub value: String,
}

#[salsa::interned(no_lifetime, debug)]
pub struct SymbolList {
    #[returns(deref)]
    pub symbols: Vec<Symbol>,
}

impl SymbolList {
    pub fn as_path(self, db: &dyn salsa::Database) -> String {
        self.symbols(db).iter().map(|s| s.value(db)).join("::")
    }

    pub fn push(self, db: &dyn salsa::Database, symbol: Symbol) -> Self {
        let mut symbols = self.symbols(db).to_vec();
        symbols.push(symbol);
        Self::new(db, symbols)
    }
}

pub use items::*;
mod items {
    use crate::vfs;

    use super::*;

    macro_rules! define_items {
    ($($name:ident),+ $(,)?) => {
        $(
            #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
            pub struct $name<'db>(pub ErasedItem<'db>);
            impl<'db> std::ops::Deref for $name<'db> {
                type Target = ErasedItem<'db>;

                fn deref(&self) -> &Self::Target {
                    &self.0
                }
            }

            impl<'db> $name<'db> {
                pub fn ast_id(&self, db: &'db dyn salsa::Database) -> ErasedAstId {
                    self.0.id(db)
                }
            }
        )+
    };
}

    define_items! {
        StructId,
        EnumId,
        ClassId,
        TraitId,
        ImplId,
        FunctionId,
        UseId,
        ModuleId,
        VariantId,
        FieldId,
    }

    impl<'db> StructId<'db> {
        pub fn parent(self, db: &'db dyn salsa::Database) -> Module<'db> {
            let mut current = self.container(db);

            loop {
                if let ItemContainer::Module(module) = current {
                    return module;
                } else {
                    current = current.container(db).unwrap();
                }
            }
        }

        pub fn name(self, db: &'db dyn salsa::Database) -> Option<Symbol> {
            self.contents(db).name
        }

        pub fn krate(self, db: &'db dyn salsa::Database) -> input::Crate {
            self.file(db).root(db).krate(db)
        }

        pub fn visibility(self, db: &'db dyn salsa::Database) -> Visibility {
            self.contents(db).visibility
        }
    }

    impl<'db> EnumId<'db> {
        pub fn parent(self, db: &'db dyn salsa::Database) -> Module<'db> {
            let mut current = self.container(db);

            loop {
                if let ItemContainer::Module(module) = current {
                    return module;
                } else {
                    current = current.container(db).unwrap();
                }
            }
        }

        pub fn name(self, db: &'db dyn salsa::Database) -> Option<Symbol> {
            self.contents(db).name
        }

        pub fn krate(self, db: &'db dyn salsa::Database) -> input::Crate {
            self.file(db).root(db).krate(db)
        }

        pub fn visibility(self, db: &'db dyn salsa::Database) -> Visibility {
            self.contents(db).visibility
        }
    }

    impl<'db> ClassId<'db> {
        pub fn parent(self, db: &'db dyn salsa::Database) -> Module<'db> {
            let mut current = self.container(db);

            loop {
                if let ItemContainer::Module(module) = current {
                    return module;
                } else {
                    current = current.container(db).unwrap();
                }
            }
        }

        pub fn name(self, db: &'db dyn salsa::Database) -> Option<Symbol> {
            self.contents(db).name
        }

        pub fn krate(self, db: &'db dyn salsa::Database) -> input::Crate {
            self.file(db).root(db).krate(db)
        }

        pub fn visibility(self, db: &'db dyn salsa::Database) -> Visibility {
            self.contents(db).visibility
        }
    }

    impl<'db> TraitId<'db> {
        pub fn parent(self, db: &'db dyn salsa::Database) -> Module<'db> {
            let mut current = self.container(db);

            loop {
                if let ItemContainer::Module(module) = current {
                    return module;
                } else {
                    current = current.container(db).unwrap();
                }
            }
        }

        pub fn name(self, db: &'db dyn salsa::Database) -> Option<Symbol> {
            self.contents(db).name
        }

        pub fn krate(self, db: &'db dyn salsa::Database) -> input::Crate {
            self.file(db).root(db).krate(db)
        }

        pub fn visibility(self, db: &'db dyn salsa::Database) -> Visibility {
            self.contents(db).visibility
        }
    }

    impl<'db> ImplId<'db> {
        pub fn parent(self, db: &'db dyn salsa::Database) -> Module<'db> {
            let mut current = self.container(db);

            loop {
                if let ItemContainer::Module(module) = current {
                    return module;
                } else {
                    current = current.container(db).unwrap();
                }
            }
        }
    }

    impl<'db> FunctionId<'db> {
        pub fn parent(self, db: &'db dyn salsa::Database) -> Module<'db> {
            let mut current = self.container(db);

            loop {
                if let ItemContainer::Module(module) = current {
                    return module;
                } else {
                    current = current.container(db).unwrap();
                }
            }
        }

        pub fn name(self, db: &'db dyn salsa::Database) -> Option<Symbol> {
            self.contents(db).name
        }

        pub fn krate(self, db: &'db dyn salsa::Database) -> input::Crate {
            self.file(db).root(db).krate(db)
        }

        pub fn visibility(self, db: &'db dyn salsa::Database) -> Visibility {
            self.contents(db).visibility
        }

        pub fn has_body(self, db: &'db dyn salsa::Database) -> bool {
            self.body(db).expr.is_some()
        }
    }

    impl<'db> UseId<'db> {
        pub fn parent(self, db: &'db dyn salsa::Database) -> Module<'db> {
            let mut current = self.container(db);

            loop {
                if let ItemContainer::Module(module) = current {
                    return module;
                } else {
                    current = current.container(db).unwrap();
                }
            }
        }

        pub fn krate(self, db: &'db dyn salsa::Database) -> input::Crate {
            self.file(db).root(db).krate(db)
        }

        pub fn visibility(self, db: &'db dyn salsa::Database) -> Visibility {
            self.contents(db).visibility
        }
    }

    #[derive(salsa::SalsaValue, Debug, Clone, PartialEq, Eq, Hash)]
    pub enum ModuleOrigin<'db> {
        Root(input::File),
        File(input::File),
        Directory {
            path: vfs::VfsPath,
            file: Option<input::File>,
        },
        Def(ModuleId<'db>),
    }

    #[salsa::tracked(debug)]
    pub struct Module<'db> {
        #[returns(copy)]
        pub name: Symbol,
        #[returns(copy)]
        pub root: input::Root,
        #[returns(ref)]
        pub origin: ModuleOrigin<'db>,
    }

    impl<'db> Module<'db> {
        pub fn container(&self, db: &'db dyn salsa::Database) -> Option<ItemContainer<'db>> {
            let ModuleOrigin::Def(def) = self.origin(db) else {
                return None;
            };
            Some(def.container(db))
        }

        pub fn visibility(&self, db: &'db dyn salsa::Database) -> Visibility {
            self.mod_id(db)
                .map(|id| id.contents(db).visibility)
                .unwrap_or(Visibility::Private)
        }

        pub fn krate(self, db: &'db dyn salsa::Database) -> input::Crate {
            self.root(db).krate(db)
        }

        pub fn mod_id(&self, db: &'db dyn salsa::Database) -> Option<ModuleId<'db>> {
            let ModuleOrigin::Def(id) = self.origin(db) else {
                return None;
            };

            Some(*id)
        }
    }

    #[salsa::tracked(debug)]
    pub struct Modules<'db> {
        #[returns(deref)]
        pub modules: Vec<Module<'db>>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub enum Item<'db> {
        Function(FunctionId<'db>),
        Struct(StructId<'db>),
        Class(ClassId<'db>),
        Trait(TraitId<'db>),
        Enum(EnumId<'db>),
        Use(UseId<'db>),
        Module(Module<'db>),
        Impl(ImplId<'db>),
        Builtin(Builtin),
    }

    #[salsa::tracked(debug)]
    pub struct ItemList<'db> {
        #[returns(deref)]
        pub items: Vec<Item<'db>>,
    }

    impl<'db> Item<'db> {
        pub fn parent(&self, db: &'db dyn salsa::Database) -> Option<Module<'db>> {
            Some(match self {
                Item::Function(item) => item.parent(db),
                Item::Struct(item) => item.parent(db),
                Item::Class(item) => item.parent(db),
                Item::Trait(item) => item.parent(db),
                Item::Enum(item) => item.parent(db),
                Item::Use(item) => item.parent(db),
                Item::Module(item) => return item.parent(db),
                Item::Impl(item) => item.parent(db),
                Item::Builtin(_) => return None,
            })
        }

        pub fn file(&self, db: &'db dyn salsa::Database) -> Option<input::File> {
            Some(match self {
                Item::Function(item) => item.file(db),
                Item::Struct(item) => item.file(db),
                Item::Class(item) => item.file(db),
                Item::Trait(item) => item.file(db),
                Item::Enum(item) => item.file(db),
                Item::Use(item) => item.file(db),
                Item::Module(item) => return item.file(db),
                Item::Impl(item) => item.file(db),
                Item::Builtin(_) => return None,
            })
        }

        pub fn erased(&self, db: &'db dyn salsa::Database) -> Option<ErasedItem<'db>> {
            Some(match self {
                Item::Function(item) => item.0,
                Item::Struct(item) => item.0,
                Item::Class(item) => item.0,
                Item::Trait(item) => item.0,
                Item::Enum(item) => item.0,
                Item::Use(item) => item.0,
                Item::Module(item) => {
                    if let ModuleOrigin::Def(def) = item.origin(db) {
                        def.0
                    } else {
                        return None;
                    }
                }
                Item::Impl(item) => item.0,
                Item::Builtin(_) => return None,
            })
        }

        pub fn name(&self, db: &'db dyn salsa::Database) -> Option<Symbol> {
            match self {
                Item::Function(item) => item.contents(db).name,
                Item::Struct(item) => item.contents(db).name,
                Item::Class(item) => item.contents(db).name,
                Item::Trait(item) => item.contents(db).name,
                Item::Enum(item) => item.contents(db).name,
                Item::Module(item) => Some(item.name(db)),
                Item::Use(_) => None,
                Item::Impl(_) => None,
                Item::Builtin(_) => None,
            }
        }
    }

    #[salsa::interned(debug)]
    pub struct ErasedItem<'db> {
        #[returns(copy)]
        pub id: ErasedAstId,
        #[returns(copy)]
        pub file: input::File,
        #[returns(copy)]
        pub container: ItemContainer<'db>,
    }

    impl<'db> ErasedItem<'db> {
        pub fn as_member(&self, db: &'db dyn salsa::Database) -> Option<Member<'db>> {
            Some(match self.id(db).kind {
                AstIdKind::Field => Member::Field(FieldId(*self)),
                AstIdKind::Variant => Member::Variant(VariantId(*self)),
                AstIdKind::Function => Member::Function(FunctionId(*self)),
                _ => return None,
            })
        }
    }

    #[derive(salsa::SalsaValue, Clone, Copy, PartialEq, Eq, Debug, Hash)]
    pub enum ItemContainer<'db> {
        Module(Module<'db>),
        Class(ClassId<'db>),
        Enum(EnumId<'db>),
        Struct(StructId<'db>),
        Trait(TraitId<'db>),
        Impl(ImplId<'db>),
    }

    impl<'db> ItemContainer<'db> {
        pub fn container(&self, db: &'db dyn salsa::Database) -> Option<Self> {
            Some(match self {
                ItemContainer::Module(item) => return item.container(db),
                ItemContainer::Class(item) => item.container(db),
                ItemContainer::Enum(item) => item.container(db),
                ItemContainer::Struct(item) => item.container(db),
                ItemContainer::Trait(item) => item.container(db),
                ItemContainer::Impl(item) => item.container(db),
            })
        }

        pub fn body_map(&self, db: &'db dyn salsa::Database) -> Option<&'db BodyMap<'db>> {
            Some(match self {
                ItemContainer::Module(_) => return None,
                ItemContainer::Class(item) => &item.contents(db).map,
                ItemContainer::Enum(item) => &item.contents(db).map,
                ItemContainer::Struct(item) => &item.contents(db).map,
                ItemContainer::Trait(item) => &item.contents(db).map,
                ItemContainer::Impl(item) => &item.contents(db).map,
            })
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, salsa::SalsaValue, Hash, Eq)]
    pub enum BodyMapSource<'db> {
        Field(FieldId<'db>),
        Function(FunctionId<'db>),
        Class(ClassId<'db>),
        Trait(TraitId<'db>),
        Struct(StructId<'db>),
        Enum(EnumId<'db>),
        Impl(ImplId<'db>),
        UseItem(UseId<'db>),
    }

    impl<'db> BodyMapSource<'db> {
        pub fn body_map(&self, db: &'db dyn salsa::Database) -> Option<&'db BodyMap<'db>> {
            Some(match self {
                BodyMapSource::Function(item) => &item.contents(db).map,
                BodyMapSource::Struct(item) => &item.contents(db).map,
                BodyMapSource::Enum(item) => &item.contents(db).map,
                BodyMapSource::Impl(item) => &item.contents(db).map,
                BodyMapSource::Class(item) => &item.contents(db).map,
                BodyMapSource::Trait(item) => &item.contents(db).map,
                BodyMapSource::UseItem(item) => &item.contents(db).map,
                BodyMapSource::Field(item) => return item.container(db).body_map(db),
            })
        }
    }

    #[salsa::tracked(debug)]
    pub struct UseTree<'db> {
        #[returns(copy)]
        pub source: BodyMapSource<'db>,
        #[returns(copy)]
        pub kind: UseTreeKind<'db>,
    }

    #[derive(salsa::SalsaValue, PartialEq, Clone, Copy, Hash, Debug, Eq)]
    pub enum UseTreeKind<'db> {
        Path {
            name: Symbol,
            use_tree: UseTree<'db>,
        },
        Super {
            use_tree: UseTree<'db>,
        },
        Root {
            use_tree: UseTree<'db>,
        },
        TreeList(UseTreeList<'db>),
        Name(Symbol),
        SelfUse,
        Global,
    }

    #[salsa::tracked(debug)]
    pub struct UseTreeList<'db> {
        #[returns(deref)]
        pub items: Vec<UseTree<'db>>,
    }

    #[derive(salsa::SalsaValue, PartialEq, Clone, Copy, Hash, Debug, Eq)]
    pub enum Member<'db> {
        Field(FieldId<'db>),
        Variant(VariantId<'db>),
        Function(FunctionId<'db>),
    }

    impl<'db> Member<'db> {
        pub fn erased(&self) -> ErasedItem<'db> {
            match self {
                Member::Field(item) => item.0,
                Member::Variant(item) => item.0,
                Member::Function(item) => item.0,
            }
        }
    }

    #[derive(salsa::SalsaValue, PartialEq, Clone, Copy, Hash, Debug, Eq)]
    pub enum ImplMember<'db> {
        Function(FunctionId<'db>),
    }

    #[salsa::tracked(debug)]
    pub struct MemberList<'db> {
        #[returns(deref)]
        pub members: Vec<Member<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct ImplMemberList<'db> {
        #[returns(deref)]
        pub members: Vec<ImplMember<'db>>,
    }
}

pub use body_items::*;
mod body_items {
    use super::*;
    use crate::common::{BinaryOpKind, LitKind, UnaryOpKind};

    #[derive(Debug, Clone, Copy, PartialEq, salsa::Supertype, Hash, Eq, salsa::SalsaValue)]
    pub enum BodyItem<'db> {
        Expr(Expr<'db>),
        Pat(Pat<'db>),
        Stmt(Stmt<'db>),
        TypeExpr(TypeExpr<'db>),
        ItemTypeExpr(ItemTypeExpr<'db>),
        UseTree(UseTree<'db>),
    }

    impl<'db> BodyItem<'db> {
        pub fn body_source(&self, db: &'db dyn salsa::Database) -> BodyMapSource<'db> {
            match self {
                BodyItem::Expr(item) => item.source(db),
                BodyItem::Pat(item) => item.source(db),
                BodyItem::Stmt(item) => item.source(db),
                BodyItem::TypeExpr(item) => item.source(db),
                BodyItem::ItemTypeExpr(item) => item.source(db),
                BodyItem::UseTree(item) => item.source(db),
            }
        }
    }

    #[salsa::tracked(debug)]
    pub struct CompilerAttribList<'db> {
        #[returns(deref)]
        pub attribs: Vec<CompilerAttrib<'db>>,
    }
    #[salsa::tracked(debug)]
    pub struct CompilerAttrib<'db> {
        #[returns(copy)]
        pub name: Symbol,
        #[returns(deref)]
        pub items: Vec<CompilerAttribItem<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct CompilerAttribItem<'db> {
        #[returns(copy)]
        pub lhs: Option<Expr<'db>>,
        #[returns(copy)]
        pub rhs: Option<Expr<'db>>,
    }

    impl<'db> CompilerAttribList<'db> {
        pub fn find(
            &self,
            db: &'db dyn salsa::Database,
            name: &str,
        ) -> Option<CompilerAttrib<'db>> {
            self.attribs(db)
                .iter()
                .find(|a| a.name(db).value(db) == name)
                .copied()
        }
    }

    #[salsa::tracked(debug)]
    pub struct Expr<'db> {
        #[returns(copy)]
        pub source: BodyMapSource<'db>,
        #[returns(copy)]
        pub kind: ExprKind<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub enum ExprKind<'db> {
        Unit,
        Lit(LitExpr),
        Path(PathExpr<'db>),
        As(AsExpr<'db>),
        Is(IsExpr<'db>),
        IsNot(IsNotExpr<'db>),
        SelfExpr,
        Closure(ClosureExpr<'db>),
        Field(FieldExpr<'db>),
        Method(MethodExpr<'db>),
        Record(RecordExpr<'db>),
        Binary(BinaryExpr<'db>),
        Unary(UnaryExpr<'db>),
        Index(IndexExpr<'db>),
        Call(CallExpr<'db>),
        Block(BlockExpr<'db>),
        Paren(ParenExpr<'db>),
        Return(ReturnExpr<'db>),
        If(IfExpr<'db>),
        Loop(LoopExpr<'db>),
        While(WhileExpr<'db>),
        For(ForExpr<'db>),
        Tuple(TupleExpr<'db>),
        InterpolatedString(InterpolatedStringExpr<'db>),
    }

    #[derive(PartialEq, Eq, Copy, Clone, Debug, salsa::SalsaValue, Hash)]
    pub struct InterpolatedStringExpr<'db> {
        pub parts: InterpolatedStringPartList<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub enum InterpolatedStringPart<'db> {
        String(Symbol),
        Expr(Expr<'db>),
    }

    #[salsa::tracked]
    #[derive(Debug)]
    pub struct InterpolatedStringPartList<'db> {
        pub parts: Vec<InterpolatedStringPart<'db>>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct LitExpr {
        pub kind: LitExprKind,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub enum LitExprKind {
        Float(Symbol),
        Int(i32),
        Bool(bool),
        String(Symbol),
        Nil,
    }

    impl<'db> LitExprKind {
        pub fn from_lit_kind(db: &'db dyn salsa::Database, lit_kind: LitKind<'db>) -> Self {
            match lit_kind {
                LitKind::Float(float) => Self::Float(Symbol::new(db, float)),
                LitKind::Int(int) => Self::Int(int.parse().unwrap()),
                LitKind::String(string) => Self::String(Symbol::new(db, string)),
                LitKind::Bool(bool) => Self::Bool(bool.parse().unwrap()),
                LitKind::Nil => Self::Nil,
            }
        }
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct PathExpr<'db> {
        pub path: Path<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct ParenExpr<'db> {
        pub expr: Expr<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct ReturnExpr<'db> {
        pub expr: Expr<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct AsExpr<'db> {
        pub expr: Expr<'db>,
        pub ty: TypeExpr<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct IsExpr<'db> {
        pub expr: Expr<'db>,
        pub pat: Pat<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct IsNotExpr<'db> {
        pub expr: Expr<'db>,
        pub pat: Pat<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct ClosureExpr<'db> {
        pub params: ClosureParams<'db>,
        pub body: Expr<'db>,
        pub output: Option<TypeExpr<'db>>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct FieldExpr<'db> {
        pub name: Symbol,
        pub expr: Expr<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct MethodExpr<'db> {
        pub expr: Expr<'db>,
        pub name: Symbol,
        pub generic_args: GenericArgs<'db>,
        pub args: Args<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct RecordExpr<'db> {
        pub path: Path<'db>,
        pub fields: RecordFields<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct IndexExpr<'db> {
        pub base: Expr<'db>,
        pub index: Expr<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct BlockExpr<'db> {
        pub stmts: StmtList<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct BinaryExpr<'db> {
        pub lhs: Expr<'db>,
        pub rhs: Expr<'db>,
        pub kind: BinaryOpKind,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct UnaryExpr<'db> {
        pub expr: Expr<'db>,
        pub kind: UnaryOpKind,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct LoopExpr<'db> {
        pub block: Expr<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct WhileExpr<'db> {
        pub cond: Expr<'db>,
        pub block: Expr<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct ForExpr<'db> {
        pub loop_expr: Expr<'db>,
        pub iterable: Expr<'db>,
        pub block: Expr<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct CallExpr<'db> {
        pub func: Expr<'db>,
        pub args: Args<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct TupleExpr<'db> {
        pub exprs: ExprList<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub enum ElseBranch<'db> {
        Block(Expr<'db>),
        If(IfExpr<'db>),
    }

    #[salsa::tracked(debug)]
    pub struct IfExpr<'db> {
        #[returns(copy)]
        pub cond: Expr<'db>,
        #[returns(copy)]
        pub if_branch: Expr<'db>,
        #[returns(copy)]
        pub else_branch: Option<ElseBranch<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct ExprList<'db> {
        #[returns(deref)]
        pub exprs: Vec<Expr<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct ClosureParams<'db> {
        #[returns(deref)]
        pub params: Vec<ClosureParam<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct ClosureParam<'db> {
        #[returns(copy)]
        pub pat: Pat<'db>,
        #[returns(copy)]
        pub ty: Option<TypeExpr<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct RecordFields<'db> {
        #[returns(deref)]
        pub fields: Vec<RecordField<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct RecordField<'db> {
        #[returns(copy)]
        pub name: Symbol,
        #[returns(copy)]
        pub expr: Expr<'db>,
    }

    #[salsa::tracked(debug)]
    pub struct Args<'db> {
        #[returns(deref)]
        pub args: Vec<Arg<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct OptionalArgs<'db> {
        #[returns(deref)]
        pub args: Vec<Option<Arg<'db>>>,
    }

    #[salsa::tracked(debug)]
    pub struct Arg<'db> {
        #[returns(copy)]
        pub kind: ArgKind<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub enum ArgKind<'db> {
        Labeled { label: Symbol, value: Expr<'db> },
        NonLabeled { value: Expr<'db> },
    }

    impl<'db> ArgKind<'db> {
        pub fn value(&self) -> Expr<'db> {
            match self {
                ArgKind::Labeled { value, .. } | ArgKind::NonLabeled { value } => *value,
            }
        }
    }

    #[salsa::tracked(debug)]
    pub struct StmtList<'db> {
        #[returns(deref)]
        pub stmts: Vec<Stmt<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct Stmt<'db> {
        #[returns(copy)]
        pub source: BodyMapSource<'db>,
        #[returns(copy)]
        pub kind: StmtKind<'db>,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub enum StmtKind<'db> {
        Let {
            pat: Pat<'db>,
            ty: Option<TypeExpr<'db>>,
            expr: Expr<'db>,
        },
        Expr {
            expr: Expr<'db>,
            semi: Option<()>,
        },
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub enum PatKind<'db> {
        Path(Path<'db>),
        Name(NamePat),
        Paren(Pat<'db>),
        Tuple(PatList<'db>),
        Wildcard,
    }

    #[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
    pub struct NamePat {
        pub name: Symbol,
        pub is_mut: bool,
    }

    #[salsa::tracked(debug)]
    pub struct PatList<'db> {
        #[returns(deref)]
        pub patterns: Vec<Pat<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct Pat<'db> {
        #[returns(copy)]
        pub source: BodyMapSource<'db>,
        #[returns(copy)]
        pub kind: PatKind<'db>,
    }

    impl<'db> Pat<'db> {
        pub fn name(&self, db: &'db dyn salsa::Database) -> Option<Symbol> {
            if let PatKind::Name(name_pat) = self.kind(db) {
                Some(name_pat.name)
            } else {
                None
            }
        }
    }

    #[salsa::tracked(debug)]
    pub struct TypeExpr<'db> {
        #[returns(copy)]
        pub source: BodyMapSource<'db>,
        #[returns(copy)]
        pub kind: TypeExprKind<'db>,
    }

    impl<'db> TypeExpr<'db> {
        // pub fn location(&self, db: &'db dyn salsa::Database) -> DiagnosticLocation {
        //     DiagnosticLocation::BodyItem {
        //         id: self.id(db).into_hir_id(),
        //         source: self.source(db).body_map(db),
        //     }
        // }
    }

    #[derive(salsa::SalsaValue, Hash, PartialEq, Eq, Clone, Copy, Debug)]
    pub enum TypeExprKind<'db> {
        Unit,
        SelfTy,
        Tuple(TypeExprList<'db>),
        Path(Path<'db>),
        Nilable(TypeExpr<'db>),
        Paren(TypeExpr<'db>),
        Fn {
            params: FnTypeParamList<'db>,
            output: Option<TypeExpr<'db>>,
        },
    }

    #[salsa::tracked(debug)]
    pub struct TypeExprList<'db> {
        #[returns(deref)]
        pub types: Vec<TypeExpr<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct FnTypeParam<'db> {
        #[returns(copy)]
        pub name: Option<Symbol>,
        #[returns(copy)]
        pub ty: Option<TypeExpr<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct FnTypeParamList<'db> {
        #[returns(deref)]
        pub params: Vec<FnTypeParam<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct Path<'db> {
        #[returns(deref)]
        pub segments: Vec<PathSegment<'db>>,
    }

    impl<'db> Path<'db> {
        pub fn as_symbol_list(&self, db: &'db dyn salsa::Database) -> SymbolList {
            SymbolList::new(
                db,
                self.segments(db)
                    .iter()
                    .map(|s| match s.kind(db) {
                        PathSegmentKind::Root => Symbol::new(db, "root"),
                        PathSegmentKind::Super => Symbol::new(db, "super"),
                        PathSegmentKind::Slf => Symbol::new(db, "self"),
                        PathSegmentKind::Symbol(symbol) => symbol,
                    })
                    .collect_vec()
                    .as_slice(),
            )
        }
    }

    #[salsa::tracked(debug)]
    pub struct PathList<'db> {
        #[returns(deref)]
        pub paths: Vec<Path<'db>>,
    }

    #[salsa::tracked(debug)]
    pub struct PathSegment<'db> {
        #[returns(copy)]
        pub kind: PathSegmentKind,
        #[returns(copy)]
        pub args: GenericArgs<'db>,
    }

    impl<'db> PathSegment<'db> {
        pub fn as_symbol(self, db: &'db dyn salsa::Database) -> Option<Symbol> {
            if let PathSegmentKind::Symbol(symbol) = self.kind(db) {
                Some(symbol)
            } else {
                None
            }
        }
    }

    #[derive(salsa::SalsaValue, Hash, PartialEq, Eq, Clone, Copy, Debug)]
    pub enum PathSegmentKind {
        Root,
        Super,
        Slf, // self::blabla
        Symbol(Symbol),
    }

    #[salsa::tracked(debug)]
    pub struct GenericArgs<'db> {
        #[returns(deref)]
        pub generic_args: Vec<Option<TypeExpr<'db>>>,
    }
    #[salsa::tracked(debug)]
    pub struct ItemTypeExpr<'db> {
        #[returns(copy)]
        pub kind: ItemTypeExprKind<'db>,
    }

    #[salsa::tracked]
    impl<'db> ItemTypeExpr<'db> {
        #[salsa::tracked(returns(copy))]
        pub fn source(self, db: &'db dyn salsa::Database) -> BodyMapSource<'db> {
            match self.kind(db) {
                ItemTypeExprKind::TypeExpr(type_expr) => type_expr.source(db),
                ItemTypeExprKind::Struct(item) => BodyMapSource::Struct(item),
                ItemTypeExprKind::Enum(item) => BodyMapSource::Enum(item),
                ItemTypeExprKind::Class(item) => BodyMapSource::Class(item),
            }
        }
    }

    #[derive(salsa::SalsaValue, Hash, PartialEq, Eq, Clone, Copy, Debug)]
    pub enum ItemTypeExprKind<'db> {
        TypeExpr(TypeExpr<'db>),
        Struct(StructId<'db>),
        Enum(EnumId<'db>),
        Class(ClassId<'db>),
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
pub enum Visibility {
    Private,
    Public,
    Super,
}

impl Visibility {
    pub fn stringify(&self) -> &str {
        match self {
            Visibility::Private => "",
            Visibility::Public => "pub ",
            Visibility::Super => "super ",
        }
    }
}

#[salsa::tracked(debug)]
pub struct Generics<'db> {
    #[returns(deref)]
    pub params: Vec<GenericParam<'db>>,
}

#[salsa::tracked(debug)]
pub struct GenericParam<'db> {
    #[returns(copy)]
    pub ident: Symbol,
    #[returns(deref)]
    pub bounds: Vec<TypeExpr<'db>>,
}

#[derive(salsa::SalsaValue, PartialEq, Clone, Copy, Hash, Debug, Eq)]
pub enum Builtin {
    Any,
    Never,
    Bool,
    Number,
    String,
    Function,
    Table,
}

impl Builtin {
    pub fn name(self, db: &dyn salsa::Database) -> Symbol {
        Symbol::new(
            db,
            match self {
                Builtin::Any => "Any",
                Builtin::Never => "Never",
                Builtin::Bool => "Bool",
                Builtin::Number => "Number",
                Builtin::String => "String",
                Builtin::Function => "Function",
                Builtin::Table => "Table",
            },
        )
    }

    pub fn visibility(self) -> Visibility {
        Visibility::Public
    }
}
