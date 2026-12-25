use std::collections::HashMap;

use itertools::Itertools as _;

use crate::{
    hir::{self, Symbol},
    input,
    syntax::{self, AstNode},
};

#[derive(salsa::SalsaValue, PartialEq, Clone)]
pub struct ItemTree<'db> {
    items: hir::ItemList<'db>,
    items_by_ids: HashMap<hir::ErasedAstId, hir::ErasedItem<'db>>,
    children: HashMap<hir::ErasedItem<'db>, Children<'db>>,
}

impl<'db> ItemTree<'db> {
    pub fn items(&self) -> hir::ItemList<'db> {
        self.items
    }

    pub fn item_by_id(&self, id: hir::ErasedAstId) -> Option<hir::ErasedItem<'db>> {
        self.items_by_ids.get(&id).copied()
    }

    pub fn child_items(&self, item: hir::ErasedItem<'db>) -> Option<hir::ItemList<'db>> {
        let items = &self.children[&item];
        let Children::Items(items) = items else {
            return None;
        };

        Some(*items)
    }

    pub fn child_members(&self, item: hir::ErasedItem<'db>) -> Option<hir::MemberList<'db>> {
        let members = &self.children[&item];
        let Children::Members(members) = members else {
            return None;
        };

        Some(*members)
    }
}

#[derive(Debug, Clone, PartialEq, salsa::SalsaValue)]
enum Children<'db> {
    Members(hir::MemberList<'db>),
    Items(hir::ItemList<'db>),
}

struct ItemTreeCtx<'db, 'ast> {
    db: &'db dyn salsa::Database,
    file: input::File,
    source: &'db str,
    ast_file: syntax::File<'ast>,
    children: HashMap<hir::ErasedItem<'db>, Children<'db>>,
    items_by_ids: HashMap<hir::ErasedAstId, hir::ErasedItem<'db>>,
    items: Vec<Vec<hir::Item<'db>>>,
    current_container: Option<hir::ItemContainer<'db>>,
}

impl<'db, 'ast> ItemTreeCtx<'db, 'ast> {
    fn new(db: &'db dyn salsa::Database, ast_file: syntax::File<'ast>, file: input::File) -> Self {
        Self {
            db,
            file,
            ast_file,
            source: file.contents(db),
            children: Default::default(),
            current_container: file.module(db).map(hir::ItemContainer::Module),
            items_by_ids: Default::default(),
            items: Default::default(),
        }
    }

    fn build(mut self) -> ItemTree<'db> {
        let items = self.with_items(|this| this.ast_file.items().for_each(|i| this.item(i)));

        ItemTree {
            children: self.children,
            items: hir::ItemList::new(self.db, items),
            items_by_ids: self.items_by_ids,
        }
    }

    fn item(&mut self, item: syntax::Item<'ast>) {
        match item {
            syntax::Item::FnItem(item) => {
                self.fn_item(item);
            }
            syntax::Item::ModItem(item) => {
                self.mod_item(item);
            }
            syntax::Item::ImplItem(item) => {
                self.impl_item(item);
            }
            syntax::Item::StructItem(item) => {
                self.struct_item(item);
            }
            syntax::Item::EnumItem(item) => {
                self.enum_item(item);
            }
            syntax::Item::UseItem(item) => {
                self.use_item(item);
            }
            syntax::Item::ClassItem(item) => {
                self.class_item(item);
            }
            syntax::Item::TraitItem(item) => {
                self.trait_item(item);
            }
        };
    }

    fn mod_item(&mut self, ast_item: syntax::ModItem<'ast>) -> Option<()> {
        let erased_id = self.file.ast_id_map(self.db).ast_id(ast_item.id())?;

        let name = ast_item.name()?.text(self.source)?;

        let id = hir::ModuleId(self.erased_item(erased_id));
        let item = hir::Module::new(
            self.db,
            Symbol::new(self.db, name),
            self.file.root(self.db),
            hir::ModuleOrigin::Def(id),
        );
        let children = self.with_container(hir::ItemContainer::Module(item), |this| {
            this.with_items(|this| ast_item.items().for_each(|i| this.item(i)))
        });
        self.children
            .insert(id.0, Children::Items(hir::ItemList::new(self.db, children)));
        self.insert_item(hir::Item::Module(item));
        Some(())
    }

    fn impl_item(&mut self, ast_item: syntax::ImplItem<'ast>) -> Option<()> {
        let erased_id = self.file.ast_id_map(self.db).ast_id(ast_item.id())?;
        let id = hir::ImplId(self.erased_item(erased_id));
        let children = self.with_container(hir::ItemContainer::Impl(id), |this| {
            this.with_items(|this| {
                ast_item.members().filter_map(|m| m.kind()).for_each(|m| {
                    match m {
                        syntax::ImplMemberKind::FnItem(item) => this.fn_item(item),
                    };
                })
            })
        });
        self.children
            .insert(id.0, Children::Items(hir::ItemList::new(self.db, children)));
        self.insert_item(hir::Item::Impl(id));
        Some(())
    }

    fn use_item(&mut self, ast_item: syntax::UseItem<'ast>) -> Option<()> {
        let erased_id = self.file.ast_id_map(self.db).ast_id(ast_item.id())?;
        let id = hir::UseId(self.erased_item(erased_id));
        self.insert_item(hir::Item::Use(id));
        Some(())
    }

    fn enum_item(&mut self, ast_item: syntax::EnumItem<'ast>) -> Option<()> {
        let erased_id = self.file.ast_id_map(self.db).ast_id(ast_item.id())?;
        let id = hir::EnumId(self.erased_item(erased_id));
        let members = self.with_container(hir::ItemContainer::Enum(id), |this| {
            this.members(ast_item.members())
        });
        self.children.insert(
            id.0,
            Children::Members(hir::MemberList::new(self.db, members)),
        );
        self.insert_item(hir::Item::Enum(id));
        Some(())
    }

    fn struct_item(&mut self, ast_item: syntax::StructItem<'ast>) -> Option<()> {
        let erased_id = self.file.ast_id_map(self.db).ast_id(ast_item.id())?;
        let id = hir::StructId(self.erased_item(erased_id));
        let members = self.with_container(hir::ItemContainer::Struct(id), |this| {
            this.members(ast_item.members())
        });
        self.children.insert(
            id.0,
            Children::Members(hir::MemberList::new(self.db, members)),
        );
        self.insert_item(hir::Item::Struct(id));
        Some(())
    }

    fn trait_item(&mut self, ast_item: syntax::TraitItem<'ast>) -> Option<()> {
        let erased_id = self.file.ast_id_map(self.db).ast_id(ast_item.id())?;
        let id = hir::TraitId(self.erased_item(erased_id));
        let members = self.with_container(hir::ItemContainer::Trait(id), |this| {
            this.members(ast_item.members())
        });
        self.children.insert(
            id.0,
            Children::Members(hir::MemberList::new(self.db, members)),
        );
        self.insert_item(hir::Item::Trait(id));
        Some(())
    }

    fn class_item(&mut self, ast_item: syntax::ClassItem<'ast>) -> Option<()> {
        let erased_id = self.file.ast_id_map(self.db).ast_id(ast_item.id())?;
        let id = hir::ClassId(self.erased_item(erased_id));
        let members = self.with_container(hir::ItemContainer::Class(id), |this| {
            this.members(ast_item.members())
        });
        self.children.insert(
            id.0,
            Children::Members(hir::MemberList::new(self.db, members)),
        );
        self.insert_item(hir::Item::Class(id));
        Some(())
    }

    fn fn_item(&mut self, ast_item: syntax::FnItem<'ast>) -> Option<hir::FunctionId<'db>> {
        let erased_id = self.file.ast_id_map(self.db).ast_id(ast_item.id())?;
        let id = hir::FunctionId(self.erased_item(erased_id));
        self.insert_item(hir::Item::Function(id));
        Some(id)
    }

    fn members(
        &mut self,
        members: impl Iterator<Item = syntax::Member<'ast>>,
    ) -> Vec<hir::Member<'db>> {
        members
            .filter_map(|m| m.kind())
            .filter_map(|m| match m {
                syntax::MemberKind::Field(item) => self.field(item).map(hir::Member::Field),
                syntax::MemberKind::Variant(item) => self.variant(item).map(hir::Member::Variant),
                syntax::MemberKind::FnItem(item) => self.fn_item(item).map(hir::Member::Function),
            })
            .collect_vec()
    }

    fn field(&mut self, ast_item: syntax::Field<'ast>) -> Option<hir::FieldId<'db>> {
        let erased_id = self.file.ast_id_map(self.db).ast_id(ast_item.id())?;
        let id = hir::FieldId(self.erased_item(erased_id));
        self.items_by_ids.insert(id.0.id(self.db), id.0);
        self.item_type(ast_item.ty());
        Some(id)
    }

    fn variant(&mut self, ast_item: syntax::Variant<'ast>) -> Option<hir::VariantId<'db>> {
        let erased_id = self.file.ast_id_map(self.db).ast_id(ast_item.id())?;
        let id = hir::VariantId(self.erased_item(erased_id));
        self.item_type(ast_item.ty());
        Some(id)
    }

    fn item_type(&mut self, ty: Option<syntax::ItemTypeExpr<'ast>>) {
        if let Some(ty) = ty {
            match ty {
                syntax::ItemTypeExpr::StructItem(item) => self.item(syntax::Item::StructItem(item)),
                syntax::ItemTypeExpr::EnumItem(item) => self.item(syntax::Item::EnumItem(item)),
                syntax::ItemTypeExpr::ClassItem(item) => self.item(syntax::Item::ClassItem(item)),
                syntax::ItemTypeExpr::TypeExpr(_) => {}
            }
        }
    }

    fn erased_item(&mut self, erased_id: hir::ErasedAstId) -> hir::ErasedItem<'db> {
        hir::ErasedItem::new(
            self.db,
            erased_id,
            self.file,
            self.current_container.unwrap(),
        )
    }

    fn with_items(&mut self, f: impl FnOnce(&mut Self)) -> Vec<hir::Item<'db>> {
        self.items.push(vec![]);
        f(self);
        self.items.pop().unwrap()
    }

    fn insert_item(&mut self, item: hir::Item<'db>) {
        self.items.last_mut().unwrap().push(item);
        let erased = item.erased(self.db).unwrap();
        self.items_by_ids.insert(erased.id(self.db), erased);
    }

    fn with_container<R>(
        &mut self,
        container: hir::ItemContainer<'db>,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let old_container = self.current_container.take().unwrap();
        self.current_container = Some(container);
        let r = f(self);
        self.current_container = Some(old_container);
        r
    }
}

fn path<'db>(db: &'db dyn salsa::Database, item: hir::Item<'db>) -> hir::SymbolList {
    let Some(parent) = item.parent(db) else {
        return hir::SymbolList::new(db, [item.name(db).unwrap()]);
    };

    let mut symbols = vec![];
    fn path_rec<'db>(
        db: &'db dyn salsa::Database,
        current: hir::Module<'db>,
        symbols: &mut Vec<Symbol>,
    ) {
        symbols.push(current.name(db));
        let Some(parent) = current.parent(db) else {
            return;
        };
        path_rec(db, parent, symbols);
    }

    path_rec(db, parent, &mut symbols);

    symbols.reverse();
    symbols.push(item.name(db).unwrap());
    hir::SymbolList::new(db, symbols)
}

