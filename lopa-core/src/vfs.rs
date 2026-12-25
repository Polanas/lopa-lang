use bimap::BiMap;
use salsa::Setter;
use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use super::input;

pub struct Vfs {
    pub contents: HashMap<input::File, FileContent>,
    pub files: BiMap<input::File, VfsPath>,
    pub krate: Option<input::Crate>,
}

impl Vfs {
    pub fn new() -> Self {
        Self {
            files: Default::default(),
            contents: Default::default(),
            krate: Default::default(),
        }
    }

    pub fn file_by_path(&self, path: &Path) -> Option<input::File> {
        self.files.get_by_right(path).copied()
    }

    pub fn path_by_file(&self, file: input::File) -> &VfsPath {
        self.files.get_by_left(&file).unwrap()
    }

    pub fn content_by_file(&self, file: input::File) -> &FileContent {
        &self.contents[&file]
    }

    pub fn set_crate(&mut self, krate: input::Crate) {
        self.krate = Some(krate);
    }

    pub fn fs_root(&self, db: &dyn salsa::Database) -> Option<input::Root> {
        self.krate?.fs_root(db)
    }

    pub fn set_fs_root(&mut self, db: &mut dyn salsa::Database, root: input::Root) -> Option<()> {
        self.krate?.push_root(db, root);
        Some(())
    }

    pub fn insert_builtin_file(
        &mut self,
        db: &mut dyn salsa::Database,
        path: VfsPath,
        content: String,
    ) -> Option<()> {
        let root = match self.krate.and_then(|c| c.builtin_root(db)) {
            Some(root) => root,
            None => {
                let root = input::Root::new(db, vec![], input::RootOrigin::Builtin, self.krate?);
                self.krate?.push_root(db, root);
                root
            }
        };
        let file_content = FileContent::new(content);
        let file = input::File::new(db, file_content.content.clone(), path.clone(), root);
        self.files.insert(file, file.path(db).clone());
        self.contents.insert(file, file_content);

        Some(())
    }

    pub fn insert_file(
        &mut self,
        path: VfsPath,
        content: String,
        db: &mut dyn salsa::Database,
    ) -> Option<input::File> {
        let source_root = self.krate?.fs_root(db)?;
        let file_content = FileContent::new(content);
        let file = input::File::new(db, file_content.content.clone(), path.clone(), source_root);
        self.files.insert(file, path);
        self.contents.insert(file, file_content);
        Some(file)
    }

    pub fn set_content(
        &mut self,
        db: &mut dyn salsa::Database,
        file: input::File,
        content: String,
    ) {
        let content = FileContent::new(content);
        file.set_contents(db).to(content.content.clone());
        self.contents.insert(file, content);
    }

    pub fn change_content(
        &mut self,
        db: &mut dyn salsa::Database,
        file: input::File,
        new_text: &str,
        range: Option<Range<usize>>,
    ) {
        match range {
            Some(range) => {
                let content = self.contents.remove(&file).unwrap();
                let mut text = content.content.to_string();
                text.replace_range(range, new_text);
                let content = FileContent::new(text);
                file.set_contents(db).to(content.content.clone());
                self.contents.insert(file, content);
            }
            None => {
                self.set_content(db, file, new_text.to_string());
            }
        }
    }
}

impl Default for Vfs {
    fn default() -> Self {
        Self::new()
    }
}

pub struct FileContent {
    content: Arc<str>,
    line_starts: Vec<usize>,
}

fn line_starts(content: &str) -> Vec<usize> {
    let mut it = content.bytes();
    let mut line_starts = vec![0];
    let mut count = 0;
    while let Some(byte) = it.next() {
        match byte {
            b'\n' | b'\r' => {
                if byte == b'\r' {
                    it.next();
                    count += 1;
                }
                line_starts.push(count + 1);
            }
            _ => {}
        }
        count += 1;
    }
    line_starts
}

