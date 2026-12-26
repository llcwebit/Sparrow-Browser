use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/llcwebit/Sparrow-Browser/releases/latest/download/latest.json";

#[derive(Debug, Error)]
pub enum UpdaterError {
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("SemVer parse error: {0}")]
    Semver(#[from] semver::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("SHA-256 checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },
}

pub type Result<T> = std::result::Result<T, UpdaterError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    pub download_url: String,
    pub sha256: String,
    #[serde(default)]
    pub release_notes: HashMap<String, String>,
    #[serde(default)]
    pub mandatory: bool,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckStatus {
    UpToDate,
    UpdateAvailable(UpdateManifest),
}

pub struct UpdaterClient {
    manifest_url: String,
    current_version: Version,
    http: reqwest::Client,
}

impl Default for UpdaterClient {
    fn default() -> Self {
        Self::new(DEFAULT_MANIFEST_URL, env!("CARGO_PKG_VERSION"))
    }
}

impl UpdaterClient {
    pub fn new(manifest_url: impl Into<String>, current_version_str: &str) -> Self {
        let current_version =
            Version::parse(current_version_str).unwrap_or_else(|_| Version::new(0, 0, 1));
        Self {
            manifest_url: manifest_url.into(),
            current_version,
            http: reqwest::Client::builder()
                .user_agent(format!("SparrowBrowser/{}", current_version_str))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    pub fn current_version(&self) -> &Version {
        &self.current_version
    }

    pub async fn check_for_updates(&self) -> Result<UpdateCheckStatus> {
        let manifest: UpdateManifest = self
            .http
            .get(&self.manifest_url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        self.evaluate_manifest(manifest)
    }

    pub fn evaluate_manifest(&self, manifest: UpdateManifest) -> Result<UpdateCheckStatus> {
        let remote = Version::parse(manifest.version.trim_start_matches('v'))?;
        if remote > self.current_version {
            Ok(UpdateCheckStatus::UpdateAvailable(manifest))
        } else {
            Ok(UpdateCheckStatus::UpToDate)
        }
    }

    pub async fn download_and_verify(&self, manifest: &UpdateManifest) -> Result<PathBuf> {
        let bytes = self
            .http
            .get(&manifest.download_url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;

        verify_sha256(&bytes, &manifest.sha256)?;

        let file_name = manifest
            .download_url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("SparrowBrowser-Setup.exe");
        let dest = std::env::temp_dir().join(file_name);
        tokio::fs::write(&dest, &bytes).await?;
        Ok(dest)
    }

    /// Launches the downloaded installer with /SILENT /CLOSEAPPLICATIONS on Windows.
    pub fn launch_installer(installer_path: &Path) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            std::process::Command::new(installer_path)
                .args(["/SILENT", "/CLOSEAPPLICATIONS"])
                .spawn()?;
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = installer_path;
        }
        Ok(())
    }
}

pub fn verify_sha256(data: &[u8], expected_hex: &str) -> Result<()> {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let actual = hex::encode(hasher.finalize());
    let expected = expected_hex.trim().to_ascii_lowercase();
    if actual != expected {
        return Err(UpdaterError::ChecksumMismatch { expected, actual });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_update_detection_and_sha256() {
        let client = UpdaterClient::new(DEFAULT_MANIFEST_URL, "0.0.1");
        let mut notes = HashMap::new();
        notes.insert("uk".into(), "Виправлення помилок".into());
        notes.insert("en".into(), "Bug fixes".into());

        let m_same = UpdateManifest {
            version: "0.0.1".into(),
            download_url: "https://example.com/setup.exe".into(),
            sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".into(),
            release_notes: notes.clone(),
            mandatory: false,
        };
        assert!(matches!(
            client.evaluate_manifest(m_same).unwrap(),
            UpdateCheckStatus::UpToDate
        ));

        let m_newer = UpdateManifest {
            version: "0.0.2".into(),
            download_url: "https://example.com/setup.exe".into(),
            sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".into(),
            release_notes: notes,
            mandatory: false,
        };
        assert!(matches!(
            client.evaluate_manifest(m_newer).unwrap(),
            UpdateCheckStatus::UpdateAvailable(_)
        ));

        assert!(verify_sha256(b"", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855").is_ok());
        assert!(verify_sha256(b"abc", "0000").is_err());
    }
}
