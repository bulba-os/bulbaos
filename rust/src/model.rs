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

/// Optional storefront metadata carried by package indexes and recipe
/// catalogs. Every field is optional and defaults, so indexes written before
/// the schema existed deserialize unchanged.
///
/// It is nested under `"store"` in JSON rather than flattened into the entry:
/// `RepoEntry`/`RecipeEntry` already have their own `size` (the artifact bytes)
/// and a flat field would collide with it.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct StoreMeta {
    /// Icon file path (absolute) or icon-theme name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Screenshot URLs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screenshots: Vec<String>,
    /// SPDX license identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// Project homepage URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// Long description; [`Meta::desc`] stays the short one-liner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Package size in bytes when it differs from the index entry's `size`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Upstream project version; [`Meta::version`] is the bulb package version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_version: Option<String>,
}

impl StoreMeta {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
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
    /// Storefront metadata; absent from indexes written before it existed.
    #[serde(default, skip_serializing_if = "StoreMeta::is_empty")]
    pub store: StoreMeta,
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
    /// Storefront metadata; absent from catalogs written before it existed.
    #[serde(default, skip_serializing_if = "StoreMeta::is_empty")]
    pub store: StoreMeta,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn full_store() -> StoreMeta {
        StoreMeta {
            icon: Some("/usr/share/icons/hicolor/128x128/apps/foo.png".into()),
            screenshots: vec![
                "https://example.com/foo-1.png".into(),
                "https://example.com/foo-2.png".into(),
            ],
            license: Some("GPL-3.0-only".into()),
            homepage: Some("https://example.com/foo".into()),
            summary: Some("Foo does foo things, at length.".into()),
            size: Some(12_345_678),
            upstream_version: Some("2.4.1".into()),
        }
    }

    #[test]
    fn old_index_without_store_metadata_loads_with_defaults() {
        // An index entry as written before the store schema existed.
        let old = r#"{"version":2,"packages":[{
            "name":"foo","version":"1.0","arch":"x86_64","release":1,
            "desc":"short","deps":[],"provides":[],"conflicts":[],"scripts":{},
            "file":"foo-1.0.bulb","size":42,"blake3":"00"
        }]}"#;
        let idx: RepoIndex = serde_json::from_str(old).unwrap();
        let store = &idx.packages[0].meta.store;
        assert_eq!(store, &StoreMeta::default());
        assert!(store.icon.is_none());
        assert!(store.screenshots.is_empty());
        assert!(store.license.is_none());
        assert!(store.homepage.is_none());
        assert!(store.summary.is_none());
        assert!(store.size.is_none());
        assert!(store.upstream_version.is_none());
        // Defaults are not written back, so old indexes reserialize unchanged.
        let value = serde_json::to_value(&idx).unwrap();
        assert!(value["packages"][0].get("store").is_none());
    }

    #[test]
    fn store_metadata_roundtrips_through_index_and_catalog() {
        let store = full_store();
        let index = RepoIndex {
            version: 2,
            packages: vec![RepoEntry {
                meta: Meta {
                    name: "foo".into(),
                    version: "1.0".into(),
                    arch: "x86_64".into(),
                    desc: "short".into(),
                    store: store.clone(),
                    ..Default::default()
                },
                file: "foo-1.0.bulb".into(),
                size: 42,
                blake3: "00".repeat(32),
                repo: String::new(),
                trust: None,
            }],
        };
        let value = serde_json::to_value(&index).unwrap();
        // The entry's own artifact size is untouched; the store size lives
        // under "store" instead of colliding with it.
        assert_eq!(value["packages"][0]["size"], 42);
        assert_eq!(value["packages"][0]["store"]["size"], 12_345_678);
        assert_eq!(value["packages"][0]["store"]["license"], "GPL-3.0-only");
        let back: RepoIndex = serde_json::from_value(value).unwrap();
        assert_eq!(back.packages[0].meta.store, store);
        assert_eq!(back.packages[0].size, 42);

        let catalog = RecipeCatalog {
            version: 1,
            recipes: vec![RecipeEntry {
                name: "foo".into(),
                version: "1.0".into(),
                desc: "short".into(),
                deps: vec![],
                file: "foo-1.0.toml".into(),
                size: 7,
                blake3: "00".repeat(32),
                store: store.clone(),
                repo: String::new(),
                trust: None,
            }],
        };
        let json = serde_json::to_string(&catalog).unwrap();
        let back: RecipeCatalog = serde_json::from_str(&json).unwrap();
        assert_eq!(back.recipes[0].store, store);
        assert_eq!(back.recipes[0].size, 7);
    }

    #[test]
    fn partial_store_metadata_defaults_the_rest() {
        let meta: Meta =
            serde_json::from_str(r#"{"name":"foo","version":"1.0","store":{"license":"MIT"}}"#)
                .unwrap();
        assert_eq!(meta.store.license.as_deref(), Some("MIT"));
        assert_eq!(meta.store.icon, None);
        assert!(meta.store.screenshots.is_empty());
        assert_eq!(meta.store.size, None);
    }
}
