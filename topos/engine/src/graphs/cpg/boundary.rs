//! Deterministic package/module/file boundary resolution for [`super::lite::LiteCpg`].
//!
//! Derives a [`BoundaryId`] purely from repository structure (`Cargo.toml` for
//! Rust, `package.json` for JS/TS, directory fallback otherwise) with per-directory
//! manifest caching so large repositories resolve in `O(dirs)` filesystem reads.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

/// Canonical containment boundary for a file or symbol within a repository.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct BoundaryId {
    /// Package or crate name (e.g. `Cargo.toml` `[package].name` or `package.json` `name`).
    pub package: String,
    /// Logical module path within the package (e.g. `rules::flow` for Rust, `src/checkout` for TS).
    pub module: String,
    /// Repo-relative POSIX-normalized file path.
    pub file: PathBuf,
}

#[derive(Debug, Clone)]
struct PackageRoot {
    name: String,
    root: PathBuf,
}

/// Cached resolver mapping repo-relative file paths to [`BoundaryId`]s.
pub struct BoundaryResolver {
    repo_root: PathBuf,
    default_package: String,
    rust_cache: HashMap<PathBuf, Option<PackageRoot>>,
    js_cache: HashMap<PathBuf, Option<PackageRoot>>,
}

impl BoundaryResolver {
    pub fn new(repo_root: &Path) -> Self {
        let default_package = repo_root
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("root")
            .to_string();
        Self {
            repo_root: repo_root.to_path_buf(),
            default_package,
            rust_cache: HashMap::new(),
            js_cache: HashMap::new(),
        }
    }

    /// Resolve a repo-relative `file` path and `language` into a deterministic [`BoundaryId`].
    pub fn resolve(&mut self, relative_path: &Path, language: &str) -> BoundaryId {
        let norm_rel = normalize_posix_path(relative_path);
        match language {
            "rust" => self.resolve_rust(&norm_rel),
            "typescript" | "javascript" => self.resolve_js_ts(&norm_rel),
            _ => self.resolve_generic(&norm_rel),
        }
    }

    fn resolve_rust(&mut self, rel: &Path) -> BoundaryId {
        let start_dir = rel.parent().unwrap_or_else(|| Path::new(""));
        let pkg = self.find_rust_package(start_dir);
        let (package, pkg_rel) = match pkg {
            Some(p) => {
                let inner = rel.strip_prefix(&p.root).unwrap_or(rel);
                (p.name, inner)
            }
            None => (self.default_package.clone(), rel),
        };
        let module = rust_module_path(pkg_rel);
        BoundaryId {
            package,
            module,
            file: rel.to_path_buf(),
        }
    }

    fn resolve_js_ts(&mut self, rel: &Path) -> BoundaryId {
        let start_dir = rel.parent().unwrap_or_else(|| Path::new(""));
        let pkg = self.find_js_package(start_dir);
        let (package, pkg_rel) = match pkg {
            Some(p) => {
                let inner = rel.strip_prefix(&p.root).unwrap_or(rel);
                (p.name, inner)
            }
            None => (self.default_package.clone(), rel),
        };
        let module = dir_module_path(pkg_rel);
        BoundaryId {
            package,
            module,
            file: rel.to_path_buf(),
        }
    }

    fn resolve_generic(&self, rel: &Path) -> BoundaryId {
        BoundaryId {
            package: self.default_package.clone(),
            module: dir_module_path(rel),
            file: rel.to_path_buf(),
        }
    }

    fn find_rust_package(&mut self, dir: &Path) -> Option<PackageRoot> {
        let mut chain = Vec::new();
        let mut cursor = dir.to_path_buf();
        let found = loop {
            if let Some(cached) = self.rust_cache.get(&cursor) {
                break cached.clone();
            }
            chain.push(cursor.clone());
            let manifest = self.repo_root.join(&cursor).join("Cargo.toml");
            if let Some(name) = parse_cargo_package_name(&manifest) {
                break Some(PackageRoot {
                    name,
                    root: cursor.clone(),
                });
            }
            match cursor.parent() {
                Some(parent) if parent != cursor => cursor = parent.to_path_buf(),
                _ => break None,
            }
        };
        for visited in chain {
            self.rust_cache.insert(visited, found.clone());
        }
        found
    }

