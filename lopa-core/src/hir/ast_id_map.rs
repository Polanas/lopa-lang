use std::{
    collections::{HashMap, hash_map::Entry},
    hash::{DefaultHasher, Hash, Hasher},
};

use la_arena::{Arena, Idx};

use crate::{
    common::PathSegmentIdent,
    hir::Symbol,
    input::File,
    syntax::{self, AstNode, NodeExt, Syntax},
};

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, salsa::SalsaValue)]
pub enum AstIdKind {
    Struct,
    Enum,
    Class,
    Trait,
    Impl,
    Module,
    Function,
    Use,
    Variant,
    Field,
    Root,
}

fn is_item(node: syntax::Node) -> bool {
    AstIdKind::from_node(node).is_some()
}

impl AstIdKind {
    fn from_node(node: syntax::Node) -> Option<Self> {
        Some(match node.kind() {
            Syntax::STRUCT_ITEM => Self::Struct,
            Syntax::ENUM_ITEM => Self::Enum,
            Syntax::CLASS_ITEM => Self::Class,
            Syntax::TRAIT_ITEM => Self::Trait,
            Syntax::IMPL_ITEM => Self::Impl,
            Syntax::MOD_ITEM => Self::Module,
            Syntax::FN_ITEM => Self::Function,
            Syntax::USE_ITEM => Self::Use,
            Syntax::FIELD => Self::Field,
            Syntax::VARIANT => Self::Variant,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, salsa::SalsaValue)]
pub struct ErasedAstId {
    hash: u64,
    index: u32,
    pub kind: AstIdKind,
}

type ArenaId = Idx<(syntax::NodeId, ErasedAstId)>;

#[derive(Debug, Clone, salsa::SalsaValue, Default)]
pub struct AstIdMap {
    arena: Arena<(syntax::NodeId, ErasedAstId)>,
    nodes_to_ids: HashMap<syntax::NodeId, ArenaId>,
    ids_to_nodes: HashMap<ErasedAstId, ArenaId>,
}

impl PartialEq for AstIdMap {
    fn eq(&self, other: &Self) -> bool {
        self.arena == other.arena
    }
}

impl AstIdMap {
    pub fn ast_id(&self, node_id: syntax::NodeId) -> Option<ErasedAstId> {
        self.nodes_to_ids.get(&node_id).map(|id| self.arena[*id].1)
    }

    pub fn node_id(&self, ast_id: ErasedAstId) -> Option<syntax::NodeId> {
        self.ids_to_nodes.get(&ast_id).map(|id| self.arena[*id].0)
    }
}

const ROOT_ERASED_ID: ErasedAstId = ErasedAstId {
    hash: 0,
    index: 0,
    kind: AstIdKind::Root,
};

struct AstIdMapCtx<'db> {
    tree: &'db syntax::Tree,
    db: &'db dyn salsa::Database,
    source: &'db str,
    ids_by_nodes: HashMap<syntax::NodeId, ErasedAstId>,
    indices: HashMap<(AstIdKind, u64), u32>,
}

impl<'db> AstIdMapCtx<'db> {
    fn new(tree: &'db syntax::Tree, source: &'db str, db: &'db dyn salsa::Database) -> Self {
        Self {
            tree,
            db,
            source,
            ids_by_nodes: Default::default(),
            indices: Default::default(),
        }
    }

    fn build(mut self) -> AstIdMap {
        let mut map = AstIdMap::default();
        map.arena
            .alloc((self.tree.first().unwrap().id(), ROOT_ERASED_ID));

        for node in self.tree.walk().filter(|n| is_item(*n)) {
            let ast_id = self.ast_id(node);
            map.arena.alloc((node.id(), ast_id));
        }

        for (arena_id, (node_id, ast_id)) in map.arena.iter() {
            map.ids_to_nodes.insert(*ast_id, arena_id);
            map.nodes_to_ids.insert(*node_id, arena_id);
        }

        map
    }

    fn is_member_item(&self, node: syntax::Node) -> bool {
        node.parent()
            .map(|p| p.kind() == Syntax::MEMBER)
            .unwrap_or_default()
    }

    fn is_impl_member_item(&self, node: syntax::Node) -> bool {
        node.parent()
            .map(|p| p.kind() == Syntax::IMPL_MEMBER_ITEM)
            .unwrap_or_default()
    }

    fn item_name(&self, node: syntax::Node) -> Option<Symbol> {
        node.children()
            .find_map(syntax::Name::cast)
            .and_then(|n| n.text(self.source))
            .map(|t| Symbol::new(self.db, t))
    }

