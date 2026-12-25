use std::{
    collections::HashMap,
    fmt::Debug,
    path::{Path, PathBuf},
};

use itertools::Itertools as _;
use la_arena::{Arena, Idx};

use crate::{
    hir::{self, Symbol},
    input::{self, RootOrigin},
    vfs::{VfsPath, VfsPathKind, VfsPathRef},
};

#[derive(Clone, Default, PartialEq, salsa::SalsaValue, Debug)]
pub struct ModuleTree<'db> {
    pub parents: indexmap::IndexMap<hir::Module<'db>, hir::Module<'db>>,
    pub children: indexmap::IndexMap<hir::Module<'db>, Vec<hir::Module<'db>>>,
    pub modules_by_paths: indexmap::IndexMap<VfsPath, hir::Module<'db>>,
    pub paths_by_modules: indexmap::IndexMap<hir::Module<'db>, VfsPath>,
}

impl<'db> ModuleTree<'db> {
    fn insert_module_path(&mut self, path: VfsPath, module: hir::Module<'db>) {
        self.modules_by_paths.insert(path.clone(), module);
        self.paths_by_modules.insert(module, path);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DirNodeKind {
    File(input::File),
    Dir(Vec<Idx<DirNode>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DirNode {
    path: VfsPath,
    kind: DirNodeKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DirTree {
    nodes: Arena<DirNode>,
    root: Idx<DirNode>,
}

impl DirTree {
    fn new<'a>(
        files: &'a indexmap::IndexMap<VfsPath, input::File>,
        root_dir_path: &'a Path,
        kind: VfsPathKind,
    ) -> Self {
        struct DirTreeCtx<'a> {
            files: &'a indexmap::IndexMap<VfsPath, input::File>,
            root_dir_path: &'a Path,
        }

        let ctx = DirTreeCtx {
            files,
            root_dir_path,
        };
        let mut nodes = Arena::new();

        let root = nodes.alloc(DirNode {
            path: kind.new(PathBuf::new()),
            kind: DirNodeKind::Dir(vec![]),
        });

        let mut directories = HashMap::new();
        directories.insert(PathBuf::new(), root);

        for (path, file) in ctx.files.iter() {
            let mut parent = root;
            let mut current_path = PathBuf::new();

            let parent_path = path
                .as_ref()
                .strip_prefix(ctx.root_dir_path)
                .unwrap()
                .parent()
                .unwrap();
            for component in parent_path.components() {
                current_path.push(component);
                let dir = if let Some(dir) = directories.get(&current_path) {
                    *dir
                } else {
                    let dir = nodes.alloc(DirNode {
                        path: kind.new(current_path.clone()),
                        kind: DirNodeKind::Dir(vec![]),
                    });

                    if let DirNodeKind::Dir(children) = &mut nodes[parent].kind {
                        children.push(dir);
                    }
                    directories.insert(current_path.clone(), dir);

                    dir
                };

                parent = dir;
            }

            let file = nodes.alloc(DirNode {
                path: path.clone(),
                kind: DirNodeKind::File(*file),
            });
            if let DirNodeKind::Dir(children) = &mut nodes[parent].kind {
                children.push(file);
            }
        }

        Self { nodes, root }
    }

    fn root_nodes(&self) -> &[Idx<DirNode>] {
        let DirNodeKind::Dir(root_nodes) = &self.nodes[self.root].kind else {
            unreachable!()
        };
        root_nodes
    }

    fn stringify(&self) -> String {
        fn stringify(tree: &DirTree, node: Idx<DirNode>, output: &mut String, depth: usize) {
            (0..depth).for_each(|_| output.push_str("  "));
            match &tree.nodes[node].kind {
                DirNodeKind::File(_) => output.push_str(&format!(
                    "{},\n",
                    tree.nodes[node].path.file_stem().unwrap().to_string_lossy()
                )),
                DirNodeKind::Dir(items) => {
                    output.push_str(&format!(
                        "{}:\n",
                        tree.nodes[node]
                            .path
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| String::from("root"))
                    ));
                    for item in items.iter() {
                        stringify(tree, *item, output, depth + 1);
                    }
                    (0..depth).for_each(|_| output.push_str("  "));
                }
            }
        }
        let mut output = String::new();
        stringify(self, self.root, &mut output, 0);
        output
    }
}

struct ScanCtx<'db, 'a> {
    db: &'db dyn salsa::Database,
    tree: &'a mut ModuleTree<'db>,
    files: &'a indexmap::IndexMap<VfsPath, input::File>,
    dir_tree: &'a DirTree,
    root: input::Root,
}

impl<'db, 'a> ScanCtx<'db, 'a> {
    fn process_root(mut self) {
        let mut children = vec![];
        for entry in self.dir_tree.root_nodes().iter() {
            let module = self.process_module(*entry);
            if !module.is_root_module(self.db) {
                children.push(module);
            }
        }

        self.tree
            .children
            .insert(self.root.root_module(self.db).unwrap(), children);
    }
    fn process_module(&mut self, node: Idx<DirNode>) -> hir::Module<'db> {
        let node = &self.dir_tree.nodes[node];
        let name = node.path.file_stem().unwrap().to_string_lossy().to_string();
        match &node.kind {
            DirNodeKind::Dir(items) => {
                let origin = hir::ModuleOrigin::Directory {
                    path: node.path.clone(),
                    file: {
                        let path = node.path.join(&name);
                        if path.exists() {
                            Some(*self.files.get(&path).unwrap())
                        } else {
                            None
                        }
                    },
                };
                let file_path = if let hir::ModuleOrigin::Directory {
                    file: Some(file), ..
                } = origin
                {
                    Some(file.path(self.db))
                } else {
                    None
                };
                let module =
                    hir::Module::new(self.db, Symbol::new(self.db, name), self.root, origin);
                self.tree.insert_module_path(node.path.clone(), module);
                if let Some(path) = file_path {
                    self.tree.modules_by_paths.insert(path.clone(), module);
                }
                let mut children = vec![];
                for entry in items.iter() {
                    let child = self.process_module(*entry);
                    self.tree.parents.insert(child, module);
                    children.push(module);
                }
                self.tree.children.insert(module, children);
                module
            }
            DirNodeKind::File(file) => {
                if let (Some(root_file), Some(root_module)) =
                    (self.root.root_file(self.db), self.root.root_module(self.db))
                    && *file == root_file
                {
                    return root_module;
                }
                let module = hir::Module::new(
                    self.db,
                    Symbol::new(self.db, name),
                    self.root,
                    hir::ModuleOrigin::File(*file),
                );
                self.tree.insert_module_path(node.path.clone(), module);
                module
            }
        }
    }
}

struct ModuleTreeCtx<'db> {
    db: &'db dyn salsa::Database,
    tree: ModuleTree<'db>,
    krate: input::Crate,
}

