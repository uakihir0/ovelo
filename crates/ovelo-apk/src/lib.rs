//! ovelo-apk — APK inspection, signature verification and install records.
//!
//! Implements design doc §03 (APK Installation and Updates): ZIP central
//! directory validation, binary `AndroidManifest.xml` / `resources.arsc`
//! parsing, APK Signature Scheme v2 verification, and the content-hash
//! install store with same-signer updates.

pub mod arsc;
pub mod install;
pub mod manifest;
pub mod sig;
pub mod splits;
pub mod zip;

pub use arsc::{parse_arsc, ResourcePackage};
pub use install::{AppId, InstallRecord, InstallStore, StoredSplit};
pub use manifest::{parse_manifest, Element, ManifestInfo, Value};
pub use sig::{
    has_v2_signature, has_v3_signature, verify_v1, verify_v2, verify_v3, SignerInfo,
};
pub use splits::{
    install_split_set, resolve_splits, split_kind, validate_split_set, DeviceProfile, SplitInput,
    SplitKind, SplitMember,
};
pub use zip::{parse_central_directory, read_entry, CentralEntry, ZipLimits};

use ovelo_error::{ErrorCategory, OveloError, Phase, Result};

/// Summary of an APK produced by `inspect_apk` (design doc §03 step 4's
/// "compatibility check" input).
#[derive(Debug, Clone)]
pub struct ApkInfo {
    /// Parsed manifest fields.
    pub manifest: ManifestInfo,
    /// Entry names, in archive order.
    pub entries: Vec<String>,
    /// `classes*.dex` entries, in name order (fixed class lookup order).
    pub dex_entries: Vec<String>,
    /// ABIs under `lib/` (e.g. `arm64-v8a`).
    pub abis: Vec<String>,
    /// Whether `resources.arsc` is present.
    pub has_resources: bool,
    /// Whether the APK carries a v2/v3 signature block.
    pub signed_v2_or_v3: bool,
    /// Signer certificate DERs (lenient extraction — no verification),
    /// for serving PackageInfo.signatures to guest apps.
    pub signer_certs: Vec<Vec<u8>>,
    /// SHA-256 of the whole APK.
    pub sha256: String,
}

/// Inspect APK bytes without installing (§03 steps 1–4).
pub fn inspect_apk(bytes: &[u8]) -> Result<ApkInfo> {
    inspect_apk_impl(bytes, true)
}

/// Inspection without the whole-blob sha256 — scanning every installed
/// apk for PackageManager answers never reads the hash (the store
/// filename already IS the hash), and computing it forces every mmap'd
/// page in: 2155 apks × several MB each made getInstalledPackages a
/// minutes-long main-thread stall (foxydroid fresh boot).
pub fn inspect_apk_nohash(bytes: &[u8]) -> Result<ApkInfo> {
    inspect_apk_impl(bytes, false)
}

fn inspect_apk_impl(bytes: &[u8], need_hash: bool) -> Result<ApkInfo> {
    let (_cd, entries) = parse_central_directory(bytes, &ZipLimits::default())?;
    let mut manifest = None;
    for e in &entries {
        if e.name == "AndroidManifest.xml" {
            let raw = read_entry(bytes, e)?;
            manifest = Some(parse_manifest(&raw)?);
        }
    }
    let manifest = manifest.ok_or_else(|| {
        OveloError::new(
            ErrorCategory::PkgInvalid,
            Phase::Install,
            "apk.manifest.absent",
        )
    })?;

    let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    let mut dex_entries: Vec<String> = names
        .iter()
        .filter(|n| n.starts_with("classes") && n.ends_with(".dex"))
        .cloned()
        .collect();
    // Fixed class lookup order: classes.dex, classes2.dex, ...
    dex_entries.sort();

    let abis: std::collections::BTreeSet<String> = names
        .iter()
        .filter_map(|n| {
            let mut it = n.split('/');
            if it.next() == Some("lib") {
                it.next().map(|s| s.to_string())
            } else {
                None
            }
        })
        .collect();

    Ok(ApkInfo {
        manifest,
        entries: names.clone(),
        dex_entries,
        abis: abis.into_iter().collect(),
        has_resources: names.iter().any(|n| n == "resources.arsc"),
        signed_v2_or_v3: has_v2_signature(bytes) || has_v3_signature(bytes),
        signer_certs: crate::sig::extract_cert_ders(bytes),
        sha256: if need_hash {
            use sha2::Digest;
            sha2::Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect()
        } else {
            String::new()
        },
    })
}

/// Verify signature, then commit into `store` (§03 steps 3–5).
///
/// v2 block verified when present, v1 (JAR) chain otherwise; updates to the
/// same package must carry the same signer fingerprint.
pub fn install_apk(store: &InstallStore, bytes: &[u8]) -> Result<InstallRecord> {
    // v2 block verified when present; otherwise fall back to the v1
    // (JAR) signature chain — older F-Droid and side-loaded APKs carry
    // only that.
    let signers = verify_v2(bytes).or_else(|e| match e.cause() {
        c if c == "sig.block.missing" || c == "sig.v2.absent" => {
            verify_v3(bytes).or_else(|e3| match e3.cause() {
                // With no signing block at all every scheme lookup fails
                // with the same sig.block.missing — the v1 (JAR) chain
                // is the only possible signer, exactly as Android falls
                // back for legacy APKs.
                "sig.v3.absent" | "sig.block.missing" => verify_v1(bytes),
                _ => Err(e3),
            })
        }
        _ => Err(e),
    })?;
    // Canonical fingerprint covers *every* signer: an update signed by a
    // strict subset of the original signer set must not pass `commit`.
    let mut hashes: Vec<&str> = signers.iter().map(|s| s.cert_sha256.as_str()).collect();
    hashes.sort_unstable();
    let signer = &hashes.join("+");
    let info = inspect_apk(bytes)?;
    if signers.iter().any(|s| s.weak_digest) {
        use sha2::Digest;
        let incoming: String = sha2::Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if store.installed().iter().any(|r| {
            r.app.package == info.manifest.package
                && r.app.signer == *signer
                && r.apk_sha256 != incoming
        }) {
            return Err(ovelo_error::OveloError::new(
                ovelo_error::ErrorCategory::PkgSignature,
                ovelo_error::Phase::Install,
                "sig.weak_digest.update",
            ));
        }
    }
    let app = AppId {
        package: info.manifest.package.clone(),
        signer: signer.clone(),
    };
    let apk_hash = store.store_apk(bytes)?;
    store.commit(&app, info.manifest.version_code, &apk_hash, signer)
}

