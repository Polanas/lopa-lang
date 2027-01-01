use itertools::Itertools;
use std::{collections::VecDeque, sync::Arc};

use crate::compiler::{Diagnostic, DiagnosticKind, DiagnosticLocation};
use crate::hir::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
pub struct TypeModuleDef<'db> {
    pub kind: TypeModuleDefKind<'db>,
    pub visibility: Visibility,
}

impl<'db> TypeModuleDef<'db> {
    pub fn with_visibility(self, visibility: Visibility) -> Self {
        Self {
            visibility,
            kind: self.kind,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
pub enum TypeModuleDefKind<'db> {
    Struct(StructId<'db>),
    Class(ClassId<'db>),
    Trait(TraitId<'db>),
    Enum(EnumId<'db>),
    Module(Module<'db>),
    Builtin(Builtin),
}

impl<'db> TypeModuleDefKind<'db> {
    pub fn parent(&self, db: &'db dyn salsa::Database) -> Option<Module<'db>> {
        Some(match self {
            Self::Struct(item) => item.parent(db),
            Self::Class(item) => item.parent(db),
            Self::Trait(item) => item.parent(db),
            Self::Enum(item) => item.parent(db),
            Self::Module(item) => return item.parent(db),
            Self::Builtin(_) => return None,
        })
    }

    pub fn name(&self, db: &'db dyn salsa::Database) -> Option<Symbol> {
        match self {
            Self::Struct(item) => item.contents(db).name,
            Self::Class(item) => item.contents(db).name,
            Self::Trait(item) => item.contents(db).name,
            Self::Enum(item) => item.contents(db).name,
            Self::Module(item) => Some(item.name(db)),
            Self::Builtin(builtin) => Some(builtin.name(db)),
        }
    }

    pub fn location(&self, _db: &'db dyn salsa::Database) -> DiagnosticLocation<'db> {
        match self {
            Self::Struct(item) => DiagnosticLocation::Item(Item::Struct(*item)),
            Self::Class(item) => DiagnosticLocation::Item(Item::Class(*item)),
            Self::Trait(item) => DiagnosticLocation::Item(Item::Trait(*item)),
            Self::Enum(item) => DiagnosticLocation::Item(Item::Enum(*item)),
            Self::Module(item) => DiagnosticLocation::Item(Item::Module(*item)),
            Self::Builtin(_) => unreachable!(),
        }
    }

    pub fn visibility(&self, db: &'db dyn salsa::Database) -> Visibility {
        match self {
            Self::Struct(item) => item.contents(db).visibility,
            Self::Class(item) => item.contents(db).visibility,
            Self::Trait(item) => item.contents(db).visibility,
            Self::Enum(item) => item.contents(db).visibility,
            Self::Module(item) => item.visibility(db),
            Self::Builtin(builtin) => builtin.visibility(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
pub struct ValueModuleDef<'db> {
    pub visibility: Visibility,
    pub kind: ValueModuleDefKind<'db>,
}

impl<'db> ValueModuleDef<'db> {
    pub fn with_visibility(self, visibility: Visibility) -> Self {
        Self {
            visibility,
            kind: self.kind,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, salsa::SalsaValue)]
pub enum ValueModuleDefKind<'db> {
    Function(FunctionId<'db>),
}

impl<'db> ValueModuleDefKind<'db> {
    pub fn name(&self, db: &'db dyn salsa::Database) -> Option<Symbol> {
        match self {
            ValueModuleDefKind::Function(item) => item.contents(db).name,
        }
    }

    pub fn location(&self, _db: &'db dyn salsa::Database) -> DiagnosticLocation<'db> {
        match self {
            ValueModuleDefKind::Function(item) => DiagnosticLocation::Item(Item::Function(*item)),
        }
    }

    pub fn visibility(&self, db: &'db dyn salsa::Database) -> Visibility {
        match self {
            ValueModuleDefKind::Function(item) => item.contents(db).visibility,
        }
    }

    pub fn parent(&self, db: &'db dyn salsa::Database) -> Module<'db> {
        match self {
            ValueModuleDefKind::Function(item) => item.parent(db),
        }
    }
}

#[derive(salsa::SalsaValue, Clone, Debug, PartialEq, Default)]
pub struct DefMap<'db> {
    pub scopes: indexmap::IndexMap<Module<'db>, Arc<ResolvedModuleScope<'db>>>,
}
impl<'db> DefMap<'db> {
    pub fn scope(&self, module: Module<'db>) -> &ResolvedModuleScope<'db> {
        self.scopes.get(&module).unwrap()
    }
}

#[derive(salsa::SalsaValue, Clone, Copy, Debug, PartialEq)]
pub enum ResolvedDef<T> {
    Def(T),
    Ambiguous,
}

#[derive(salsa::SalsaValue, Clone, Debug, PartialEq, Default)]
pub struct ResolvedModuleScope<'db> {
    pub values: indexmap::IndexMap<Symbol, ResolvedDef<ValueModuleDef<'db>>>,
    pub types: indexmap::IndexMap<Symbol, ResolvedDef<TypeModuleDef<'db>>>,
    pub diagnostics: Vec<Diagnostic<'db>>,
    global_imports: Vec<Import<'db>>,
}

impl<'db> PartialEq<ValueModuleDef<'db>> for ResolvedDef<ValueModuleDef<'db>> {
    fn eq(&self, other: &ValueModuleDef<'db>) -> bool {
        match self {
            ResolvedDef::Def(def) => *def == *other,
            ResolvedDef::Ambiguous => false,
        }
    }
}

impl<'db> PartialEq<TypeModuleDef<'db>> for ResolvedDef<TypeModuleDef<'db>> {
    fn eq(&self, other: &TypeModuleDef<'db>) -> bool {
        match self {
            ResolvedDef::Def(def) => *def == *other,
            ResolvedDef::Ambiguous => false,
        }
    }
}

impl<'db> ResolvedModuleScope<'db> {
    pub fn resolve_type(
        &self,
        db: &'db dyn salsa::Database,
        name: Symbol,
    ) -> Result<TypeModuleDef<'db>, String> {
        let ty = self.types.get(&name);
        if let Some(ty) = ty {
            match ty {
                ResolvedDef::Def(ty) => Ok(*ty),
                ResolvedDef::Ambiguous => Err(format!(
                    "the name `{}` is ambigous due to global imports",
                    name.value(db)
                )),
            }
        } else {
            Err(format!("could not find `{}` in this scope", name.value(db)))
        }
    }

    pub fn resolve_value(
        &self,
        db: &'db dyn salsa::Database,
        name: Symbol,
    ) -> Result<ValueModuleDef<'db>, String> {
        let value = self.values.get(&name);
        if let Some(value) = value {
            match value {
                ResolvedDef::Def(value) => Ok(*value),
                ResolvedDef::Ambiguous => Err(format!(
                    "the name `{}` is ambigous due to global imports",
                    name.value(db)
                )),
            }
        } else {
            Err(format!("could not find `{}` in this scope", name.value(db)))
        }
    }

    fn insert_value(
        &mut self,
        db: &'db dyn salsa::Database,
        name: Symbol,
        value: ValueModuleDef<'db>,
    ) {
        if let Some(old) = self.values.get(&name)
            && *old != value
        {
            self.diagnostics.push(Diagnostic {
                message: format!("the name `{}` is defined multiple times", name.value(db)),
                location: value.kind.location(db),
                kind: DiagnosticKind::ModuleError,
            });
            return;
        }
        // if let Some(visibility) = visibility
        //     && visibility != Visibility::Private
        //     && value.visibility(db) != Visibility::Public
        // {
        //     self.diagnostics.push(Diagnostic {
        //         message: format!(
        //             "item `{}` is not `@pub` and cannot be re-exported",
        //             name.value(db)
        //         ),
        //         location,
        //         kind: DiagnosticKind::ModuleError,
        //     });
        // }
        self.values.insert(name, ResolvedDef::Def(value));
    }

    fn insert_type(&mut self, db: &'db dyn salsa::Database, name: Symbol, ty: TypeModuleDef<'db>) {
        if let Some(old) = self.types.get(&name)
            && *old != ty
        {
            self.diagnostics.push(Diagnostic {
                message: format!("the name `{}` is defined multiple times", name.value(db)),
                location: ty.kind.location(db),
                kind: DiagnosticKind::ModuleError,
            });
            return;
        }

        // if let Some(visibility) = visibility
        //     && visibility != Visibility::Private
        //     && ty.visibility(db) != Visibility::Public
        // {
        //     self.diagnostics.push(Diagnostic {
        //         message: format!(
        //             "item `{}` is not `@pub` and cannot be re-exported",
        //             name.value(db)
        //         ),
        //         location,
        //         kind: DiagnosticKind::ModuleError,
        //     });
        // }
        self.types.insert(name, ResolvedDef::Def(ty));
    }

    fn insert_global_value(&mut self, name: Symbol, value: ValueModuleDef<'db>) {
        if let Some(&old) = self.values.get(&name) {
            match old {
                ResolvedDef::Def { .. } => {}
                ResolvedDef::Ambiguous => {
                    *self.values.get_mut(&name).unwrap() = ResolvedDef::Ambiguous;
                }
            }
            return;
        }
        self.values.insert(name, ResolvedDef::Def(value));
    }

    fn insert_global_type(&mut self, name: Symbol, ty: TypeModuleDef<'db>) {
        if let Some(&old) = self.types.get(&name) {
            match old {
                ResolvedDef::Def { .. } => {}
                ResolvedDef::Ambiguous => {
                    *self.types.get_mut(&name).unwrap() = ResolvedDef::Ambiguous;
                }
            }
            return;
        }
        self.types.insert(name, ResolvedDef::Def(ty));
    }

    fn insert_global_import(&mut self, import: Import<'db>) {
        if !self.global_imports.contains(&import) {
            self.global_imports.push(import);
        }
    }
}

#[derive(salsa::SalsaValue, Clone, Copy, PartialEq, Eq, Debug)]
struct Import<'db> {
    module: Module<'db>,
    parent: Module<'db>,
    use_tree: UseTree<'db>,
    use_item: UseId<'db>,
}

impl<'db> Import<'db> {
    fn location(self, _db: &'db dyn salsa::Database) -> DiagnosticLocation<'db> {
        DiagnosticLocation::BodyItem {
            item: BodyItem::UseTree(self.use_tree),
        }
    }

    fn is_re_export(&self, db: &'db dyn salsa::Database) -> bool {
        self.use_item.contents(db).visibility != Visibility::Private
    }
}

pub struct DefMapCtx<'db> {
    def_map: DefMap<'db>,
    mod_tree: &'db ModuleTree<'db>,
    krate: input::Crate,
    db: &'db dyn salsa::Database,
    work_list: VecDeque<Import<'db>>,
    scopes: indexmap::IndexMap<Module<'db>, ResolvedModuleScope<'db>>,
}

#[derive(Debug, Hash, Clone, Copy, PartialEq, Eq, salsa::SalsaValue)]
enum ScopeEntry<'db> {
    Value(ValueModuleDef<'db>),
    Type(TypeModuleDef<'db>),
}

impl<'db> ScopeEntry<'db> {
    pub fn visibility(&self) -> Visibility {
        match self {
            ScopeEntry::Value(value) => value.visibility,
            ScopeEntry::Type(ty) => ty.visibility,
        }
    }

    pub fn is_re_exportable(&self) -> bool {
        self.visibility() == Visibility::Public
    }

    pub fn parent(&self, db: &'db dyn salsa::Database) -> Option<Module<'db>> {
        Some(match self {
            ScopeEntry::Value(value) => value.kind.parent(db),
            ScopeEntry::Type(ty) => return ty.kind.parent(db),
        })
    }
}

pub fn visit_module_tree<'db, S>(
    db: &'db dyn salsa::Database,
    this: &mut S,
    root: input::Root,
    mut f: impl FnMut(&mut S, Module<'db>),
) {
    let root = root.root_module(db).unwrap();
    visit_module(db, this, root, &mut f);
}

fn visit_module<'db, S, F: FnMut(&mut S, Module<'db>)>(
    db: &'db dyn salsa::Database,
    this: &mut S,
    module: Module<'db>,
    f: &mut F,
) {
    f(this, module);
    for item in module.items(db).items(db) {
        if let Item::Module(module) = item {
            visit_module(db, this, *module, f);
        }
    }
}

impl<'db> DefMapCtx<'db> {
    //I call it the first rule of functions,
    //which is, functions should be small.
    //And the second rule: they should be *smaller than that*
    fn def_map(mut self) -> DefMap<'db> {
        self.collect_defs();
        self.resolve_tree();
        self.collect_global_imports();
        self.report_errors();
        DefMap {
            scopes: self
                .scopes
                .into_iter()
                .map(|(k, v)| (k, Arc::new(v)))
                .collect(),
        }
    }

    fn resolve_tree(&mut self) {
        loop {
            let mut old_work_list = std::mem::take(&mut self.work_list);
            let mut progress = false;
            while let Some(import) = old_work_list.pop_front() {
                match import.use_tree.kind(self.db) {
                    UseTreeKind::TreeList(list) => {
                        for &use_tree in list.items(self.db) {
                            progress = true;
                            self.work_list.push_back(Import { use_tree, ..import });
                        }
                    }
                    UseTreeKind::Path { name, use_tree } => {
                        let Some(items) = self.resolve_name(import.parent, name) else {
                            self.work_list.push_back(import);
                            continue;
                        };
                        let modules = items
                            .into_iter()
                            .filter_map(|i| match i {
                                ScopeEntry::Type(TypeModuleDef {
                                    kind: TypeModuleDefKind::Module(m),
                                    ..
                                }) => Some(m),
                                _ => None,
                            })
                            .collect_vec();

                        match modules.as_slice() {
                            [module] => {
                                // if module.visibility(self.db) == Visibility::Private
                                //     || (module.visibility(self.db) == Visibility::Super
                                //         && Some(import.module) != module.parent(self.db))
                                // {
                                //     self.scopes
                                //         .get_mut(&import.module)
                                //         .unwrap()
                                //         .diagnostics
                                //         .push(Diagnostic {
                                //             message: format!(
                                //                 "`{}` is private",
                                //                 name.value(self.db)
                                //             ),
                                //             location: import.location(self.db),
                                //             kind: DiagnosticKind::ModuleError,
                                //         });
                                //     continue;
                                // }
                                progress = true;
                                self.work_list.push_back(Import {
                                    parent: *module,
                                    use_tree,
                                    ..import
                                });
                            }
                            [_, ..] | [] => {
                                self.work_list.push_back(import);
                                continue;
                            }
                        }
                    }
                    UseTreeKind::Super { use_tree } => {
                        let Some(parent) = import.module.parent(self.db) else {
                            self.scopes
                                .get_mut(&import.module)
                                .unwrap()
                                .diagnostics
                                .push(Diagnostic {
                                    message: "too many leading `super` keywords".to_string(),
                                    location: import.location(self.db),
                                    kind: DiagnosticKind::ModuleError,
                                });
                            continue;
                        };
                        progress = true;
                        self.work_list.push_back(Import {
                            parent,
                            use_tree,
                            ..import
                        });
                    }
                    UseTreeKind::Root { use_tree } => {
                        let Some(root_module) =
                            self.krate.fs_root(self.db).unwrap().root_module(self.db)
                        else {
                            continue;
                        };
                        progress = true;
                        self.work_list.push_back(Import {
                            parent: root_module,
                            use_tree,
                            ..import
                        });
                    }
                    UseTreeKind::Name(symbol) => {
                        let Some(entries) = self.resolve_name(import.parent, symbol) else {
                            self.work_list.push_back(import);
                            continue;
                        };

                        match entries.as_slice() {
                            [entry] => {
                                if !entry.is_re_exportable() && import.is_re_export(self.db) {
                                    self.scopes
                                            .get_mut(&import.module)
                                            .unwrap()
                                            .diagnostics
                                            .push(Diagnostic {
                                                message: format!("`{}` is not marked as `pub`, so it cannot be re-exported", symbol.value(self.db)),
                                                location: import.location(self.db),
                                                kind: DiagnosticKind::ModuleError,
                                            });
                                    continue;
                                }
                                // if entry.visibility() == Visibility::Private
                                //     || (entry.visibility() == Visibility::Super
                                //         && Some(import.module) != entry.parent(self.db))
                                // {
                                //     self.scopes
                                //         .get_mut(&import.module)
                                //         .unwrap()
                                //         .diagnostics
                                //         .push(Diagnostic {
                                //             message: format!(
                                //                 "`{}` is private",
                                //                 symbol.value(self.db)
                                //             ),
                                //             location: import.location(self.db),
                                //             kind: DiagnosticKind::ModuleError,
                                //         });
                                //     continue;
                                // }
                                progress = true;
                                match entry {
                                    ScopeEntry::Value(value) => self
                                        .scopes
                                        .get_mut(&import.module)
                                        .unwrap()
                                        .insert_value(self.db, symbol, *value),
                                    ScopeEntry::Type(ty) => self
                                        .scopes
                                        .get_mut(&import.module)
                                        .unwrap()
                                        .insert_type(self.db, symbol, *ty),
                                };
                            }
                            [
                                ty_entry @ ScopeEntry::Type(ty),
                                value_entry @ ScopeEntry::Value(value),
                            ]
                            | [
                                value_entry @ ScopeEntry::Value(value),
                                ty_entry @ ScopeEntry::Type(ty),
                            ] => {
                                if !(ty_entry.is_re_exportable() || value_entry.is_re_exportable())
                                    && import.is_re_export(self.db)
                                {
                                    self.work_list.push_back(import);
                                    continue;
                                }
                                progress = true;
                                self.scopes
                                    .get_mut(&import.module)
                                    .unwrap()
                                    .insert_value(self.db, symbol, *value);
                                self.scopes
                                    .get_mut(&import.module)
                                    .unwrap()
                                    .insert_type(self.db, symbol, *ty);
                            }
                            _ => {
                                self.work_list.push_back(import);
                                continue;
                            }
                        }
                    }
                    UseTreeKind::Global => {
                        progress = true;
                        self.scopes
                            .get_mut(&import.module)
                            .unwrap()
                            .insert_global_import(import);
                    }
                    UseTreeKind::SelfUse => {
                        progress = true;
                        self.scopes.get_mut(&import.module).unwrap().insert_type(
                            self.db,
                            import.parent.name(self.db),
                            TypeModuleDef {
                                kind: TypeModuleDefKind::Module(import.parent),
                                visibility: import.use_item.visibility(self.db),
                            },
                        );
                    }
                }
            }
            if !progress {
                break;
            }
        }
    }

    fn report_errors(&mut self) {
        while let Some(import) = self.work_list.pop_front() {
            match import.use_tree.kind(self.db) {
                UseTreeKind::Path { name, .. } => {
                    let Some(items) = self.resolve_name(import.module, name) else {
                        self.scopes
                            .get_mut(&import.module)
                            .unwrap()
                            .diagnostics
                            .push(Diagnostic {
                                message: format!("unresolved import `{}`", name.value(self.db)),
                                location: import.location(self.db),
                                kind: DiagnosticKind::ModuleError,
                            });
                        continue;
                    };
                    let modules = items
                        .into_iter()
                        .filter_map(|i| match i {
                            ScopeEntry::Type(TypeModuleDef {
                                kind: TypeModuleDefKind::Module(m),
                                ..
                            }) => Some(m),
                            _ => None,
                        })
                        .collect_vec();
                    match modules.as_slice() {
                        [] => {
                            self.scopes
                                .get_mut(&import.module)
                                .unwrap()
                                .diagnostics
                                .push(Diagnostic {
                                    message: format!("unresolved import `{}`", name.value(self.db)),
                                    location: import.location(self.db),
                                    kind: DiagnosticKind::ModuleError,
                                });
                        }
                        [_, ..] => {
                            self.scopes
                                .get_mut(&import.module)
                                .unwrap()
                                .diagnostics
                                .push(Diagnostic {
                                    message: format!(
                                        "name `{}` is defined multiple times",
                                        name.value(self.db)
                                    ),
                                    location: import.location(self.db),
                                    kind: DiagnosticKind::ModuleError,
                                });
                        }
                    }
                }
                UseTreeKind::Name(name) => {
                    let Some(entries) = self.resolve_name(import.module, name) else {
                        self.scopes
                            .get_mut(&import.module)
                            .unwrap()
                            .diagnostics
                            .push(Diagnostic {
                                message: format!("unresolved import `{}`", name.value(self.db)),
                                location: import.location(self.db),
                                kind: DiagnosticKind::ModuleError,
                            });
                        continue;
                    };
                    match entries.as_slice() {
                        [] => {
                            self.scopes
                                .get_mut(&import.module)
                                .unwrap()
                                .diagnostics
                                .push(Diagnostic {
                                    message: format!("unresolved import `{}`", name.value(self.db)),
                                    location: import.location(self.db),
                                    kind: DiagnosticKind::ModuleError,
                                });
                        }
                        [_, ..] => {
                            self.scopes
                                .get_mut(&import.module)
                                .unwrap()
                                .diagnostics
                                .push(Diagnostic {
                                    message: format!(
                                        "name `{}` is defined multiple times",
                                        name.value(self.db)
                                    ),
                                    location: import.location(self.db),
                                    kind: DiagnosticKind::ModuleError,
                                });
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn resolve_name(&self, module: Module<'db>, name: Symbol) -> Option<Vec<ScopeEntry<'db>>> {
        let mut items = vec![];

        let scope = self.scopes.get(&module)?;

        if let Some(ResolvedDef::Def(value)) = scope.values.get(&name) {
            items.push(ScopeEntry::Value(*value))
        }
        if let Some(ResolvedDef::Def(ty)) = scope.types.get(&name) {
            items.push(ScopeEntry::Type(*ty))
        }

        for global_import in scope.global_imports.iter() {
            items.extend(
                self.resolve_name(global_import.parent, name)
                    .into_iter()
                    .flatten(),
            );
        }

        if items.is_empty() { None } else { Some(items) }
    }

    fn collect_global_imports(&mut self) {
        let mut work_list = vec![];

        visit_module_tree(
            self.db,
            self,
            self.krate.fs_root(self.db).unwrap(),
            |this, module| {
                let scope = this.scopes.get(&module).unwrap();
                for &global_import in scope.global_imports.iter() {
                    work_list.push(global_import);
                }
            },
        );

        for item in work_list.into_iter() {
            let [Some(module_scope), Some(parent_scope)] =
                self.scopes.get_disjoint_mut([&item.module, &item.parent])
            else {
                continue;
            };
            parent_scope
                .types
                .iter()
                .filter_map(|(&name, &def)| {
                    if let ResolvedDef::Def(def) = def
                        && matches!(def.visibility, Visibility::Public)
                    {
                        Some((name, def))
                    } else {
                        None
                    }
                })
                .for_each(|(name, def)| module_scope.insert_type(self.db, name, def));

            parent_scope
                .values
                .iter()
                .filter_map(|(&name, &def)| {
                    if let ResolvedDef::Def(def) = def
                        && matches!(def.visibility, Visibility::Public)
                    {
                        Some((name, def))
                    } else {
                        None
                    }
                })
                .for_each(|(name, def)| module_scope.insert_value(self.db, name, def));
        }
    }

    fn collect_defs(&mut self) {
        visit_module_tree(
            self.db,
            self,
            self.krate.fs_root(self.db).unwrap(),
            |this, module| {
                let mut scopes = ResolvedModuleScope::default();
                // for item in this.root.builtins() {
                //     scopes.types.insert(
                //         item.name(this.db),
                //         ResolvedDef::Def(TypeModuleDef {
                //             kind: TypeModuleDefKind::Builtin(item),
                //             visibility: Visibility::Public,
                //         }),
                //     );
                // }
                for item in module.items(this.db).items(this.db) {
                    match item {
                        Item::Function(item) => {
                            if !matches!(item.container(self.db), ItemContainer::Module(_)) {
                                continue;
                            }
                            let Some(name) = item.name(this.db) else {
                                continue;
                            };
                            scopes.insert_value(
                                this.db,
                                name,
                                ValueModuleDef {
                                    kind: ValueModuleDefKind::Function(*item),
                                    visibility: item.visibility(this.db),
                                },
                            );
                        }
                        Item::Struct(item) => {
                            let Some(name) = item.name(this.db) else {
                                continue;
                            };
                            scopes.insert_type(
                                this.db,
                                name,
                                TypeModuleDef {
                                    kind: TypeModuleDefKind::Struct(*item),
                                    visibility: item.visibility(this.db),
                                },
                            );
                        }
                        Item::Class(item) => {
                            let Some(name) = item.name(this.db) else {
                                continue;
                            };
                            scopes.insert_type(
                                this.db,
                                name,
                                TypeModuleDef {
                                    kind: TypeModuleDefKind::Class(*item),
                                    visibility: item.visibility(this.db),
                                },
                            );
                        }
                        Item::Trait(item) => {
                            let Some(name) = item.name(this.db) else {
                                continue;
                            };
                            scopes.insert_type(
                                this.db,
                                name,
                                TypeModuleDef {
                                    kind: TypeModuleDefKind::Trait(*item),
                                    visibility: item.visibility(this.db),
                                },
                            );
                        }
                        Item::Enum(item) => {
                            let Some(name) = item.name(this.db) else {
                                continue;
                            };
                            scopes.insert_type(
                                this.db,
                                name,
                                TypeModuleDef {
                                    kind: TypeModuleDefKind::Enum(*item),
                                    visibility: item.visibility(this.db),
                                },
                            );
                        }
                        Item::Module(item) => {
                            scopes.insert_type(
                                this.db,
                                item.name(this.db),
                                TypeModuleDef {
                                    kind: TypeModuleDefKind::Module(*item),
                                    visibility: item.visibility(this.db),
                                },
                            );
                        }
                        Item::Use(item) => {
                            if let Some(use_tree) = item.contents(this.db).root {
                                this.work_list.push_back(Import {
                                    use_item: *item,
                                    parent: module,
                                    module,
                                    use_tree,
                                });
                            }
                        }
                        Item::Impl(_) => {}
                        Item::Builtin(builtin) => {
                            scopes.types.insert(
                                builtin.name(this.db),
                                ResolvedDef::Def(TypeModuleDef {
                                    kind: TypeModuleDefKind::Builtin(*builtin),
                                    visibility: Visibility::Private,
                                }),
                            );
                        }
                    }
                }
                this.scopes.insert(module, scopes);
            },
        );
    }

    pub fn scope(&self, module: Module<'db>) -> &ResolvedModuleScope<'db> {
        self.scopes.get(&module).unwrap()
    }

    pub fn scope_mut(&mut self, module: Module<'db>) -> &mut ResolvedModuleScope<'db> {
        self.scopes.get_mut(&module).unwrap()
    }
}

#[salsa::tracked]
impl<'db> input::Crate {
    #[salsa::tracked(returns(ref))]
    pub fn def_map(self, db: &'db dyn salsa::Database) -> DefMap<'db> {
        let ctx = DefMapCtx {
            def_map: DefMap::default(),
            mod_tree: self.module_tree(db),
            work_list: Default::default(),
            db,
            krate: self,
            scopes: Default::default(),
        };
        ctx.def_map()
    }
}

impl<'db> input::Root {
    pub fn def_map(self, db: &'db dyn salsa::Database) -> &'db DefMap<'db> {
        self.krate(db).def_map(db)
    }
}

impl<'db> Module<'db> {
    pub fn resolve_value(
        self,
        db: &'db dyn salsa::Database,
        name: Symbol,
    ) -> Result<ValueModuleDef<'db>, String> {
        let scope = self.scope(db);
        scope.resolve_value(db, name)
    }

    pub fn resolve_type(
        self,
        db: &'db dyn salsa::Database,
        name: Symbol,
    ) -> Result<TypeModuleDef<'db>, String> {
        let scope = self.scope(db);
        scope.resolve_type(db, name)
    }

    pub fn scope(self, db: &'db dyn salsa::Database) -> &'db Arc<ResolvedModuleScope<'db>> {
        self.root(db).def_map(db).scopes.get(&self).unwrap()
    }
}

#[cfg(test)]
mod test {
    use crate::test_helper::{self};
    use itertools::Itertools;

    use super::*;

    fn stringify_def_map<'db>(
        db: &'db dyn salsa::Database,
        def_map: &DefMap<'db>,
        root: input::Root,
    ) -> String {
        struct PrintCtx<'db> {
            db: &'db dyn salsa::Database,
            def_map: &'db DefMap<'db>,
            output: String,
            depth: u32,
            root: input::Root,
        }

        impl<'db> PrintCtx<'db> {
            fn print_module(&mut self, module: Module<'db>) {
                let mut current = module;
                if current.name(self.db).value(self.db) == "builtin" {
                    return;
                }

                while let Some(parent) = current.parent(self.db) {
                    if parent.name(self.db).value(self.db) == "builtin" {
                        return;
                    }
                    current = parent;
                }
                let scope = self.def_map.scope(module);
                let types = scope
                    .types
                    .iter()
                    .map(|(name, ty)| {
                        (
                            name,
                            match ty {
                                ResolvedDef::Def(ty) => match ty.kind {
                                    TypeModuleDefKind::Struct(item) => {
                                        format!(
                                            "{}{}",
                                            ty.visibility.stringify(),
                                            item.path(self.db).as_path(self.db)
                                        )
                                    }
                                    TypeModuleDefKind::Class(item) => {
                                        format!(
                                            "{}{}",
                                            ty.visibility.stringify(),
                                            item.path(self.db).as_path(self.db)
                                        )
                                    }
                                    TypeModuleDefKind::Trait(item) => {
                                        format!(
                                            "{}{}",
                                            ty.visibility.stringify(),
                                            item.path(self.db).as_path(self.db)
                                        )
                                    }
                                    TypeModuleDefKind::Enum(item) => {
                                        format!(
                                            "{}{}",
                                            ty.visibility.stringify(),
                                            item.path(self.db).as_path(self.db)
                                        )
                                    }
                                    TypeModuleDefKind::Module(item) => {
                                        format!(
                                            "{}{}",
                                            ty.visibility.stringify(),
                                            item.path(self.db).as_path(self.db)
                                        )
                                    }
                                    TypeModuleDefKind::Builtin(builtin) => {
                                        builtin.name(self.db).value(self.db).to_string()
                                    }
                                },
                                ResolvedDef::Ambiguous => String::from("ambigous"),
                            },
                        )
                    })
                    .collect_vec();
                let values = scope.values.iter().map(|(name, value)| {
                    (
                        name,
                        match value {
                            ResolvedDef::Def(value) => match value.kind {
                                ValueModuleDefKind::Function(item) => {
                                    format!(
                                        "{}{}",
                                        value.visibility.stringify(),
                                        item.path(self.db).as_path(self.db)
                                    )
                                }
                            },
                            ResolvedDef::Ambiguous => String::from("ambigous"),
                        },
                    )
                });
                self.print_line(&format!("{}: ", module.path(self.db).as_path(self.db)));
                self.add_depth(|this| {
                    if !types.is_empty() {
                        this.print_line("types: ");
                        this.add_depth(|this| {
                            for (name, ty) in types {
                                this.print_line(&format!("{}: {},", name.value(this.db), ty));
                            }
                        });
                    }
                    if values.len() > 0 {
                        this.print_line("values: ");
                        this.add_depth(|this| {
                            for (name, value) in values {
                                this.print_line(&format!("{}: {},", name.value(this.db), value));
                            }
                        });
                    }
                    if !scope.diagnostics.is_empty() {
                        this.print_line("dianostic: ");
                        this.add_depth(|this| {
                            for dianostic in scope.diagnostics.iter() {
                                this.print_line(&dianostic.message);
                            }
                        });
                    }
                });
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

            fn print_def_map(&mut self) {
                visit_module_tree(self.db, self, self.root, |this, module| {
                    this.print_module(module);
                });
            }
        }

        let mut ctx = PrintCtx {
            db,
            def_map,
            output: String::new(),
            depth: 0,
            root,
        };

        ctx.print_def_map();
        ctx.output
    }

    fn def_map(source: &str) -> String {
        let mut test_db = test_helper::test_db();
        let _ = test_db.file(source);
        salsa::attach(&test_db.db, || {
            let def_map = test_db.krate.def_map(&test_db.db);
            stringify_def_map(
                &test_db.db,
                def_map,
                test_db.krate.fs_root(&test_db.db).unwrap(),
            )
        })
    }

    #[test]
    fn items() {
        insta::assert_snapshot!(
            "simple_using",
            def_map(
                "
                mod bar {
                    struct X {}
                }
                use bar::X;
                "
            )
        );
        insta::assert_snapshot!(
            "multi_def_glob",
            def_map(
                "
            mod bar {
                mod foo {}
            }
            mod baz {
                mod foo {}
            }
            use bar::*;
            use baz::*;
            use foo;
            "
            )
        );
        insta::assert_snapshot!(
            "multi_def",
            def_map(
                "
            mod foo {}
            mod foo {}
            "
            )
        );
        insta::assert_snapshot!(
            "not found",
            def_map(
                "
            mod foo {}
            use root::foo;
            use root::foo1;
            "
            )
        );
        insta::assert_snapshot!(
            "simple_super",
            def_map(
                "
            struct X {}
            mod inner {
                use super::X;
            }
            "
            )
        );
        insta::assert_snapshot!(
            "complex_super",
            def_map(
                "
            mod foo {
                use super::bar::test;
            }
            mod bar {
                fn test() {}
            }
            "
            )
        );
        insta::assert_snapshot!(
            "item_types",
            def_map(
                "
            mod test {
                struct X {
                    y: struct Y {}
                }
            }
            "
            )
        );
        insta::assert_snapshot!(
            "cycle",
            def_map(
                "
            mod a {
                use super::b::*;
                use X;
            }
            mod b {
                use super::a::*;
                struct X {}
            }
            "
            )
        );
        insta::assert_snapshot!(
            "builtins",
            def_map(
                "
                use builtin::{Number, String, Bool, Table, Any, Never, Function};
                "
            )
        );

        //TODO: enforce incapsulation when importing items
        insta::assert_snapshot!(
            "glob_imports",
            def_map(
                "
                mod a {
                    pub struct X {}
                    struct Y {}
                }

                use a::*;
                "
            )
        );

        insta::assert_snapshot!(
            "nested_visibility",
            def_map(
                "
                struct S {}
                mod a {
                    use super::S;
                }
                mod b {
                    use S;
                }
                "
            )
        );
    }
}
