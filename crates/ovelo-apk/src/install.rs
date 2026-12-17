//! Install records and content-hash storage (design doc §03 step 5).
//!
//! Layout under `store_root`:
//! - `apks/<sha256>` — original APK bytes by content hash (never rewritten)
//! - `derived/<sha256>/` — resource index / AOT cache for that APK
//! - `apps/<package>@<signer>/current` — version record, switched atomically
//!
//! Updates to an existing package+signer identity require the same signer;
//! a failed install keeps the previously active version.

use std::path::{Path, PathBuf};

use ovelo_error::{ErrorCategory, OveloError, Phase, Result};
use sha2::{Digest, Sha256};

fn err(cause: impl Into<String>) -> OveloError {
    OveloError::new(ErrorCategory::PkgInvalid, Phase::Install, cause)
}

fn io_err(op: &str, e: std::io::Error) -> OveloError {
    OveloError::new(
        ErrorCategory::HostCrash,
        Phase::Install,
        format!("install.io.{op}"),
    )
    .with_detail(e.to_string())
}

/// The installed-app identity: package name + signer fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AppId {
    /// Android package name.
    pub package: String,
    /// Canonical signer fingerprint: sorted SHA-256 cert hashes joined by `+`
    /// (one element for single-signer APKs).
    pub signer: String,
}

impl AppId {
    fn dir_name(&self) -> String {
        let pkg: String = self
            .package
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if self.signer.contains('+') {
            // Multi-signer: hash so distinct signer sets cannot collide.
            use sha2::Digest;
            let h: String = sha2::Sha256::digest(self.signer.as_bytes())
                .iter()
                .take(8)
                .map(|b| format!("{b:02x}"))
                .collect();
            format!("{pkg}@{h}")
        } else {
            // Legacy layout for single signers (must not change: existing
            // installs are reachable only through this name).
            format!("{pkg}@{}", &self.signer[..16.min(self.signer.len())])
        }
    }
}

/// One stored split APK of an install (§03 splits).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSplit {
    /// `split` attribute (`""` for the base APK).
    pub name: String,
    /// Content hash of the stored split.
    pub sha256: String,
}

/// Record describing one installed version.
#[derive(Debug, Clone)]
pub struct InstallRecord {
    /// App identity.
    pub app: AppId,
    /// versionCode from the manifest.
    pub version_code: i64,
    /// SHA-256 of the stored APK bytes.
    pub apk_sha256: String,
    /// Package-relative path of the active APK in `apks/`.
    pub apk_path: PathBuf,
    /// Directory for derived artifacts (resource index, AOT cache).
    pub derived_dir: PathBuf,
    /// Unix seconds when this version was committed.
    pub installed_at: u64,
    /// Split APKs installed alongside the base (empty for single APKs).
    pub splits: Vec<StoredSplit>,
}

/// On-disk install store.
#[derive(Debug, Clone)]
pub struct InstallStore {
    root: PathBuf,
}