    fn find_js_package(&mut self, dir: &Path) -> Option<PackageRoot> {
        let mut chain = Vec::new();
        let mut cursor = dir.to_path_buf();
        let found = loop {
            if let Some(cached) = self.js_cache.get(&cursor) {
                break cached.clone();
            }
            chain.push(cursor.clone());
            let manifest = self.repo_root.join(&cursor).join("package.json");
            if let Some(name) = parse_package_json_name(&manifest) {
                break Some(PackageRoot {
                    name,
                    root: cursor.clone(),
                });
            }
            match cursor.parent() {
                Some(parent) if parent != cursor => cursor = parent.to_path_buf(),
                _ => break None,
            }
        };
        for visited in chain {
            self.js_cache.insert(visited, found.clone());
        }
        found
    }
}

fn parse_cargo_package_name(manifest: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(manifest).ok()?;
    let doc: toml::Value = raw.parse().ok()?;
    doc.get("package")?
        .get("name")?
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn parse_package_json_name(manifest: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(manifest).ok()?;
    let doc: serde_json::Value = serde_json::from_str(&raw).ok()?;
    doc.get("name")?
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Normalize a path into a clean repo-relative POSIX path (`/` separators, no leading `./`).
pub(crate) fn normalize_posix_path(path: &Path) -> PathBuf {
    let mut parts = Vec::new();
    for comp in path.components() {
        if let Component::Normal(seg) = comp {
            parts.push(seg.to_string_lossy().into_owned());
        }
    }
    PathBuf::from(parts.join("/"))
}

/// Derive a Rust module path from a package-relative file path.
///
/// Examples:
/// - `src/lib.rs` / `src/main.rs` → `""` (crate root)
/// - `src/rules/flow.rs` → `"rules::flow"`
/// - `src/rules/mod.rs` → `"rules"`
fn rust_module_path(pkg_rel: &Path) -> String {
    let stripped = pkg_rel.strip_prefix("src").unwrap_or(pkg_rel);
    let stem = stripped.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let mut segments: Vec<String> = stripped
        .parent()
        .map(|p| {
            p.components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();

    if !matches!(stem, "" | "mod" | "lib" | "main") {
        segments.push(stem.to_string());
    }
    segments.join("::")
}

/// Derive a directory-based module path (POSIX `/` separators).
fn dir_module_path(pkg_rel: &Path) -> String {
    pkg_rel
        .parent()
        .map(|p| {
            p.components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_rust_crate_and_module_paths() {
        let dir = std::env::temp_dir().join(format!("topos_boundary_rust_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("crates/alpha/src/rules")).unwrap();
        std::fs::write(
            dir.join("crates/alpha/Cargo.toml"),
            "[package]\nname = \"alpha-core\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();

        let mut resolver = BoundaryResolver::new(&dir);
        let b_flow = resolver.resolve(Path::new("crates/alpha/src/rules/flow.rs"), "rust");
        assert_eq!(b_flow.package, "alpha-core");
        assert_eq!(b_flow.module, "rules::flow");
        assert_eq!(b_flow.file, PathBuf::from("crates/alpha/src/rules/flow.rs"));

        let b_mod = resolver.resolve(Path::new("crates/alpha/src/rules/mod.rs"), "rust");
        assert_eq!(b_mod.package, "alpha-core");
        assert_eq!(b_mod.module, "rules");

        let b_lib = resolver.resolve(Path::new("crates/alpha/src/lib.rs"), "rust");
        assert_eq!(b_lib.package, "alpha-core");
        assert_eq!(b_lib.module, "");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_typescript_package_and_module_paths() {
        let dir = std::env::temp_dir().join(format!("topos_boundary_ts_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("web/src/checkout")).unwrap();
        std::fs::write(
            dir.join("web/package.json"),
            r#"{"name": "@acme/web-ui", "version": "1.0.0"}"#,
        )
        .unwrap();

        let mut resolver = BoundaryResolver::new(&dir);
        let b = resolver.resolve(Path::new("web/src/checkout/Cart.tsx"), "typescript");
        assert_eq!(b.package, "@acme/web-ui");
        assert_eq!(b.module, "src/checkout");
        assert_eq!(b.file, PathBuf::from("web/src/checkout/Cart.tsx"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
