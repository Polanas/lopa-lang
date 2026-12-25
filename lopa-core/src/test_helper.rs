use std::{path::PathBuf, sync::Arc};

use salsa::Setter;

use crate::{
    input::{self, RootOrigin},
    vfs::VfsPath,
};

pub struct TestDb {
    pub db: salsa::DatabaseImpl,
    pub krate: input::Crate,
}

impl TestDb {
    pub fn file(&mut self, source: &str) -> input::File {
        let root = self.krate.fs_root(&self.db).unwrap();
        let file = input::File::new(
            &self.db,
            Arc::from(source),
            VfsPath::FileSystem(PathBuf::from("test/src/main.lopa")),
            root,
        );
        root.set_files(&mut self.db).to(vec![file]);
        file
    }
}

pub fn test_db() -> TestDb {
    let mut db = salsa::DatabaseImpl::new();

    let krate = input::Crate::new(&db, vec![]);
    {
        let builtin_root = input::Root::new(&db, vec![], RootOrigin::Builtin, krate);
        krate.push_root(&mut db, builtin_root);

        let builtin_file = input::File::new(
            &db,
            Arc::from(include_str!("../builtin.lopa")),
            VfsPath::Virtual(PathBuf::from("builtin.lopa")),
            builtin_root,
        );
        builtin_root.set_files(&mut db).to(vec![builtin_file]);
        krate.push_root(&mut db, builtin_root);
    }
    {
        let fs_root = input::Root::new(
            &db,
            vec![],
            RootOrigin::FileSystem(PathBuf::from("test/src")),
            krate,
        );
        krate.push_root(&mut db, fs_root);
    }

    TestDb { db, krate }
}
