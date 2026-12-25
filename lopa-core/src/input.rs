use std::{path::PathBuf, sync::Arc};

use salsa::Setter;

use crate::vfs::VfsPath;

#[salsa::input]
pub struct File {
    #[returns(ref)]
    pub contents: Arc<str>,
    #[returns(ref)]
    pub path: VfsPath,
    #[returns(copy)]
    pub root: Root,
}

impl std::fmt::Debug for File {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("File").field(&self.0).finish()
    }
}

#[salsa::input]
pub struct Root {
    #[returns(ref)]
    pub files: Vec<File>,
    #[returns(ref)]
    pub origin: RootOrigin,
    #[returns(copy)]
    pub krate: Crate,
}

#[derive(salsa::SalsaValue, Clone, PartialEq, Eq, Hash)]
pub enum RootOrigin {
    FileSystem(PathBuf),
    Builtin,
    Std,
}

impl RootOrigin {
    pub fn path(&self) -> Option<&std::path::Path> {
        if let Self::FileSystem(path_buf) = self {
            Some(path_buf.as_path())
        } else {
            None
        }
    }
}

impl std::fmt::Debug for Root {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Root").field(&self.0).finish()
    }
}

#[salsa::input]
pub struct Crate {
    #[returns(ref)]
    pub roots: Vec<Root>,
}

#[salsa::tracked]
impl<'db> Crate {
    #[salsa::tracked(returns(copy))]
    pub fn fs_root(self, db: &'db dyn salsa::Database) -> Option<Root> {
        self.roots(db)
            .iter()
            .find(|r| matches!(r.origin(db), RootOrigin::FileSystem(_)))
            .copied()
    }

    #[salsa::tracked(returns(copy))]
    pub fn builtin_root(self, db: &'db dyn salsa::Database) -> Option<Root> {
        self.roots(db)
            .iter()
            .find(|r| matches!(r.origin(db), RootOrigin::Builtin))
            .copied()
    }

    #[salsa::tracked(returns(copy))]
    pub fn std_root(self, db: &'db dyn salsa::Database) -> Option<Root> {
        self.roots(db)
            .iter()
            .find(|r| matches!(r.origin(db), RootOrigin::Std))
            .copied()
    }

    pub fn push_root(self, db: &'db mut dyn salsa::Database, root: Root) {
        let mut roots = self.roots(db).clone();
        roots.push(root);
        self.set_roots(db).to(roots);
    }
}