impl InstallStore {
    /// Open (or create) a store at `root`.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        for d in ["apks", "derived", "apps"] {
            std::fs::create_dir_all(root.join(d)).map_err(|e| io_err("mkdir", e))?;
        }
        Ok(Self { root })
    }

    /// Store APK bytes by content hash; returns the sha256 hex.
    pub fn store_apk(&self, bytes: &[u8]) -> Result<String> {
        let hash = Sha256::digest(bytes);
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        let dst = self.root.join("apks").join(&hex);
        if !dst.exists() {
            let tmp = self.root.join("apks").join(format!("{hex}.tmp"));
            std::fs::write(&tmp, bytes).map_err(|e| io_err("write_apk", e))?;
            std::fs::rename(&tmp, &dst).map_err(|e| io_err("rename_apk", e))?;
        }
        Ok(hex)
    }

    /// Derived-artifacts directory for an APK hash (created on demand).
    pub fn derived_dir(&self, apk_sha256: &str) -> Result<PathBuf> {
        let d = self.root.join("derived").join(apk_sha256);
        std::fs::create_dir_all(&d).map_err(|e| io_err("mkdir_derived", e))?;
        Ok(d)
    }

    /// Every installed app with a readable `current` record.
    pub fn installed(&self) -> Vec<InstallRecord> {
        let mut out = Vec::new();
        let Ok(rd) = std::fs::read_dir(self.root.join("apps")) else {
            return out;
        };
        for e in rd.flatten() {
            let Ok(text) = std::fs::read_to_string(e.path().join("current")) else {
                continue;
            };
            if let Ok(r) = parse_record(&text, &self.root) {
                out.push(r);
            }
        }
        out
    }

    /// Current install record for `app`, if any.
    pub fn current(&self, app: &AppId) -> Result<Option<InstallRecord>> {
        let cur = self.app_dir(app).join("current");
        if !cur.exists() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&cur).map_err(|e| io_err("read_current", e))?;
        Ok(Some(parse_record(&text, &self.root)?))
    }

    /// Commit `apk_sha256` as the active version for `app`.
    ///
    /// `signer` is the verified signer fingerprint of this APK. When a record
    /// already exists it must have the same signer; a different signer is a
    /// `PKG_SIGNATURE` rejection and the previous version stays active.
    pub fn commit(
        &self,
        app: &AppId,
        version_code: i64,
        apk_sha256: &str,
        signer: &str,
    ) -> Result<InstallRecord> {
        self.commit_splits(app, version_code, apk_sha256, signer, &[])
    }

    /// `commit` with the resolved split set recorded alongside the base.
    pub fn commit_splits(
        &self,
        app: &AppId,
        version_code: i64,
        apk_sha256: &str,
        signer: &str,
        splits: &[StoredSplit],
    ) -> Result<InstallRecord> {
        for s in splits {
            if !self.root.join("apks").join(&s.sha256).exists() {
                return Err(err("install.split.absent").with_detail(s.sha256.clone()));
            }
        }
        if app.signer != signer {
            return Err(OveloError::new(
                ErrorCategory::PkgSignature,
                Phase::Install,
                "install.signer.mismatch",
            ));
        }
        if let Some(cur) = self.current(app)? {
            if cur.app.signer != signer {
                return Err(OveloError::new(
                    ErrorCategory::PkgSignature,
                    Phase::Install,
                    "install.signer.changed",
                ));
            }
        }
        let record = InstallRecord {
            app: app.clone(),
            version_code,
            apk_sha256: apk_sha256.to_string(),
            apk_path: self.root.join("apks").join(apk_sha256),
            derived_dir: self.derived_dir(apk_sha256)?,
            installed_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            splits: splits.to_vec(),
        };
        if !record.apk_path.exists() {
            return Err(err("install.apk.absent"));
        }
        let dir = self.app_dir(app);
        std::fs::create_dir_all(&dir).map_err(|e| io_err("mkdir_app", e))?;
        // Unique tmp name per call: concurrent commits must never share a path.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let tmp = dir.join(format!(
            "current.tmp.{}.{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let cur = dir.join("current");
        if let Err(e) = std::fs::write(&tmp, render_record(&record)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(io_err("write_record", e));
        }
        // Atomic switch of the active-version reference.
        if let Err(e) = std::fs::rename(&tmp, &cur) {
            let _ = std::fs::remove_file(&tmp);
            return Err(io_err("rename_record", e));
        }
        Ok(record)
    }

    /// Read stored APK bytes for a record.
    pub fn apk_bytes(&self, record: &InstallRecord) -> Result<Vec<u8>> {
        std::fs::read(&record.apk_path).map_err(|e| io_err("read_apk", e))
    }

    /// Resolve the pinned APK path for bytecode analysis of an installed
    /// package. Analysis tools must read the artifact the runtime actually
    /// runs — the hash in the app's `current` record — never a blob picked
    /// by scanning `apks/`: stale blobs from superseded installs share the
    /// store, and analyzing one produces internally-consistent-but-wrong
    /// conclusions (cont.630). Errors when the package is not installed or
    /// the pinned blob is missing, rather than falling back to any scan.
    pub fn analysis_apk_path(&self, package: &str) -> Result<std::path::PathBuf> {
        let apps = self.root.join("apps");
        let mut found = None;
        if let Ok(rd) = std::fs::read_dir(&apps) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if let Some((pkg, signer)) = name.split_once('@') {
                    if pkg == package {
                        let app = AppId {
                            package: pkg.to_string(),
                            signer: signer.to_string(),
                        };
                        if let Some(rec) = self.current(&app)? {
                            found = Some(rec);
                            break;
                        }
                    }
                }
            }
        }
        let rec = found.ok_or_else(|| err("install.app.absent").with_detail(package.to_string()))?;
        if !rec.apk_path.exists() {
            return Err(err("install.pinned_apk.missing").with_detail(rec.apk_sha256.clone()));
        }
        Ok(rec.apk_path)
    }

    /// Read a stored split's bytes by name (`""` = the base APK).
    pub fn split_bytes(&self, record: &InstallRecord, name: &str) -> Result<Vec<u8>> {
        let sha = if name.is_empty() {
            &record.apk_sha256
        } else {
            &record
                .splits
                .iter()
                .find(|s| s.name == name)
                .ok_or_else(|| err("install.split.missing").with_detail(name.to_string()))?
                .sha256
        };
        std::fs::read(self.root.join("apks").join(sha)).map_err(|e| io_err("read_split", e))
    }

    /// Full removal of an app's records (apk bytes stay — content-addressed,
    /// shared with other apps).
    pub fn remove(&self, app: &AppId) -> Result<()> {
        let dir = self.app_dir(app);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| io_err("remove_app", e))?;
        }
        Ok(())
    }

    /// Store root path.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The app's directory in the store (`apps/<pkg>@<signer>`): its
    /// `data/` subtree is the runtime data dir.
    pub fn app_dir(&self, app: &AppId) -> PathBuf {
        self.root.join("apps").join(app.dir_name())
    }
}