#[salsa::tracked]
impl<'db> input::File {
    #[salsa::tracked(returns(ref))]
    pub fn item_tree(self, db: &'db dyn salsa::Database) -> ItemTree<'db> {
        let parse = self.parse(db);
        let ctx = ItemTreeCtx::new(db, parse.file(db).unwrap(), self);
        ctx.build()
    }
}

#[salsa::tracked]
impl<'db> hir::ErasedItem<'db> {
    #[salsa::tracked(returns(copy))]
    fn class_path(self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        path(db, hir::Item::Class(hir::ClassId(self)))
    }

    #[salsa::tracked(returns(copy))]
    fn struct_path(self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        path(db, hir::Item::Struct(hir::StructId(self)))
    }

    #[salsa::tracked(returns(copy))]
    fn trait_path(self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        path(db, hir::Item::Trait(hir::TraitId(self)))
    }

    #[salsa::tracked(returns(copy))]
    fn enum_path(self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        path(db, hir::Item::Enum(hir::EnumId(self)))
    }

    #[salsa::tracked(returns(copy))]
    fn function_path(self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        path(db, hir::Item::Function(hir::FunctionId(self)))
    }
}

impl<'db> hir::ClassId<'db> {
    pub fn path(&self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        self.0.function_path(db)
    }
}

impl<'db> hir::StructId<'db> {
    pub fn path(&self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        self.0.struct_path(db)
    }
}

impl<'db> hir::TraitId<'db> {
    pub fn path(&self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        self.0.trait_path(db)
    }
}

impl<'db> hir::EnumId<'db> {
    pub fn path(&self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        self.0.enum_path(db)
    }
}

impl<'db> hir::FunctionId<'db> {
    pub fn path(&self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        self.0.function_path(db)
    }
}

#[salsa::tracked]
impl<'db> hir::Module<'db> {
    #[salsa::tracked(returns(copy))]
    pub fn path(self, db: &'db dyn salsa::Database) -> hir::SymbolList {
        path(db, hir::Item::Module(self))
    }
}
