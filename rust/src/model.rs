use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntry {
    /// Path relative to the filesystem root, without a leading slash.
    pub path: String,
    /// file | dir | symlink | hardlink
    pub kind: String,
    #[serde(default)]
    pub mode: u32,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub blake3: String,
    #[serde(default)]
    pub link: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Meta {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub arch: String,
    #[serde(default)]
    pub release: u32,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub deps: Vec<String>,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub scripts: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Manifest {
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum RepoTrust {
    Official,
    Verified,
    Community,
    Local,
}

impl RepoTrust {
    pub fn rank(self) -> u8 {
        match self {
            Self::Official => 3,
            Self::Verified => 2,
            Self::Community => 1,
            Self::Local => 0,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Official => "official",
            Self::Verified => "verified",
            Self::Community => "community",
            Self::Local => "local",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RepoKind {
    #[default]
    Package,
    Recipe,
}

impl RepoKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Package => "package",
            Self::Recipe => "recipe",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeEntry {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub deps: Vec<String>,
    pub file: String,
    pub size: u64,
    pub blake3: String,
    #[serde(skip)]
    pub repo: String,
    #[serde(skip)]
    pub trust: Option<RepoTrust>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeCatalog {
    pub version: u32,
    #[serde(default)]
    pub recipes: Vec<RecipeEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoEntry {
    #[serde(flatten)]
    pub meta: Meta,
    pub file: String,
    pub size: u64,
    pub blake3: String,
    #[serde(skip)]
    pub repo: String,
    #[serde(skip)]
    pub trust: Option<RepoTrust>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoIndex {
    pub version: u32,
    #[serde(default)]
    pub packages: Vec<RepoEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Installed {
    pub meta: Meta,
    pub files: Vec<FileEntry>,
    #[serde(default)]
    pub explicit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct State {
    #[serde(default)]
    pub packages: BTreeMap<String, Installed>,
}

impl State {
    pub fn get(&self, name: &str) -> Option<&Installed> {
        self.packages.get(name)
    }

    pub fn insert(&mut self, inst: Installed) {
        self.packages.insert(inst.meta.name.clone(), inst);
    }

    pub fn remove(&mut self, name: &str) -> Option<Installed> {
        self.packages.remove(name)
    }

    pub fn owners(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (name, inst) in &self.packages {
            for f in &inst.files {
                out.insert(f.path.clone(), name.clone());
            }
        }
        out
    }

    pub fn owned_by_other(&self, name: &str, path: &str) -> bool {
        self.packages.iter().any(|(owner, installed)| {
            owner.as_str() != name && installed.files.iter().any(|file| file.path == path)
        })
    }
}

impl RepoIndex {
    pub fn find(&self, name: &str) -> Vec<&RepoEntry> {
        self.packages
            .iter()
            .filter(|p| p.meta.name == name)
            .collect()
    }
}