fn render_record(r: &InstallRecord) -> String {
    // Simple key=value record; values are already validated/hex or decimal.
    let mut out = format!(
        "package={}\nsigner={}\nversion_code={}\napk_sha256={}\ninstalled_at={}\n",
        r.app.package, r.app.signer, r.version_code, r.apk_sha256, r.installed_at
    );
    for s in &r.splits {
        out.push_str(&format!("split={}@{}\n", s.name, s.sha256));
    }
    out
}

fn parse_record(text: &str, root: &Path) -> Result<InstallRecord> {
    let mut package = None;
    let mut signer = None;
    let mut version_code = None;
    let mut apk_sha256 = None;
    let mut installed_at = 0;
    let mut splits = Vec::new();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k {
            "package" => package = Some(v.to_string()),
            "signer" => signer = Some(v.to_string()),
            "version_code" => version_code = v.parse().ok(),
            "apk_sha256" => apk_sha256 = Some(v.to_string()),
            "installed_at" => installed_at = v.parse().unwrap_or(0),
            "split" => {
                if let Some((name, sha)) = v.rsplit_once('@') {
                    splits.push(StoredSplit {
                        name: name.to_string(),
                        sha256: sha.to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    let app = AppId {
        package: package.ok_or_else(|| err("install.record.corrupt"))?,
        signer: signer.ok_or_else(|| err("install.record.corrupt"))?,
    };
    let hash = apk_sha256.ok_or_else(|| err("install.record.corrupt"))?;
    Ok(InstallRecord {
        app,
        version_code: version_code.ok_or_else(|| err("install.record.corrupt"))?,
        apk_sha256: hash.clone(),
        apk_path: root.join("apks").join(&hash),
        derived_dir: root.join("derived").join(&hash),
        installed_at,
        splits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> AppId {
        AppId {
            package: "com.test.app".into(),
            signer: "aa".repeat(32),
        }
    }

    #[test]
    fn install_commit_and_reload() {
        let dir = tempfile_dir();
        let store = InstallStore::open(&dir).unwrap();
        let hash = store.store_apk(b"apk-bytes-v1").unwrap();
        let rec = store.commit(&app(), 1, &hash, &"aa".repeat(32)).unwrap();
        assert_eq!(rec.version_code, 1);
        let loaded = store.current(&app()).unwrap().unwrap();
        assert_eq!(loaded.apk_sha256, hash);
        assert_eq!(store.apk_bytes(&loaded).unwrap(), b"apk-bytes-v1");
    }

    #[test]
    fn analysis_apk_path_uses_pinned_record_not_blob_scan() {
        // Artifact-version regression guard (cont.630): with several
        // superseded blobs in the store, analysis must resolve exactly the
        // hash the `current` record pins — a hash-scan of `apks/` can pick
        // a stale build whose classes differ from the running one.
        let dir = tempfile_dir();
        let store = InstallStore::open(&dir).unwrap();
        let stale = store.store_apk(b"stale-build").unwrap();
        let pinned = store.store_apk(b"pinned-build").unwrap();
        assert_ne!(stale, pinned);
        store.commit(&app(), 1, &pinned, &"aa".repeat(32)).unwrap();
        let resolved = store.analysis_apk_path("com.test.app").unwrap();
        assert_eq!(resolved, store.root().join("apks").join(&pinned));
        assert_ne!(resolved, store.root().join("apks").join(&stale));
        assert!(store.analysis_apk_path("com.absent.app").is_err());
    }

    #[test]
    fn rejects_signer_change() {
        let dir = tempfile_dir();
        let store = InstallStore::open(&dir).unwrap();
        let hash = store.store_apk(b"v1").unwrap();
        store.commit(&app(), 1, &hash, &"aa".repeat(32)).unwrap();
        // Different app.signer → rejected, and the identity lookup itself is keyed by signer.
        let other = AppId {
            package: "com.test.app".into(),
            signer: "bb".repeat(32),
        };
        assert!(store.commit(&other, 2, &hash, &"bb".repeat(32)).is_ok()); // different identity is a separate app
                                                                           // Same identity dir but mismatched caller arg → reject
        let e = store
            .commit(&app(), 2, &hash, &"bb".repeat(32))
            .unwrap_err();
        assert_eq!(e.category(), ErrorCategory::PkgSignature);
        // Old record still active.
        assert_eq!(store.current(&app()).unwrap().unwrap().version_code, 1);
    }

    #[test]
    fn dedups_apk_storage() {
        let dir = tempfile_dir();
        let store = InstallStore::open(&dir).unwrap();
        let h1 = store.store_apk(b"same").unwrap();
        let h2 = store.store_apk(b"same").unwrap();
        assert_eq!(h1, h2);
    }

    fn tempfile_dir() -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let d = std::env::temp_dir().join(format!(
            "ovelo-apk-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}

#[cfg(test)]
mod split_tests {
    use super::*;

    fn sapp() -> AppId {
        AppId {
            package: "com.test.split".into(),
            signer: "aa".repeat(32),
        }
    }

    fn sdir() -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let d = std::env::temp_dir().join(format!(
            "ovelo-apk-split-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn splits_round_trip_in_record() {
        let dir = sdir();
        let store = InstallStore::open(&dir).unwrap();
        let base = store.store_apk(b"base").unwrap();
        let abi = store.store_apk(b"abi").unwrap();
        let rec = store
            .commit_splits(
                &sapp(),
                1,
                &base,
                &"aa".repeat(32),
                &[StoredSplit {
                    name: "config.arm64-v8a".into(),
                    sha256: abi,
                }],
            )
            .unwrap();
        let loaded = store.current(&sapp()).unwrap().unwrap();
        assert_eq!(loaded.splits.len(), 1);
        assert_eq!(store.split_bytes(&loaded, "").unwrap(), b"base");
        assert_eq!(
            store.split_bytes(&loaded, "config.arm64-v8a").unwrap(),
            b"abi"
        );
        assert!(store.split_bytes(&loaded, "config.en").is_err());
        drop(rec);
    }

    #[test]
    fn commit_splits_rejects_unstored_split() {
        let dir = sdir();
        let store = InstallStore::open(&dir).unwrap();
        let base = store.store_apk(b"base").unwrap();
        assert!(store
            .commit_splits(
                &sapp(),
                1,
                &base,
                &"aa".repeat(32),
                &[StoredSplit {
                    name: "config.en".into(),
                    sha256: "cd".repeat(32)
                }],
            )
            .is_err());
    }
}

/// Content-addressed store pins: sha256 naming exact, idempotent
/// re-store, byte-exact retrieval.
#[cfg(test)]
mod store_probe_tests {
    use super::InstallStore as Store;

    #[test]
    fn probe_store_content_addressed() {
        let dir = std::env::temp_dir().join(format!("ovelo-store-{}-{}", std::process::id(), "pin"));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir).unwrap();
        let payload = b"fake-apk-bytes-123";
        let h1 = store.store_apk(payload).unwrap();
        // hash is sha256 hex of content
        use sha2::{Digest, Sha256};
        let want: String = Sha256::digest(payload).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(h1, want, "content-addressed exact");
        // idempotent
        let h2 = store.store_apk(payload).unwrap();
        assert_eq!(h1, h2, "idempotent");
        // bytes on disk exact
        let ondisk = std::fs::read(dir.join("apks").join(&h1)).unwrap();
        assert_eq!(ondisk, payload, "byte-exact");
        // no tmp litter
        let litter: Vec<_> = std::fs::read_dir(dir.join("apks")).unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(litter.is_empty(), "no tmp litter");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
