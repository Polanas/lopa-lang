use itertools::Itertools;

use crate::{
    compiler::{self, TypeMap},
    hir::{self, Builtin, Symbol},
};

#[salsa::interned(debug)]
pub struct Path<'db> {
    #[returns(deref)]
    pub segments: Vec<PathSegment<'db>>,
}

#[salsa::interned(debug)]
pub struct PathSegment<'db> {
    #[returns(copy)]
    pub ident: Symbol,
    #[returns(copy)]
    pub generics: TypeList<'db>,
}

#[salsa::interned(debug)]
pub struct Type<'db> {
    #[returns(copy)]
    pub kind: TypeKind<'db>,
}

impl<'db> Type<'db> {
    pub fn is_unknown(&self, db: &'db dyn salsa::Database) -> bool {
        match self.kind(db) {
            TypeKind::Unknown => true,
            TypeKind::Nilable(ty) if matches!(ty.kind(db), TypeKind::Unknown) => true,
            _ => false,
        }
    }

    pub fn builtin(db: &'db dyn salsa::Database, kind: Builtin) -> Self {
        Self::new(db, TypeKind::Builtin(kind))
    }

    pub fn unknown(db: &'db dyn salsa::Database) -> Self {
        Self::new(db, TypeKind::Unknown)
    }

    pub fn unit(db: &'db dyn salsa::Database) -> Self {
        Self::new(db, TypeKind::Unit)
    }

    pub fn nilable(db: &'db dyn salsa::Database, ty: Self) -> Self {
        Self::new(db, TypeKind::nilable(db, ty))
    }

    pub fn is_nilable(&self, db: &'db dyn salsa::Database) -> bool {
        matches!(self.kind(db), TypeKind::Nilable(_)) //should Unit also be nilable?
    }
}
#[salsa::tracked]
impl<'db> Type<'db> {
    #[salsa::tracked(returns(copy))]
    pub fn stringify(self, db: &'db dyn salsa::Database) -> Symbol {
        match self.kind(db) {
            TypeKind::Unknown => Symbol::new(db, "unknown"),
            TypeKind::Unit => Symbol::new(db, "()"),
            TypeKind::Generic(symbol) => symbol,
            TypeKind::Builtin(builtin) => Symbol::new(
                db,
                match builtin {
                    Builtin::String => "String",
                    Builtin::Bool => "Bool",
                    Builtin::Any => "Any",
                    Builtin::Never => "Never",
                    Builtin::Number => "Number",
                    Builtin::Function => "Function",
                    Builtin::Table => "Table",
                },
            ),
            TypeKind::Struct { value, generics } => Symbol::new(
                db,
                format!(
                    "struct {}",
                    value.name(db).map(|n| n.value(db)).unwrap_or_else(|| "")
                ),
            ),
            TypeKind::Enum { value, generics } => Symbol::new(
                db,
                format!(
                    "enum {}",
                    value.name(db).map(|n| n.value(db)).unwrap_or_else(|| "")
                ),
            ),
            TypeKind::Trait { value, generics } => Symbol::new(
                db,
                format!(
                    "trait {}",
                    value.name(db).map(|n| n.value(db)).unwrap_or_else(|| "")
                ),
            ),
            TypeKind::Class { value, generics } => Symbol::new(
                db,
                format!(
                    "class {}",
                    value.name(db).map(|n| n.value(db)).unwrap_or_else(|| "")
                ),
            ),
            TypeKind::Function { value, generics } => {
                // let output = value.contents(db).output.map(|o| o. ).unwrap_or_else(|| Symbol::new(db, ""));
                todo!()
            }
            TypeKind::BareFn(bare_fn) => todo!(),
            TypeKind::Tuple(type_list) => todo!(),
            TypeKind::Nilable(ty) => Symbol::new(db, format!("{}?", ty.stringify(db).value(db))),
        }
    }
}

#[derive(salsa::SalsaValue, Hash, PartialEq, Eq, Clone, Copy, Debug)]
pub enum TypeKind<'db> {
    Unknown,
    Unit,
    Generic(Symbol),
    Builtin(Builtin),
    Struct {
        value: hir::StructId<'db>,
        generics: TypeList<'db>,
    },
    Enum {
        value: hir::EnumId<'db>,
        generics: TypeList<'db>,
    },
    Trait {
        value: hir::TraitId<'db>,
        generics: TypeList<'db>,
    },
    Class {
        value: hir::ClassId<'db>,
        generics: TypeList<'db>,
    },
    Function {
        value: hir::FunctionId<'db>,
        generics: TypeList<'db>,
    },
    BareFn(BareFn<'db>),
    Tuple(TypeList<'db>),
    Nilable(Type<'db>),
}

impl<'db> TypeKind<'db> {
    pub fn nilable(db: &'db dyn salsa::Database, ty: Type<'db>) -> Self {
        match ty.kind(db) {
            kind @ Self::Nilable(_) => kind,
            _ => Self::Nilable(ty),
        }
    }

    pub fn to_type(self, db: &'db dyn salsa::Database) -> Type {
        Type::new(db, self)
    }
}

#[derive(salsa::SalsaValue, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arg<'db> {
    Labeled {
        label: Symbol,
        value: hir::Expr<'db>,
        ty: Type<'db>,
    },
    NonLabeled {
        value: hir::Expr<'db>,
        ty: Type<'db>,
    },
}

#[salsa::interned(debug)]
pub struct BareFn<'db> {
    #[returns(copy)]
    pub params: BareFnParams<'db>,
    #[returns(copy)]
    pub output: Type<'db>,
}