impl<'db> ModuleTreeCtx<'db> {
    fn process(mut self) -> ModuleTree<'db> {
        for root in self.krate.roots(self.db) {
            self.process_root(*root);
        }

        self.insert_builtin_module();

        self.tree
    }

    fn insert_builtin_module(&mut self) {
        let fs_root_module = self
            .krate
            .fs_root(self.db)
            .unwrap()
            .root_module(self.db)
            .unwrap();
        let builtin_module = self
            .krate
            .builtin_root(self.db)
            .unwrap()
            .root_module(self.db)
            .unwrap();
        let children = self.tree.children.get_mut(&fs_root_module).unwrap();
        children.push(builtin_module)
    }

    fn process_root(&mut self, root: input::Root) {
        match root.origin(self.db) {
            RootOrigin::FileSystem(dir_path) => {
                self.process_fs_root(root, dir_path.as_path());
            }
            RootOrigin::Builtin => {
                self.process_fs_root(root, Path::new(""));
            }
            RootOrigin::Std => todo!(),
        }
    }

    fn process_virtual_root(&mut self, root: input::Root) -> Option<()> {
        Some(())
    }

    fn process_fs_root(&mut self, root: input::Root, dir_path: &Path) -> Option<()> {
        let (Some(root_module), Some(root_file)) =
            (root.root_module(self.db), root.root_file(self.db))
        else {
            return None;
        };
        self.tree
            .insert_module_path(root_file.path(self.db).clone(), root_module);

        let files = root.files_by_paths(self.db);
        let dir_tree = DirTree::new(files, dir_path, VfsPathKind::PathBuf);
        ScanCtx {
            db: self.db,
            tree: &mut self.tree,
            files,
            root,
            dir_tree: &dir_tree,
        }
        .process_root();

        Some(())
    }
}

