use std::{collections::VecDeque, sync::Arc};

use itertools::Itertools;

use crate::{
    def::{
        ItemContainer, Symbol,
        hir::{self, Item, Module, UseItem, UseTree, Visibility},
    },
    ide::{
        Diagnostic, DiagnosticKind, DiagnosticLocation, ModuleTree, Root, TypeModuleDef,
        TypeModuleDefKind, ValueModuleDef, ValueModuleDefKind,
    },
};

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
    pub diagnostics: Vec<Diagnostic>,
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
            Err(format!(
                "the name `{}` is defined multiple times",
                name.value(db)
            ))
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
            Err(format!(
                "the name `{}` is defined multiple times",
                name.value(db)
            ))
        }
    }

    fn insert_value(
        &mut self,
        db: &'db dyn salsa::Database,
        name: Symbol,
        value: ValueModuleDef<'db>,
        location: DiagnosticLocation,
    ) {
        if let Some(old) = self.values.get(&name)
            && *old != value
        {
            self.diagnostics.push(Diagnostic {
                message: format!("the name `{}` is defined multiple times", name.value(db)),
                location,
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

    fn insert_type(
        &mut self,
        db: &'db dyn salsa::Database,
        name: Symbol,
        ty: TypeModuleDef<'db>,
        location: DiagnosticLocation,
    ) {
        if let Some(old) = self.types.get(&name)
            && *old != ty
        {
            self.diagnostics.push(Diagnostic {
                message: format!(
                    "the name `{}` is defined multiple times",
                    ty.kind.name(db).value(db)
                ),
                location,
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
    tree: UseTree<'db>,
    use_item: UseItem<'db>,
}

impl<'db> Import<'db> {
    fn location(&self, db: &'db dyn salsa::Database) -> DiagnosticLocation {
        DiagnosticLocation::UseTree {
            use_id: self.use_item.id(db),
            tree_id: self.tree.id(db),
        }
    }

    fn is_re_export(&self, db: &'db dyn salsa::Database) -> bool {
        self.use_item.visibility(db) != Visibility::Private
    }
}

pub struct DefMapCtx<'db> {
    def_map: DefMap<'db>,
    mod_tree: &'db ModuleTree<'db>,
    root: Root,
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
    root: Root,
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
                match import.tree.kind(self.db) {
                    hir::UseTreeKind::TreeList(list) => {
                        for &tree in list.items(self.db) {
                            progress = true;
                            self.work_list.push_back(Import { tree, ..import });
                        }
                    }
                    hir::UseTreeKind::Path { name, use_tree } => {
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
                                if module.visibility(self.db) == Visibility::Private
                                    || (module.visibility(self.db) == Visibility::Super
                                        && Some(import.module) != module.parent(self.db))
                                {
                                    self.scopes
                                        .get_mut(&import.module)
                                        .unwrap()
                                        .diagnostics
                                        .push(Diagnostic {
                                            message: format!(
                                                "`{}` is private",
                                                name.value(self.db)
                                            ),
                                            location: import.location(self.db),
                                            kind: DiagnosticKind::ModuleError,
                                        });
                                    continue;
                                }
                                progress = true;
                                self.work_list.push_back(Import {
                                    parent: *module,
                                    tree: use_tree,
                                    ..import
                                });
                            }
                            [_, ..] | [] => {
                                self.work_list.push_back(import);
                                continue;
                            }
                        }
                    }
                    hir::UseTreeKind::Super { use_tree } => {
                        let Some(parent) = import.module.parent(self.db) else {
                            self.scopes
                                .get_mut(&import.module)
                                .unwrap()
                                .diagnostics
                                .push(Diagnostic {
                                    message: "too many leading `super` keywords".to_string(),
                                    location: DiagnosticLocation::UseTree {
                                        use_id: import.use_item.id(self.db),
                                        tree_id: import.tree.id(self.db),
                                    },
                                    kind: DiagnosticKind::ModuleError,
                                });
                            continue;
                        };
                        progress = true;
                        self.work_list.push_back(Import {
                            parent,
                            tree: use_tree,
                            ..import
                        });
                    }
                    hir::UseTreeKind::Root { use_tree } => {
                        let Some(root_module) = self.root.root_module(self.db) else {
                            continue;
                        };
                        progress = true;
                        self.work_list.push_back(Import {
                            parent: root_module,
                            tree: use_tree,
                            ..import
                        });
                    }
                    hir::UseTreeKind::Name(symbol) => {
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
                                            message: format!("`{}` is not marked as `pub`, therefore cannot be re-exported", symbol.value(self.db)),
                                            location: import.location(self.db),
                                            kind: DiagnosticKind::ModuleError,
                                        });
                                    continue;
                                }
                                if entry.visibility() == Visibility::Private
                                    || (entry.visibility() == Visibility::Super
                                        && Some(import.module) != entry.parent(self.db))
                                {
                                    self.scopes
                                        .get_mut(&import.module)
                                        .unwrap()
                                        .diagnostics
                                        .push(Diagnostic {
                                            message: format!(
                                                "`{}` is private",
                                                symbol.value(self.db)
                                            ),
                                            location: import.location(self.db),
                                            kind: DiagnosticKind::ModuleError,
                                        });
                                    continue;
                                }
                                progress = true;
                                match entry {
                                    ScopeEntry::Value(value) => {
                                        self.scopes.get_mut(&import.module).unwrap().insert_value(
                                            self.db,
                                            symbol,
                                            *value,
                                            import.location(self.db),
                                        )
                                    }
                                    ScopeEntry::Type(ty) => {
                                        self.scopes.get_mut(&import.module).unwrap().insert_type(
                                            self.db,
                                            symbol,
                                            *ty,
                                            import.location(self.db),
                                        )
                                    }
                                }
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
                                self.scopes.get_mut(&import.module).unwrap().insert_value(
                                    self.db,
                                    symbol,
                                    *value,
                                    import.location(self.db),
                                );
                                self.scopes.get_mut(&import.module).unwrap().insert_type(
                                    self.db,
                                    symbol,
                                    *ty,
                                    import.location(self.db),
                                );
                            }
                            _ => {
                                self.work_list.push_back(import);
                                continue;
                            }
                        }
                    }
                    hir::UseTreeKind::Global => {
                        progress = true;
                        self.scopes
                            .get_mut(&import.module)
                            .unwrap()
                            .insert_global_import(import);
                    }
                    hir::UseTreeKind::SelfUse => {
                        progress = true;
                        self.scopes.get_mut(&import.module).unwrap().insert_type(
                            self.db,
                            import.parent.name(self.db),
                            TypeModuleDef {
                                kind: TypeModuleDefKind::Module(import.parent),
                                visibility: import.use_item.visibility(self.db),
                            },
                            import.location(self.db),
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
            match import.tree.kind(self.db) {
                hir::UseTreeKind::Path { name, .. } => {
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
                hir::UseTreeKind::Name(name) => {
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

        visit_module_tree(self.db, self, self.root, |_, module| {
            let scope = module.scope(self.db);
            for global_import in scope.global_imports.iter() {
                work_list.push(global_import);
            }
        });

        for item in work_list.into_iter() {
            let scope = self.scopes.get_mut(&item.module).unwrap();
            //TODO: finish adding all items from glob import. should only add items marked `pub`
        }
    }

    fn collect_defs(&mut self) {
        visit_module_tree(self.db, self, self.root, |this, module| {
            let mut scopes = ResolvedModuleScope::default();
            for &item in this.root.builtins(this.db) {
                scopes.types.insert(
                    item.name(this.db),
                    ResolvedDef::Def(TypeModuleDef {
                        kind: TypeModuleDefKind::Builtin(item),
                        visibility: Visibility::Public,
                    }),
                );
            }
            for item in module.items(this.db).items(this.db) {
                match item {
                    Item::Function(item) => {
                        if !matches!(item.container(self.db), ItemContainer::Module(_)) {
                            continue;
                        }
                        scopes.insert_value(
                            this.db,
                            item.name(this.db),
                            ValueModuleDef {
                                kind: ValueModuleDefKind::Function(*item),
                                visibility: item.visibility(this.db),
                            },
                            DiagnosticLocation::Function(item.id(this.db)),
                        );
                    }
                    Item::Struct(item) => {
                        scopes.insert_type(
                            this.db,
                            item.name(this.db),
                            TypeModuleDef {
                                kind: TypeModuleDefKind::Struct(*item),
                                visibility: item.visibility(this.db),
                            },
                            DiagnosticLocation::Struct(item.id(this.db)),
                        );
                    }
                    Item::Class(item) => {
                        scopes.insert_type(
                            this.db,
                            item.name(this.db),
                            TypeModuleDef {
                                kind: TypeModuleDefKind::Class(*item),
                                visibility: item.visibility(this.db),
                            },
                            DiagnosticLocation::Class(item.id(this.db)),
                        );
                    }
                    Item::Trait(item) => {
                        scopes.insert_type(
                            this.db,
                            item.name(this.db),
                            TypeModuleDef {
                                kind: TypeModuleDefKind::Trait(*item),
                                visibility: item.visibility(this.db),
                            },
                            DiagnosticLocation::Trait(item.id(this.db)),
                        );
                    }
                    Item::Enum(item) => {
                        scopes.insert_type(
                            this.db,
                            item.name(this.db),
                            TypeModuleDef {
                                kind: TypeModuleDefKind::Enum(*item),
                                visibility: item.visibility(this.db),
                            },
                            DiagnosticLocation::Enum(item.id(this.db)),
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
                            DiagnosticLocation::Module(item.id(this.db).unwrap()),
                        );
                    }
                    Item::Use(item) => {
                        if let Some(tree) = item.use_tree(this.db) {
                            this.work_list.push_back(Import {
                                use_item: *item,
                                parent: module,
                                module,
                                tree,
                            });
                        }
                    }
                    Item::Impl(_) => {}
                }
            }
            this.scopes.insert(module, scopes);
        });
    }

    pub fn scope(&self, module: Module<'db>) -> &ResolvedModuleScope<'db> {
        self.scopes.get(&module).unwrap()
    }

    pub fn scope_mut(&mut self, module: Module<'db>) -> &mut ResolvedModuleScope<'db> {
        self.scopes.get_mut(&module).unwrap()
    }
}

#[salsa::tracked]
impl<'db> Root {
    #[salsa::tracked(returns(ref))]
    pub fn def_map(self, db: &'db dyn salsa::Database) -> DefMap<'db> {
        let ctx = DefMapCtx {
            def_map: DefMap::default(),
            mod_tree: self.module_tree(db),
            work_list: Default::default(),
            db,
            root: self,
            scopes: Default::default(),
        };
        ctx.def_map()
    }
}

#[salsa::tracked]
impl<'db> Module<'db> {
    pub fn scope(self, db: &'db dyn salsa::Database) -> &'db Arc<ResolvedModuleScope<'db>> {
        self.root(db).def_map(db).scopes.get(&self).unwrap()
    }
}

mod test {
    use std::{path::PathBuf, sync::Arc};

    use itertools::Itertools;
    use salsa::Setter;

    use crate::{
        def::hir::Module,
        ide::{self, DefMap, Root, visit_module_tree},
    };

    fn stringify_def_map<'db>(
        db: &'db dyn salsa::Database,
        def_map: &DefMap<'db>,
        root: Root,
    ) -> String {
        struct PrintCtx<'db> {
            db: &'db dyn salsa::Database,
            def_map: &'db DefMap<'db>,
            output: String,
            depth: u32,
            root: Root,
        }

        impl<'db> PrintCtx<'db> {
            fn print_module(&mut self, module: Module<'db>) {
                let scope = self.def_map.scope(module);
                let types = scope
                    .types
                    .iter()
                    .filter_map(|(name, ty)| {
                        Some((
                            name,
                            match ty {
                                ide::def_map::ResolvedDef::Def(ty) => match ty.kind {
                                    ide::TypeModuleDefKind::Struct(item) => {
                                        format!(
                                            "{}{}",
                                            ty.visibility.stringify(),
                                            item.path(self.db).as_path(self.db)
                                        )
                                    }
                                    ide::TypeModuleDefKind::Class(item) => {
                                        format!(
                                            "{}{}",
                                            ty.visibility.stringify(),
                                            item.path(self.db).as_path(self.db)
                                        )
                                    }
                                    ide::TypeModuleDefKind::Trait(item) => {
                                        format!(
                                            "{}{}",
                                            ty.visibility.stringify(),
                                            item.path(self.db).as_path(self.db)
                                        )
                                    }
                                    ide::TypeModuleDefKind::Enum(item) => {
                                        format!(
                                            "{}{}",
                                            ty.visibility.stringify(),
                                            item.path(self.db).as_path(self.db)
                                        )
                                    }
                                    ide::TypeModuleDefKind::Module(item) => {
                                        format!(
                                            "{}{}",
                                            ty.visibility.stringify(),
                                            item.path(self.db).as_path(self.db)
                                        )
                                    }
                                    ide::TypeModuleDefKind::Builtin(item) => return None,
                                },
                                ide::def_map::ResolvedDef::Ambiguous => String::from("ambigous"),
                            },
                        ))
                    })
                    .collect_vec();
                let values = scope.values.iter().map(|(name, value)| {
                    (
                        name,
                        match value {
                            ide::def_map::ResolvedDef::Def(value) => match value.kind {
                                ide::ValueModuleDefKind::Function(item) => {
                                    format!(
                                        "{}{}",
                                        value.visibility.stringify(),
                                        item.path(self.db).as_path(self.db)
                                    )
                                }
                            },
                            ide::def_map::ResolvedDef::Ambiguous => String::from("ambigous"),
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
                        this.print_line("diagnostic: ");
                        this.add_depth(|this| {
                            for diagnostic in scope.diagnostics.iter() {
                                this.print_line(&diagnostic.message);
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
        let mut db = salsa::DatabaseImpl::default();
        let root = ide::Root::new(&db, vec![], PathBuf::from("test"));

        let file = ide::File::new(
            &db,
            Arc::from(source),
            PathBuf::from("test/src/main.lopa"),
            root,
        );

        root.set_files(&mut db).to(vec![file]);
        salsa::attach(&db, || {
            let def_map = root.def_map(&db);
            stringify_def_map(&db, def_map, root)
        })
    }

    #[test]
    fn items() {
        insta::assert_snapshot!(def_map(
            "
            mod bar {
                struct X {}
            }
            use bar::X;
            "
        ));
        // insta::assert_snapshot!(def_map(
        //     "
        //     mod bar {
        //         mod foo {}
        //     }
        //     mod baz {
        //         mod foo {}
        //     }
        //     use bar::*;
        //     use baz::*;
        //     use foo;
        //     "
        // ));
        // insta::assert_snapshot!(def_map(
        //     "
        //     mod foo {}
        //     mod foo {}
        //     "
        // ));
        // insta::assert_snapshot!(def_map(
        //     "
        //     mod foo {}
        //     use root::foo;
        //     use root::foo1;
        //     "
        // ));
        // insta::assert_snapshot!(def_map(
        //     "
        //     struct X {}
        //     mod inner {
        //         use super::X;
        //     }
        //     "
        // ));
        // insta::assert_snapshot!(def_map(
        //     "
        //     mod foo {
        //         use super::bar::test;
        //     }
        //     mod bar {
        //         fn test() {}
        //     }
        //     "
        // ));
        // insta::assert_snapshot!(def_map(
        //     "
        //     use int;
        //     use string;
        //     use float;
        //     use any;
        //     use bool;
        //     "
        // ));
        // insta::assert_snapshot!(def_map(
        //     "
        //     mod test {
        //         struct X {
        //             y: struct Y {}
        //         }
        //     }
        //     "
        // ));
        // insta::assert_snapshot!(def_map(
        //     "
        //     mod a {
        //         use super::b::*;
        //         use X;
        //     }
        //     mod b {
        //         use super::a::*;
        //         struct X {}
        //     }
        //     "
        // ));
    }
}
