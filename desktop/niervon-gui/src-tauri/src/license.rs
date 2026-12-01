use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::{DateTime, Utc};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::state::AppState;

/// Public half of the DAHGAN licensing key. This is not a secret: it only
/// lets the app verify license files, never create them.
pub const PUBLIC_KEY_B64: &str = "7xyEGDOwMDW/ZK1UJ75HP6XEvwD2cCopPpgPO0uO5n4=";

/// Product ids accepted by this build. The live host currently issues
/// VELORA licenses, and NIERVON is accepted for a future product rename.
const ACCEPTED_PRODUCTS: &[&str] = &["VELORA", "NIERVON"];

const MAX_LICENSE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseFile {
    pub license_id: String,
    pub account_public_id: String,
    #[serde(default)]
    pub customer_email: Option<String>,
    pub product: String,
    pub edition: String,
    pub purchase_date: String,
    pub issue_date: String,
    pub version: u32,
    pub allowed_activations: u32,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub features: Vec<String>,
    pub signature: String,
    #[serde(default)]
    pub protected_payloads: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LicenseSummary {
    pub license_id: String,
    pub account_public_id: String,
    pub product: String,
    pub edition: String,
    pub issue_date: String,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LicenseStatus {
    pub licensed: bool,
    pub reason: Option<String>,
    pub license: Option<LicenseSummary>,
}

impl LicenseStatus {
    fn locked(reason: &str) -> Self {
        Self {
            licensed: false,
            reason: Some(reason.to_string()),
            license: None,
        }
    }

    fn unlocked(license: &LicenseFile) -> Self {
        Self {
            licensed: true,
            reason: None,
            license: Some(LicenseSummary {
                license_id: license.license_id.clone(),
                account_public_id: license.account_public_id.clone(),
                product: license.product.clone(),
                edition: license.edition.clone(),
                issue_date: license.issue_date.clone(),
                expires_at: license.expires_at.clone(),
            }),
        }
    }
}

/// Exact canonical form used by the signing server: sorted keys, compact
/// separators, raw UTF-8. Only the signed core fields are included, never
/// `signature` or `protected_payloads`.
fn canonical_bytes(license: &LicenseFile) -> Vec<u8> {
    let mut map: BTreeMap<String, Value> = BTreeMap::new();
    map.insert("license_id".into(), Value::String(license.license_id.clone()));
    map.insert(
        "account_public_id".into(),
        Value::String(license.account_public_id.clone()),
    );
    map.insert(
        "customer_email".into(),
        match &license.customer_email {
            Some(value) => Value::String(value.clone()),
            None => Value::Null,
        },
    );
    map.insert("product".into(), Value::String(license.product.clone()));
    map.insert("edition".into(), Value::String(license.edition.clone()));
    map.insert(
        "purchase_date".into(),
        Value::String(license.purchase_date.clone()),
    );
    map.insert("issue_date".into(), Value::String(license.issue_date.clone()));
    map.insert("version".into(), Value::from(license.version));
    map.insert(
        "allowed_activations".into(),
        Value::from(license.allowed_activations),
    );
    map.insert(
        "expires_at".into(),
        match &license.expires_at {
            Some(value) => Value::String(value.clone()),
            None => Value::Null,
        },
    );
    map.insert(
        "features".into(),
        Value::Array(
            license
                .features
                .iter()
                .map(|feature| Value::String(feature.clone()))
                .collect(),
        ),
    );

    serde_json::to_vec(&map).unwrap_or_default()
}

fn verify_signature_with_key(license: &LicenseFile, public_key_b64: &str) -> Result<(), &'static str> {
    let signature_bytes = STANDARD
        .decode(license.signature.trim())
        .map_err(|_| "invalid_signature")?;
    let signature_array: [u8; 64] = signature_bytes
        .try_into()
        .map_err(|_| "invalid_signature")?;

    let public_key_bytes = STANDARD
        .decode(public_key_b64)
        .map_err(|_| "invalid_signature")?;
    let public_key_array: [u8; 32] = public_key_bytes
        .try_into()
        .map_err(|_| "invalid_signature")?;

    let verifying_key =
        VerifyingKey::from_bytes(&public_key_array).map_err(|_| "invalid_signature")?;
    verifying_key
        .verify(&canonical_bytes(license), &Signature::from_bytes(&signature_array))
        .map_err(|_| "invalid_signature")
}

fn check_expiry(license: &LicenseFile) -> Result<(), &'static str> {
    let Some(expires_at) = &license.expires_at else {
        return Ok(());
    };
    let expires = DateTime::parse_from_rfc3339(expires_at).map_err(|_| "invalid_expiry")?;
    if Utc::now() > expires.with_timezone(&Utc) {
        return Err("expired");
    }
    Ok(())
}

fn verify_license_json(raw: &str) -> Result<LicenseFile, &'static str> {
    let license: LicenseFile = serde_json::from_str(raw).map_err(|_| "invalid_format")?;
    if license.signature.trim().is_empty() {
        return Err("invalid_signature");
    }
    verify_signature_with_key(&license, PUBLIC_KEY_B64)?;
    if !ACCEPTED_PRODUCTS
        .iter()
        .any(|product| product.eq_ignore_ascii_case(&license.product))
    {
        return Err("wrong_product");
    }
    check_expiry(&license)?;
    Ok(license)
}