#[salsa::tracked]
impl<'db> input::Crate {
    #[salsa::tracked(returns(ref))]
    pub fn module_tree(self, db: &'db dyn salsa::Database) -> ModuleTree<'db> {
        let tree = ModuleTree {
            parents: Default::default(),
            children: Default::default(),
            modules_by_paths: Default::default(),
            paths_by_modules: Default::default(),
        };

        ModuleTreeCtx {
            db,
            tree,
            krate: self,
        }
        .process()
    }
}

#[salsa::tracked]
impl<'db> input::Root {
    pub fn module_tree(self, db: &'db dyn salsa::Database) -> &ModuleTree<'db> {
        self.krate(db).module_tree(db)
    }

    #[salsa::tracked(returns(copy))]
    pub fn root_file(self, db: &'db dyn salsa::Database) -> Option<input::File> {
        match self.origin(db).clone() {
            RootOrigin::FileSystem(mut root_file_path) => {
                root_file_path.push("main.lopa");
                for file in self.files(db) {
                    if file.path(db).as_ref() == VfsPathRef::FileSystem(root_file_path.as_path()) {
                        return Some(*file);
                    }
                }
                None
            }
            RootOrigin::Builtin => {
                for file in self.files(db) {
                    if file.path(db).as_ref() == VfsPathRef::Virtual(Path::new("builtin.lopa")) {
                        return Some(*file);
                    }
                }
                None
            }
            RootOrigin::Std => todo!(),
        }
    }

    #[salsa::tracked(returns(copy))]
    pub fn root_module(self, db: &'db dyn salsa::Database) -> Option<hir::Module<'db>> {
        let root_file = self.root_file(db)?;
        Some(match self.origin(db) {
            RootOrigin::FileSystem(_) => hir::Module::new(
                db,
                Symbol::new(db, "root"),
                root_file.root(db),
                hir::ModuleOrigin::Root(root_file),
            ),
            RootOrigin::Builtin => hir::Module::new(
                db,
                Symbol::new(db, "builtin"),
                root_file.root(db),
                hir::ModuleOrigin::Root(root_file),
            ),
            RootOrigin::Std => todo!(),
        })
    }

    #[salsa::tracked(returns(ref))]
    pub fn files_by_paths(
        self,
        db: &'db dyn salsa::Database,
    ) -> indexmap::IndexMap<VfsPath, input::File> {
        self.files(db)
            .iter()
            .map(|file| (file.path(db).clone(), *file))
            .collect::<_>()
    }
}

#[salsa::tracked]
impl<'db> input::File {
    #[salsa::tracked(returns(copy))]
    pub fn module(self, db: &'db dyn salsa::Database) -> Option<hir::Module<'db>> {
        let module_tree = self.root(db).module_tree(db);
        module_tree.modules_by_paths.get(self.path(db)).cloned()
    }
}
impl<'db> hir::Module<'db> {
    fn replace_builtin_items(&self, db: &'db dyn salsa::Database, items: &mut Vec<hir::Item>) {
        let RootOrigin::Builtin = self.root(db).origin(db) else {
            return;
        };
        let "builtin" = self.name(db).value(db) else {
            return;
        };

        for item in items.iter_mut() {
            let hir::Item::Struct(struct_item) = item else {
                continue;
            };
            let contents = struct_item.contents(db);
            if contents.attribs.find(db, "builtin").is_none() {
                continue;
            }
            let Some(name) = struct_item.name(db) else {
                continue;
            };
            *item = hir::Item::Builtin(match name.value(db) {
                "Any" => hir::Builtin::Any,
                "Never" => hir::Builtin::Never,
                "Number" => hir::Builtin::Number,
                "Bool" => hir::Builtin::Bool,
                "String" => hir::Builtin::String,
                "Table" => hir::Builtin::Table,
                "Function" => hir::Builtin::Function,
                _ => {
                    continue;
                }
            });
        }
    }
}

#[salsa::tracked]
impl<'db> hir::Module<'db> {
    pub fn is_root_module(self, db: &'db dyn salsa::Database) -> bool {
        matches!(self.origin(db), hir::ModuleOrigin::Root(_))
    }

    /// Only explicitly defined items (useful for diagnostics).
    #[salsa::tracked(returns(copy))]
    pub fn inner_items(self, db: &'db dyn salsa::Database) -> hir::ItemList<'db> {
        match self.origin(db) {
            hir::ModuleOrigin::Root(file) | hir::ModuleOrigin::File(file) => {
                file.item_tree(db).items()
            }
            hir::ModuleOrigin::Directory { file, .. } => file
                .map(|f| f.item_tree(db).items())
                .unwrap_or_else(|| hir::ItemList::new(db, vec![])),
            hir::ModuleOrigin::Def(_) => self.items(db),
        }
    }

    /// All items of a module, including ones not explicitly defined (relevant for root and dir modules).
    #[salsa::tracked(returns(copy))]
    pub fn items(self, db: &'db dyn salsa::Database) -> hir::ItemList<'db> {
        match self.origin(db) {
            hir::ModuleOrigin::File(file) => file.item_tree(db).items(),
            hir::ModuleOrigin::Directory { file, .. } => {
                let mut child_items = self
                    .root(db)
                    .module_tree(db)
                    .children
                    .get(&self)
                    .unwrap()
                    .iter()
                    .map(|m| hir::Item::Module(*m))
                    .collect_vec();

                if let &Some(file) = file {
                    for &item in file.item_tree(db).items().items(db) {
                        child_items.push(item);
                    }
                }
                hir::ItemList::new(db, child_items)
            }
            hir::ModuleOrigin::Def(def) => def.file(db).item_tree(db).child_items(def.0).unwrap(),
            hir::ModuleOrigin::Root(file) => {
                let mut child_items = self
                    .root(db)
                    .module_tree(db)
                    .children
                    .get(&self)
                    .unwrap()
                    .iter()
                    .map(|m| hir::Item::Module(*m))
                    .collect_vec();

                for &item in file.item_tree(db).items().items(db) {
                    child_items.push(item);
                }
                self.replace_builtin_items(db, &mut child_items);
                hir::ItemList::new(db, child_items)
            }
        }
    }

    #[salsa::tracked(returns(copy))]
    pub fn parent(self, db: &'db dyn salsa::Database) -> Option<hir::Module<'db>> {
        let module_tree = self.root(db).module_tree(db);
        match self.origin(db) {
            hir::ModuleOrigin::Root(_) => None,
            hir::ModuleOrigin::File(_) | hir::ModuleOrigin::Directory { .. } => {
                module_tree.parents.get(&self).cloned()
            }
            hir::ModuleOrigin::Def(def) => Some(match def.container(db) {
                hir::ItemContainer::Module(parent) => parent,
                _ => unreachable!(),
            }),
        }
    }

    pub fn file(self, db: &'db dyn salsa::Database) -> Option<input::File> {
        Some(match self.origin(db) {
            hir::ModuleOrigin::File(file) | hir::ModuleOrigin::Root(file) => *file,
            hir::ModuleOrigin::Directory { file, .. } => return *file,
            hir::ModuleOrigin::Def(def) => def.file(db),
        })
    }
}

#[cfg(test)]
mod test {
    use std::sync::Arc;

    use salsa::Setter;

    use super::*;

    #[test]
    fn module_tree() {
        // let mut db = salsa::DatabaseImpl::default();
        // let krate = input::Crate::new(&db, vec![]);
        //
        // salsa::attach(&db, || {
        //     let module = root.root_module(&db).unwrap();
        //     dbg!(module.items(&db));
        // })
    }
}
