//! Shared error taxonomy for the ovelo runtime.
//!
//! The CLI, GUI and diagnostics all speak the same stable error categories so
//! that users and tooling can key off them (design doc chapter 14).

use std::fmt;

/// Stable, user-visible error category (design doc §14, "Error contract").
///
/// Each category names the first subsystem that refused the operation. The
/// category is stable across releases; `cause` and `phase` carry the detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCategory {
    /// APK signature verification failed (v2/v3 scheme, signer mismatch).
    PkgSignature,
    /// Package input rejected before install: malformed ZIP, traversal,
    /// limits exceeded, unsupported container format.
    PkgInvalid,
    /// DEX could not be verified or executed (bad header, unknown opcode,
    /// unimplemented semantics).
    DexUnsupported,
    /// Native ABI problem: unknown ELF relocation, missing symbol, wrong TLS.
    AbiSymbol,
    /// A requested GPU feature, format or extension is unavailable.
    GpuFeature,
    /// An Android service the app calls is not implemented.
    ServiceMissing,
    /// The permission broker denied an operation.
    PolicyDenied,
    /// The host process itself faulted.
    HostCrash,
}

impl ErrorCategory {
    /// The stable string form used in CLI output and ledger records.
    pub fn code(self) -> &'static str {
        match self {
            Self::PkgSignature => "PKG_SIGNATURE",
            Self::PkgInvalid => "PKG_INVALID",
            Self::DexUnsupported => "DEX_UNSUPPORTED",
            Self::AbiSymbol => "ABI_SYMBOL",
            Self::GpuFeature => "GPU_FEATURE",
            Self::ServiceMissing => "SERVICE_MISSING",
            Self::PolicyDenied => "POLICY_DENIED",
            Self::HostCrash => "HOST_CRASH",
        }
    }
}

impl fmt::Display for ErrorCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// The pipeline phase where the error surfaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    /// APK inspection / install commit.
    Install,
    /// DEX verification or loading.
    DexLoad,
    /// DEX interpretation or AOT execution.
    DexExec,
    /// ELF loading, relocation, Bionic, or JNI.
    Native,
    /// Resource / manifest resolution.
    Resources,
    /// Measure, layout, draw, text.
    Ui,
    /// GPU / surface composition.
    Gpu,
    /// Brokered host service call.
    Service,
    /// macOS window, input, or IME.
    Host,
}

impl fmt::Display for Phase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Install => "install",
            Self::DexLoad => "dex_load",
            Self::DexExec => "dex_exec",
            Self::Native => "native",
            Self::Resources => "resources",
            Self::Ui => "ui",
            Self::Gpu => "gpu",
            Self::Service => "service",
            Self::Host => "host",
        };
        f.write_str(s)
    }
}

/// An error carrying the stable category, phase and a concrete cause name.
#[derive(Debug)]
pub struct OveloError {
    category: ErrorCategory,
    phase: Phase,
    /// Concrete cause name, e.g. the missing API signature or ELF symbol.
    cause: String,
    /// Optional reproduction hint shown to developers.
    detail: Option<String>,
}

impl OveloError {
    /// Create an error in `category`/`phase` with a machine-readable `cause`.
    pub fn new(category: ErrorCategory, phase: Phase, cause: impl Into<String>) -> Self {
        Self {
            category,
            phase,
            cause: cause.into(),
            detail: None,
        }
    }

    /// Attach a human-readable detail string.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Stable category.
    pub fn category(&self) -> ErrorCategory {
        self.category
    }

    /// Phase where the error surfaced.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Concrete cause name.
    pub fn cause(&self) -> &str {
        &self.cause
    }
}

impl fmt::Display for OveloError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} [{}] {}", self.category, self.phase, self.cause)?;
        if let Some(d) = &self.detail {
            write!(f, ": {d}")?;
        }
        Ok(())
    }
}

impl std::error::Error for OveloError {}

/// Convenience result alias.
pub type Result<T> = std::result::Result<T, OveloError>;

/// Error-category code stability pins: the codes are user-facing
/// diagnostics surfaced in CLI output and documentation — drift breaks
/// tooling that greps them. Also verify Display never panics on
/// detail-less errors.
#[cfg(test)]
mod error_pin_tests {
    use super::{ErrorCategory, OveloError, Phase};

    #[test]
    fn probe_category_codes_stable() {
        // exact codes — CLI/ledger surface, drift breaks tooling
        assert_eq!(ErrorCategory::PkgSignature.code(), "PKG_SIGNATURE");
        assert_eq!(ErrorCategory::PkgInvalid.code(), "PKG_INVALID");
        assert_eq!(ErrorCategory::DexUnsupported.code(), "DEX_UNSUPPORTED");
        assert_eq!(ErrorCategory::AbiSymbol.code(), "ABI_SYMBOL");
        assert_eq!(ErrorCategory::GpuFeature.code(), "GPU_FEATURE");
        assert_eq!(ErrorCategory::ServiceMissing.code(), "SERVICE_MISSING");
        assert_eq!(ErrorCategory::PolicyDenied.code(), "POLICY_DENIED");
        assert_eq!(ErrorCategory::HostCrash.code(), "HOST_CRASH");
    }

    #[test]
    fn probe_error_construct_display() {
        let e = OveloError::new(ErrorCategory::PkgInvalid, Phase::Install, "test.cause");
        let text = format!("{e}");
        assert!(text.contains("test.cause"), "cause in display: {text}");
        // detail chains
        let e2 = e.with_detail("extra");
        let t2 = format!("{e2}");
        assert!(t2.contains("extra"), "detail in display: {t2}");
    }
}