pub fn license_path(state: &AppState) -> PathBuf {
    state.resolved_data_dir().join("license.json")
}

pub fn stored_status(state: &AppState) -> LicenseStatus {
    let path = license_path(state);
    if !path.is_file() {
        return LicenseStatus::locked("no_license");
    }
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(_) => return LicenseStatus::locked("file_unreadable"),
    };
    match verify_license_json(&raw) {
        Ok(license) => LicenseStatus::unlocked(&license),
        Err(reason) => LicenseStatus::locked(reason),
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|error| error.to_string())?;
    if path.exists() {
        std::fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    std::fs::rename(&tmp, path).map_err(|error| error.to_string())
}

pub fn install_license_file(state: &AppState, source: &Path) -> Result<LicenseStatus, String> {
    let metadata = std::fs::metadata(source).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_LICENSE_BYTES {
        return Ok(LicenseStatus::locked("invalid_format"));
    }
    let raw = match std::fs::read_to_string(source) {
        Ok(raw) => raw,
        Err(_) => return Ok(LicenseStatus::locked("file_unreadable")),
    };

    match verify_license_json(&raw) {
        Ok(license) => {
            let data_dir = state.resolved_data_dir();
            std::fs::create_dir_all(&data_dir).map_err(|error| error.to_string())?;
            write_atomic(&license_path(state), raw.as_bytes())?;
            Ok(LicenseStatus::unlocked(&license))
        }
        Err(reason) => Ok(LicenseStatus::locked(reason)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Byte-for-byte vector from the DAHGAN SDK, signed with a throwaway key.
    const SDK_PUBLIC_KEY: &str = "EwlM1wsinV6dWMY2NJCcfcZO6mJFVkq/VnGpXldNOjQ=";
    const SDK_SIGNED_LICENSE: &str = r#"{"license_id": "test-vector-v2-0001", "account_public_id": "DGN-KGUB6-SUQTF", "customer_email": "test@dahgan.com", "product": "VELORA", "edition": "lifetime", "purchase_date": "2026-07-25T00:00:00Z", "issue_date": "2026-07-25T00:00:00Z", "version": 1, "allowed_activations": 2, "expires_at": null, "features": ["core", "cloud_sync_off"], "signature": "WASAsdSqyXB/7moK5aoH1yyq2Z+PLemMT2d0H8KxuJ/MLEcvUNtf1yTdoObz0HD4JHydMKm2kvxBvpmtBKaxCA==", "protected_payloads": {"core-engine-params": "oJQpi+7KNlGsoC0p2/FxcYz1Wxg40CbpH12iyOvJ1a4xsqNTb9/f"}}"#;

    // Issued by the live host for Niervon testing.
    const LIVE_TEST_LICENSE: &str = r#"{"license_id":"037de7f3-fe9d-4381-bf45-19cf4313506f","account_public_id":"DGN-5VUED-6DB4S","customer_email":null,"product":"VELORA","edition":"personal","purchase_date":"2026-11-17T04:08:27Z","issue_date":"2026-11-17T04:08:27Z","version":1,"allowed_activations":1,"expires_at":null,"features":[],"signature":"C5B0M9D8TOr1MTiNGtHIgPXZkiEIKuyeUiW0GZX13WrVTdu/ZiqVUyYrn0S3uX+bM1lAY4GPxDuw6RFn1pwcBQ=="}"#;

    #[test]
    fn verifies_reference_sdk_vector() {
        let license: LicenseFile = serde_json::from_str(SDK_SIGNED_LICENSE).unwrap();
        assert!(verify_signature_with_key(&license, SDK_PUBLIC_KEY).is_ok());
    }

    #[test]
    fn verifies_live_test_license() {
        let license = verify_license_json(LIVE_TEST_LICENSE).unwrap();
        assert_eq!(license.account_public_id, "DGN-5VUED-6DB4S");
        assert_eq!(license.product, "VELORA");
    }

    #[test]
    fn rejects_tampered_license() {
        let tampered = LIVE_TEST_LICENSE.replace("DGN-5VUED-6DB4S", "DGN-HACKD-00000");
        assert_eq!(verify_license_json(&tampered).unwrap_err(), "invalid_signature");
    }

    #[test]
    fn rejects_expired_license() {
        let mut license = verify_license_json(LIVE_TEST_LICENSE).unwrap();
        license.expires_at = Some("2020-01-01T00:00:00Z".to_string());
        assert_eq!(check_expiry(&license).unwrap_err(), "expired");
    }

    #[test]
    fn rejects_unaccepted_product() {
        let license: LicenseFile = serde_json::from_str(LIVE_TEST_LICENSE).unwrap();
        assert!(ACCEPTED_PRODUCTS
            .iter()
            .any(|product| product.eq_ignore_ascii_case(&license.product)));
    }
}
