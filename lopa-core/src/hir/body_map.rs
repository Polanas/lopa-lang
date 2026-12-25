use std::collections::HashMap;

use crate::{
    hir::{self, BodyItem},
    syntax::{self, AstNode},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, salsa::SalsaValue, Hash)]
enum ItemKind {
    Expr,
    Pat,
    TypeExpr,
    ItemTypeExpr,
    Stmt,
    UseTree,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, salsa::SalsaValue, Hash)]
struct ItemKey<'db> {
    item: BodyItem<'db>,
    kind: ItemKind,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, salsa::SalsaValue)]
pub struct BodyMap<'db> {
    items: HashMap<ItemKey<'db>, syntax::NodeId>,
    items_back: HashMap<syntax::NodeId, ItemKey<'db>>,
}

impl<'db> BodyItem<'db> {
    fn kind(&self) -> ItemKind {
        match self {
            BodyItem::Expr(_) => ItemKind::Expr,
            BodyItem::Pat(_) => ItemKind::Pat,
            BodyItem::Stmt(_) => ItemKind::Stmt,
            BodyItem::TypeExpr(_) => ItemKind::TypeExpr,
            BodyItem::ItemTypeExpr(_) => ItemKind::ItemTypeExpr,
            BodyItem::UseTree(_) => ItemKind::UseTree,
        }
    }
}

pub struct BodyMapCtx<'db> {
    pub map: BodyMap<'db>,
    db: &'db dyn salsa::Database,
}

impl<'db> BodyMapCtx<'db> {
    pub fn new(db: &'db dyn salsa::Database) -> Self {
        Self {
            map: BodyMap::default(),
            db,
        }
    }

    pub fn insert_expr(&mut self, item: hir::Expr<'db>, item_ast: syntax::Expr) {
        let key = ItemKey {
            item: BodyItem::Expr(item),
            kind: ItemKind::Expr,
        };
        self.map.items.insert(key, item_ast.id());
        self.map.items_back.insert(item_ast.id(), key);
    }

    pub fn insert_type_expr(&mut self, item: hir::TypeExpr<'db>, item_ast: syntax::TypeExpr) {
        let key = ItemKey {
            item: BodyItem::TypeExpr(item),
            kind: ItemKind::TypeExpr,
        };
        self.map.items.insert(key, item_ast.id());
        self.map.items_back.insert(item_ast.id(), key);
    }

    pub fn insert_pat(&mut self, item: hir::Pat<'db>, item_ast: syntax::Pattern) {
        let key = ItemKey {
            item: BodyItem::Pat(item),
            kind: ItemKind::Pat,
        };
        self.map.items.insert(key, item_ast.id());
        self.map.items_back.insert(item_ast.id(), key);
    }

    pub fn insert_stmt(&mut self, item: hir::Stmt<'db>, item_ast: syntax::Stmt) {
        let key = ItemKey {
            item: BodyItem::Stmt(item),
            kind: ItemKind::Stmt,
        };
        self.map.items.insert(key, item_ast.id());
        self.map.items_back.insert(item_ast.id(), key);
    }

    pub fn insert_item_type_expr(
        &mut self,
        item: hir::ItemTypeExpr<'db>,
        item_ast: syntax::ItemTypeExpr,
    ) {
        let key = ItemKey {
            item: BodyItem::ItemTypeExpr(item),
            kind: ItemKind::ItemTypeExpr,
        };
        self.map.items.insert(key, item_ast.id());
        self.map.items_back.insert(item_ast.id(), key);
    }

    pub fn insert_use_tree(&mut self, item: hir::UseTree<'db>, item_ast: syntax::UseTree) {
        let key = ItemKey {
            item: BodyItem::UseTree(item),
            kind: ItemKind::UseTree,
        };
        self.map.items.insert(key, item_ast.id());
        self.map.items_back.insert(item_ast.id(), key);
    }
}