#[cfg(test)]
mod inspect_real_apk_tests {
    /// End-to-end inspection of real APKs: the production compatibility
    /// pipeline input — manifest package name, dex entries, resources.
    #[test]
    fn probe_real_apk_inspect() {
        let dir = "/Users/devin/apk-samples";
        let mut entries = match std::fs::read_dir(dir) {
            Ok(e) => e.filter_map(|x| x.ok()).collect::<Vec<_>>(),
            Err(_) => return,
        };
        entries.sort_by_key(|e| e.file_name());
        let mut inspected = 0usize;
        for e in entries.into_iter().take(6) {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("apk") {
                continue;
            }
            let data = match std::fs::read(&path) {
                Ok(d) => d,
                Err(_) => continue,
            };
            let info = crate::inspect_apk(&data);
            assert!(info.is_ok(), "{}: inspect_apk", path.display());
            let info = info.unwrap();
            assert!(
                !info.manifest.package.is_empty(),
                "{}: nonempty package name",
                path.display()
            );
            assert!(
                !info.dex_entries.is_empty(),
                "{}: dex entries present",
                path.display()
            );
            assert_eq!(info.sha256.len(), 64, "{}: sha256 hex", path.display());
            inspected += 1;
        }
        assert!(inspected >= 3, "expected several real apks, got {inspected}");
    }
}

#[cfg(test)]
mod install_real_apk_tests {
    /// Real signed APK install round-trip: signature verification, content
    /// addressing, commit record, idempotent reinstall.
    #[test]
    fn probe_real_apk_install() {
        let dir = "/Users/devin/apk-samples";
        let mut entries = match std::fs::read_dir(dir) {
            Ok(e) => e.filter_map(|x| x.ok()).collect::<Vec<_>>(),
            Err(_) => return,
        };
        entries.sort_by_key(|e| e.file_name());
        let root = std::env::temp_dir().join(format!("ovelo-install-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = crate::InstallStore::open(&root).expect("store opens");
        let mut installed_count = 0usize;
        for e in entries.into_iter().take(4) {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("apk") {
                continue;
            }
            let data = match std::fs::read(&path) {
                Ok(d) => d,
                Err(_) => continue,
            };
            let rec = crate::install_apk(&store, &data);
            assert!(rec.is_ok(), "{}: install ({:?})", path.display(), rec.err().map(|x| x.cause().to_string()));
            let rec = rec.unwrap();
            assert!(!rec.app.package.is_empty(), "package present");
            // content-addressed blob exists
            assert!(
                root.join("apks").join(&rec.apk_sha256).exists(),
                "content-addressed blob stored"
            );
            // idempotent reinstall — same record
            let rec2 = crate::install_apk(&store, &data).expect("reinstall ok");
            assert_eq!(rec2.apk_sha256, rec.apk_sha256, "reinstall idempotent");
            installed_count += 1;
        }
        assert!(installed_count >= 2, "expected several installs, got {installed_count}");
        // installed() enumeration sees them all
        assert!(
            store.installed().len() >= installed_count,
            "installed enumeration complete"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod install_tamper_tests {
    /// Negative path: a tampered APK must be REJECTED — flipping bytes
    /// inside the signed content invalidates the v2/v1 signature chain.
    #[test]
    fn probe_tampered_apk_rejected() {
        let dir = "/Users/devin/apk-samples";
        let mut entries = match std::fs::read_dir(dir) {
            Ok(e) => e.filter_map(|x| x.ok()).collect::<Vec<_>>(),
            Err(_) => return,
        };
        entries.sort_by_key(|e| e.file_name());
        let root = std::env::temp_dir().join(format!("ovelo-tamper-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = crate::InstallStore::open(&root).expect("store opens");
        let mut checked = 0usize;
        for e in entries.into_iter().take(4) {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("apk") {
                continue;
            }
            let data = match std::fs::read(&path) {
                Ok(d) => d,
                Err(_) => continue,
            };
            // baseline must install (else this apk is useless for the pin)
            if crate::install_apk(&store, &data).is_err() {
                continue;
            }
            // tamper: flip a byte well inside the archive body (dex region)
            let mut bad = data.clone();
            let mid = bad.len() / 3;
            if mid < 64 {
                continue;
            }
            bad[mid] ^= 0xFF;
            bad[mid + 1] ^= 0xFF;
            let r = crate::install_apk(&store, &bad);
            assert!(
                r.is_err(),
                "{}: tampered apk must be rejected",
                path.display()
            );
            checked += 1;
        }
        assert!(checked >= 2, "expected several tamper checks, got {checked}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