    fn type_expr_name(&self, node: syntax::Node) -> Option<String> {
        let type_expr = syntax::TypeExpr::cast(node)?;
        let mut output = String::new();
        fn inner(this: &AstIdMapCtx, expr: syntax::TypeExpr, output: &mut String) -> Option<()> {
            let _: () = match expr {
                syntax::TypeExpr::TupleType(ty) => {
                    output.push('(');
                    for ty in ty.types() {
                        inner(this, ty, output);
                        output.push(',');
                    }
                    output.push(')');
                }
                syntax::TypeExpr::ParenType(ty) => {
                    let ty = ty.type_expr()?;
                    output.push('(');
                    inner(this, ty, output);
                    output.push(')');
                }
                syntax::TypeExpr::PathType(ty) => {
                    let path = ty.path()?;
                    for segment in path.segments() {
                        let name = match segment.ident(this.source)? {
                            PathSegmentIdent::Root => "root",
                            PathSegmentIdent::Super => "super",
                            PathSegmentIdent::Slf => "self",
                            PathSegmentIdent::Symbol(s) => s,
                        };
                        output.push_str(name);
                        if let Some(args) = segment.generic_args() {
                            let args = args.types();
                            output.push('<');
                            for ty in args {
                                inner(this, ty, output);
                                output.push(',');
                            }
                            output.push('>');
                        }
                        output.push_str("::");
                    }
                }
                syntax::TypeExpr::NilableType(ty) => {
                    let ty = ty.ty()?;
                    inner(this, ty, output);
                    output.push('?');
                }
                syntax::TypeExpr::UnitType(_) => {
                    output.push_str("()");
                }
                syntax::TypeExpr::FnType(ty) => {
                    let param_list = ty.param_list()?;
                    output.push_str("fn(");
                    for param in param_list.params() {
                        if let Some(name) = param.name()
                            && let Some(name) = name.text(this.source)
                        {
                            output.push_str(name);
                            if param.colon_token().is_some() {
                                output.push(':');
                            }
                        }
                        if let Some(ty) = param.ty() {
                            inner(this, ty, output);
                        }
                        output.push(',');
                    }
                    output.push(')');

                    if let Some(return_ty) = ty.output()
                        && let Some(ty) = return_ty.ty()
                    {
                        output.push_str("->");
                        inner(this, ty, output);
                    }
                }
                syntax::TypeExpr::SelfType(_) => {
                    output.push_str("Self");
                }
            };
            Some(())
        }
        inner(self, type_expr, &mut output);
        Some(output)
    }

    fn hash_item_name(&self, node: syntax::Node, hasher: &mut impl Hasher) -> Option<()> {
        let name = self.item_name(node)?;
        name.value(self.db).hash(hasher);
        Some(())
    }

    fn hash_type_expr(&self, node: syntax::Node, hasher: &mut impl Hasher) -> Option<()> {
        let type_expr = self.type_expr_name(node)?;
        type_expr.hash(hasher);
        Some(())
    }

    fn hash_member_parent(&self, node: syntax::Node, hasher: &mut impl Hasher) -> Option<()> {
        let parent_hash = node
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| self.ids_by_nodes.get(&p.id()))
            .map(|id| id.hash)?;
        parent_hash.hash(hasher);
        Some(())
    }

    fn hash_parent(&self, node: syntax::Node, hasher: &mut impl Hasher) -> Option<()> {
        let parent_hash = node
            .parent()
            .and_then(|p| self.ids_by_nodes.get(&p.id()))
            .map(|id| id.hash)?;
        parent_hash.hash(hasher);
        Some(())
    }

    fn ast_id_hash(&self, node: syntax::Node) -> u64 {
        let mut hasher = DefaultHasher::new();
        match node {
            node if let Some(impl_item) = syntax::ImplItem::cast(node) => {
                if let Some(first) = impl_item.first_type() {
                    self.hash_type_expr(*first.syntax(), &mut hasher);
                }
                if let Some(second) = impl_item.second_type() {
                    self.hash_type_expr(*second.syntax(), &mut hasher);
                }
                hasher.finish()
            }
            node if self.is_impl_member_item(node) || self.is_member_item(node) => {
                self.hash_member_parent(node, &mut hasher);
                self.hash_item_name(node, &mut hasher);
                hasher.finish()
            }
            node => match node.kind() {
                Syntax::ENUM_ITEM
                | Syntax::STRUCT_ITEM
                | Syntax::MOD_ITEM
                | Syntax::TRAIT_ITEM
                | Syntax::VARIANT
                | Syntax::FIELD
                | Syntax::FN_ITEM
                | Syntax::CLASS_ITEM => {
                    self.hash_parent(node, &mut hasher);
                    self.hash_item_name(node, &mut hasher);
                    hasher.finish()
                }
                Syntax::USE_ITEM => hasher.finish(),
                _ => {
                    unreachable!();
                }
            },
        }
    }

    fn ast_id(&mut self, node: syntax::Node) -> ErasedAstId {
        let kind = AstIdKind::from_node(node).unwrap();
        let hash = self.ast_id_hash(node);
        let index = self.indices.entry((kind, hash));
        let index = match index {
            Entry::Occupied(mut entry) => {
                let index = entry.get_mut();
                *index += 1;
                *index
            }
            Entry::Vacant(entry) => *entry.insert(0),
        };
        let id = ErasedAstId { hash, index, kind };
        self.ids_by_nodes.insert(node.id(), id);
        id
    }