impl<'db> BodyMap<'db> {
    pub fn expr(&mut self, id: syntax::NodeId) -> Option<hir::Expr<'db>> {
        self.items_back.get(&id).and_then(|item| {
            if let BodyItem::Expr(item) = item.item {
                Some(item)
            } else {
                None
            }
        })
    }

    pub fn type_expr(&mut self, id: syntax::NodeId) -> Option<hir::TypeExpr<'db>> {
        self.items_back.get(&id).and_then(|item| {
            if let BodyItem::TypeExpr(item) = item.item {
                Some(item)
            } else {
                None
            }
        })
    }

    pub fn pat(&mut self, id: syntax::NodeId) -> Option<hir::Pat<'db>> {
        self.items_back.get(&id).and_then(|item| {
            if let BodyItem::Pat(item) = item.item {
                Some(item)
            } else {
                None
            }
        })
    }

    pub fn stmt(&mut self, id: syntax::NodeId) -> Option<hir::Stmt<'db>> {
        self.items_back.get(&id).and_then(|item| {
            if let BodyItem::Stmt(item) = item.item {
                Some(item)
            } else {
                None
            }
        })
    }

    pub fn item_type_expr(&mut self, id: syntax::NodeId) -> Option<hir::ItemTypeExpr<'db>> {
        self.items_back.get(&id).and_then(|item| {
            if let BodyItem::ItemTypeExpr(item) = item.item {
                Some(item)
            } else {
                None
            }
        })
    }

    pub fn use_tree(&mut self, id: syntax::NodeId) -> Option<hir::UseTree<'db>> {
        self.items_back.get(&id).and_then(|item| {
            if let BodyItem::UseTree(item) = item.item {
                Some(item)
            } else {
                None
            }
        })
    }
}

impl<'db> std::ops::Index<hir::BodyItem<'db>> for BodyMap<'db> {
    type Output = syntax::NodeId;

    fn index(&self, index: hir::BodyItem<'db>) -> &Self::Output {
        &self.items[&ItemKey {
            item: index,
            kind: index.kind(),
        }]
    }
}

impl<'db> std::ops::Index<hir::Expr<'db>> for BodyMap<'db> {
    type Output = syntax::NodeId;

    fn index(&self, index: hir::Expr<'db>) -> &Self::Output {
        &self.items[&ItemKey {
            item: BodyItem::Expr(index),
            kind: ItemKind::Expr,
        }]
    }
}

impl<'db> std::ops::Index<hir::TypeExpr<'db>> for BodyMap<'db> {
    type Output = syntax::NodeId;

    fn index(&self, index: hir::TypeExpr<'db>) -> &Self::Output {
        &self.items[&ItemKey {
            item: BodyItem::TypeExpr(index),
            kind: ItemKind::TypeExpr,
        }]
    }
}

impl<'db> std::ops::Index<hir::ItemTypeExpr<'db>> for BodyMap<'db> {
    type Output = syntax::NodeId;

    fn index(&self, index: hir::ItemTypeExpr<'db>) -> &Self::Output {
        &self.items[&ItemKey {
            item: BodyItem::ItemTypeExpr(index),
            kind: ItemKind::ItemTypeExpr,
        }]
    }
}

impl<'db> std::ops::Index<hir::Pat<'db>> for BodyMap<'db> {
    type Output = syntax::NodeId;

    fn index(&self, index: hir::Pat<'db>) -> &Self::Output {
        &self.items[&ItemKey {
            item: BodyItem::Pat(index),
            kind: ItemKind::Pat,
        }]
    }
}

impl<'db> std::ops::Index<hir::Stmt<'db>> for BodyMap<'db> {
    type Output = syntax::NodeId;

    fn index(&self, index: hir::Stmt<'db>) -> &Self::Output {
        &self.items[&ItemKey {
            item: BodyItem::Stmt(index),
            kind: ItemKind::Stmt,
        }]
    }
}

impl<'db> std::ops::Index<hir::UseTree<'db>> for BodyMap<'db> {
    type Output = syntax::NodeId;

    fn index(&self, index: hir::UseTree<'db>) -> &Self::Output {
        &self.items[&ItemKey {
            item: BodyItem::UseTree(index),
            kind: ItemKind::UseTree,
        }]
    }
}