impl FileContent {
    pub fn new(content: String) -> Self {
        let line_starts = line_starts(&content);
        Self {
            content: Arc::from(content),
            line_starts,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.content
    }

    pub fn len(&self) -> usize {
        self.content.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn line_col_by_pos(&self, pos: u32) -> (u32, u32) {
        let pos = pos as usize;
        let line = self
            .line_starts
            .partition_point(|&i| i <= pos)
            .saturating_sub(1);
        let col = pos - self.line_starts[line];
        (line as _, col as _)
    }

    pub fn pos_by_line_col(&self, line: u32, col: u32) -> u32 {
        let (line, col) = (line as usize, col as usize);
        let pos = self.line_starts.get(line).copied().unwrap_or(0);
        (pos + col) as u32
    }

    pub fn content(&self) -> &str {
        &self.content
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, salsa::SalsaValue, Hash)]
pub enum VfsPathKind {
    PathBuf,
    Virtual,
}

impl VfsPathKind {
    #[allow(clippy::new_ret_no_self)]
    pub fn new(&self, path: PathBuf) -> VfsPath {
        match self {
            VfsPathKind::PathBuf => VfsPath::FileSystem(path),
            VfsPathKind::Virtual => VfsPath::Virtual(path),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, salsa::SalsaValue, Hash)]
pub enum VfsPath {
    FileSystem(PathBuf),
    Virtual(PathBuf),
}

impl std::borrow::Borrow<Path> for VfsPath {
    fn borrow(&self) -> &Path {
        self.as_path()
    }
}

#[derive(PartialEq, Eq, Debug, Hash)]
pub enum VfsPathRef<'a> {
    FileSystem(&'a Path),
    Virtual(&'a Path),
}

impl<'a> VfsPathRef<'a> {
    pub fn to_owned(self) -> VfsPath {
        match self {
            VfsPathRef::FileSystem(path) => VfsPath::FileSystem(path.to_path_buf()),
            VfsPathRef::Virtual(path) => VfsPath::Virtual(path.to_path_buf()),
        }
    }

    pub fn parent(&self) -> Option<Self> {
        match self {
            Self::FileSystem(path) => path.parent().map(Self::FileSystem),
            Self::Virtual(path) => path.parent().map(Self::Virtual),
        }
    }

    pub fn strip_prefix(
        &self,
        base: impl AsRef<Path>,
    ) -> Result<Self, std::path::StripPrefixError> {
        match self {
            Self::FileSystem(path) => path.strip_prefix(base).map(Self::FileSystem),
            Self::Virtual(path) => path.strip_prefix(base).map(Self::Virtual),
        }
    }

    pub fn components(&self) -> std::path::Components {
        match self {
            Self::FileSystem(path) | Self::Virtual(path) => path.components(),
        }
    }

    pub fn file_stem(&self) -> Option<&std::ffi::OsStr> {
        match self {
            VfsPathRef::FileSystem(path) => path.file_stem(),
            VfsPathRef::Virtual(path) => path.file_stem(),
        }
    }
}

impl VfsPath {
    pub fn as_path(&self) -> &Path {
        match self {
            Self::FileSystem(path_buf) | Self::Virtual(path_buf) => path_buf.as_path(),
        }
    }

    pub fn as_ref(&self) -> VfsPathRef<'_> {
        match self {
            VfsPath::FileSystem(path_buf) => VfsPathRef::FileSystem(path_buf.as_path()),
            VfsPath::Virtual(path_buf) => VfsPathRef::Virtual(path_buf.as_path()),
        }
    }

    pub fn file_stem(&self) -> Option<&std::ffi::OsStr> {
        match self {
            VfsPath::FileSystem(path_buf) => path_buf.file_stem(),
            VfsPath::Virtual(path_buf) => path_buf.file_stem(),
        }
    }

    pub fn join(&self, path: impl AsRef<Path>) -> Self {
        match self {
            VfsPath::FileSystem(path_buf) => Self::FileSystem(path_buf.join(path)),
            VfsPath::Virtual(path_buf) => Self::Virtual(path_buf.join(path)),
        }
    }

    pub fn exists(&self) -> bool {
        match self {
            VfsPath::FileSystem(path_buf) | VfsPath::Virtual(path_buf) => path_buf.exists(),
        }
    }

    pub fn kind(&self) -> VfsPathKind {
        match self {
            VfsPath::FileSystem(_) => VfsPathKind::PathBuf,
            VfsPath::Virtual(_) => VfsPathKind::Virtual,
        }
    }
}