#[salsa::interned(debug)]
pub struct BareFnParams<'db> {
    #[returns(deref)]
    pub params: Vec<BareFnParam<'db>>,
}

#[salsa::interned(debug)]
pub struct BareFnParam<'db> {
    #[returns(copy)]
    pub name: Option<Symbol>,
    #[returns(copy)]
    pub ty: Type<'db>,
}

#[salsa::interned(debug)]
pub struct TypeList<'db> {
    #[returns(deref)]
    pub types: Vec<Type<'db>>,
}

impl<'db> TypeList<'db> {
    pub fn empty(db: &'db dyn salsa::Database) -> Self {
        Self::new(db, [])
    }

    pub fn from_generics(db: &'db dyn salsa::Database, generics: Generics<'db>) -> Self {
        if generics.params(db).is_empty() {
            return Self::new(db, []);
        }

        Self::new(
            db,
            generics
                .params(db)
                .iter()
                .map(|p| Type::new(db, TypeKind::Generic(p.name(db))))
                .collect_vec(),
        )
    }
}

#[salsa::interned(debug)]
pub struct Generics<'db> {
    #[returns(deref)]
    pub params: Vec<GenericParam<'db>>,
}

impl<'db> Generics<'db> {
    pub fn empty(db: &'db dyn salsa::Database) -> Self {
        Self::new(db, [])
    }

    pub fn param(&self, db: &'db dyn salsa::Database, name: Symbol) -> Option<&GenericParam<'db>> {
        self.params(db).iter().find(|p| p.name(db) == name)
    }
}

#[salsa::interned(debug)]
pub struct GenericParam<'db> {
    #[returns(copy)]
    pub name: Symbol,
    #[returns(copy)]
    pub bounds: TypeList<'db>,
}

#[salsa::interned(debug)]
pub struct FnParam<'db> {
    #[returns(copy)]
    pub kind: FnParamKind<'db>,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
pub enum FnParamKind<'db> {
    Slf(Type<'db>),
    Pat(Type<'db>),
}

impl<'db> FnParamKind<'db> {
    pub fn ty(self) -> Type<'db> {
        match self {
            FnParamKind::Slf(ty) => ty,
            FnParamKind::Pat(ty) => ty,
        }
    }
}

#[salsa::interned(debug)]
pub struct FnParams<'db> {
    #[returns(deref)]
    pub params: Vec<FnParam<'db>>,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug, salsa::SalsaValue, Hash)]
pub enum ImplTypes<'db> {
    Inherent(Type<'db>),
    Trait {
        trait_ty: Type<'db>,
        impl_ty: Type<'db>,
    },
}

impl<'db> ImplTypes<'db> {
    pub fn impl_ty(self) -> Type<'db> {
        match self {
            ImplTypes::Inherent(ty) => ty,
            ImplTypes::Trait { impl_ty, .. } => impl_ty,
        }
    }
}

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue)]
pub struct FunctionTypeBodyContents<'db> {
    pub type_map: TypeMap<'db>,
}

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue)]
pub struct ImplTypeContents<'db> {
    pub types: ImplTypes<'db>,
    pub diagnostics: Vec<compiler::Diagnostic<'db>>,
}

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue)]
pub struct FunctionTypeContents<'db> {
    pub type_map: TypeMap<'db>,
    pub params: FnParams<'db>,
    pub output: Type<'db>,
}

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue)]
pub struct StructTypeContents<'db> {
    pub member_types: TypeList<'db>,
    pub diagnostics: Vec<compiler::Diagnostic<'db>>,
}

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue)]
pub struct EnumTypeContents<'db> {
    pub member_types: TypeList<'db>,
    pub diagnostics: Vec<compiler::Diagnostic<'db>>,
}

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue)]
pub struct ClassTypeContents<'db> {
    pub member_types: TypeList<'db>,
    pub diagnostics: Vec<compiler::Diagnostic<'db>>,
}

#[derive(PartialEq, Eq, Clone, Debug, salsa::SalsaValue)]
pub struct TraitTypeContents<'db> {
    pub member_types: TypeList<'db>,
    pub diagnostics: Vec<compiler::Diagnostic<'db>>,
}

// #[salsa::tracked]
// impl<'db> hir::Function<'db> {
//     #[salsa::tracked]
//     pub fn params(self, db: &'db dyn salsa::Database) -> FnParams<'db> {
//         // let mut params = vec![];
//         todo!()
//     }
// }
