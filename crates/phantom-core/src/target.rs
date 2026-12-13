//! Pemetaan OS/arch ke target rilis PhantomSkill (spec v0.2.0 §1.1).
use crate::Result;

/// Target rilis yang didukung. Mac Intel sengaja tidak ada: ONNX Runtime
/// 1.32.0 tidak menyediakan build untuknya (keputusan pemilik 12 Des 2026).
pub const SUPPORTED_TARGETS: &[&str] = &["linux-x64", "linux-arm64", "macos-arm64", "windows-x64"];

/// Petakan pasangan (`std::env::consts::OS`, `ARCH`) ke nama target rilis.
pub fn map_target(os: &str, arch: &str) -> Result<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Ok("linux-x64"),
        ("linux", "aarch64") => Ok("linux-arm64"),
        ("macos", "aarch64") => Ok("macos-arm64"),
        ("windows", "x86_64") => Ok("windows-x64"),
        ("macos", "x86_64") => Err(
            "Mac Intel (macos-x64) is not supported: ONNX Runtime no longer \
             provides a build for it. PhantomSkill is available for Linux \
             x64/arm64, macOS Apple Silicon, dan Windows x64."
                .into(),
        ),
        _ => Err(format!(
            "platform {os}/{arch} is not supported. PhantomSkill release targets: {}.",
            SUPPORTED_TARGETS.join(", ")
        )
        .into()),
    }
}

/// Target mesin yang menjalankan binary ini.
pub fn detect_target() -> Result<&'static str> {
    map_target(std::env::consts::OS, std::env::consts::ARCH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pemetaan_semua_target_didukung() {
        assert_eq!(map_target("linux", "x86_64").unwrap(), "linux-x64");
        assert_eq!(map_target("linux", "aarch64").unwrap(), "linux-arm64");
        assert_eq!(map_target("macos", "aarch64").unwrap(), "macos-arm64");
        assert_eq!(map_target("windows", "x86_64").unwrap(), "windows-x64");
    }

    #[test]
    fn mac_intel_ditolak_jelas() {
        let err = map_target("macos", "x86_64").unwrap_err().to_string();
        assert!(err.contains("Mac Intel"), "{err}");
        assert!(err.contains("not supported"), "{err}");
    }

    #[test]
    fn platform_lain_ditolak() {
        for (os, arch) in [
            ("windows", "aarch64"),
            ("freebsd", "x86_64"),
            ("linux", "arm"),
            ("android", "aarch64"),
        ] {
            assert!(map_target(os, arch).is_err(), "{os}/{arch}");
        }
    }
}