    fn type_expr_names_debug(self) -> String {
        let mut result = String::new();
        for field in self
            .tree
            .walk()
            .filter_map(syntax::Field::cast)
            .filter_map(|f| f.ty())
            .filter_map(|t| match t {
                syntax::ItemTypeExpr::TypeExpr(item) => Some(item),
                _ => None,
            })
        {
            result.push_str(&self.type_expr_name(*field.syntax()).unwrap());
            result.push_str(",\n");
        }
        result
    }
}

impl AstIdMap {
    pub fn from_source(db: &dyn salsa::Database, file: File) -> Self {
        let parse = file.parse(db);
        let ctx = AstIdMapCtx::new(parse.tree(db), file.contents(db), db);
        ctx.build()
    }

    fn debug_print_arena(&self, tree: &syntax::Tree, source: &str) -> String {
        let mut output = String::new();
        for (node_id, ast_id) in self.arena.values() {
            let name = tree
                .get(*node_id)
                .and_then(|n| n.children().find_map(syntax::Name::cast))
                .and_then(|n| n.text(source))
                .unwrap_or("[]");
            output.push_str(&format!("{}: {:#?}", name, ast_id));
        }
        output
    }
}

#[salsa::tracked]
impl<'db> File {
    #[salsa::tracked(returns(ref))]
    pub fn ast_id_map(self, db: &'db dyn salsa::Database) -> AstIdMap {
        AstIdMap::from_source(db, self)
    }
}

#[cfg(test)]
mod test {
    use std::{path::PathBuf, sync::Arc};

    use salsa::Setter as _;

    use crate::{
        input::{self, RootOrigin},
        syntax,
        test_helper::test_db,
    };

    fn setup_db(source: &str) -> (salsa::DatabaseImpl, input::File) {
        let mut test_db = test_db();
        let file = test_db.file(source);
        (test_db.db, file)
    }

    fn ast_id_map_ctx<R>(source: &str, f: impl FnOnce(super::AstIdMapCtx) -> R) -> R {
        let (db, file) = setup_db(source);

        let parse = file.parse(&db);
        let ctx = super::AstIdMapCtx::new(parse.tree(&db), file.contents(&db), &db);
        f(ctx)
    }

    fn ast_id_map_arena<R>(
        source: &str,
        f: impl FnOnce(&super::AstIdMap, &syntax::Tree, &str) -> R,
    ) -> R {
        let (db, file) = setup_db(source);

        let ast_id_map = file.ast_id_map(&db);
        f(ast_id_map, file.tree(&db), file.contents(&db))
    }

    #[test]
    fn type_expr_name() {
        insta::assert_snapshot!(ast_id_map_ctx(
            "
            struct test {
                _0: (int, string)?,
                _1: dyn MyTrait<T,Y>,
                _2: (int)?,
                _3: A::B::C,
                _5: (),
                _6: fn(a: int, string) -> bool,
                _7: Self,
            }
                ",
            |m| m.type_expr_names_debug()
        ));
    }

    #[test]
    fn misc() {
        insta::assert_snapshot!(ast_id_map_arena(
            "
            struct X {
                f: i32;
                fn func() {}
            }

            enum E {
                Var1,
                Var2;

                f: i32;
            }

            trait T {
                f: i32;
                fn func();
            }

            class C {
                f: i32;
                fn func() {}
            }

            impl E {
                fn func(){}
            }

            mod a {
                mod b {
                    mod c {}
                }
            }

            use {A, B::{C}};
            ",
            |a, tree, src| a.debug_print_arena(tree, src),
        ));
    }

    #[test]
    fn fields() {
        insta::assert_snapshot!(ast_id_map_arena(
            "
            struct X {
                f: string;
                f: string;
                y: string;
            }
            ",
            |a, tree, src| a.debug_print_arena(tree, src),
        ));
    }

    #[test]
    fn variants() {
        insta::assert_snapshot!(ast_id_map_arena(
            "
            enum E {
                A,
                A,
                B,
                B,
                C,
            }
            ",
            |a, tree, src| a.debug_print_arena(tree, src),
        ));
    }

    #[test]
    fn modules() {
        insta::assert_snapshot!(ast_id_map_arena(
            "
            fn foo()
            struct X {}
            mod a {
                fn foo()
                struct X {}
            }
            mod b {
                fn foo()
                struct X {}
            }
            ",
            |a, tree, src| a.debug_print_arena(tree, src),
        ))
    }

    #[test]
    fn stability() {
        insta::assert_snapshot!(
            "before",
            ast_id_map_arena(
                "
                struct x {
                    fn foo() {}
                    fn bar() {}
                    fn baz() {}
                }
                fn foo() {}
            ",
                |a, tree, src| a.debug_print_arena(tree, src),
            )
        );
        insta::assert_snapshot!(
            "after",
            ast_id_map_arena(
                "
                struct x {
                    fn foo() {}
                    fn baz() {}
                }
                fn foo() {}
            ",
                |a, tree, src| a.debug_print_arena(tree, src),
            )
        );
    }
}
