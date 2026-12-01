use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// A currency code. Deliberately just a validated newtype around a 3-letter
/// ISO 4217 code, not an enum, so the engine doesn't need to be recompiled
/// to support a new currency. Validation happens once, at construction.
///
/// Serializes as the plain code string (`"USD"`), not the byte array: every
/// JSON surface (Tauri DTOs, ExportData backups) is human-readable and every
/// consumer, including the TypeScript frontend, sees a string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Currency([u8; 3]);

impl Serialize for Currency {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Currency {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?;
        Currency::new(&code).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CurrencyError {
    #[error("currency code must be exactly 3 ASCII letters, got {0:?}")]
    InvalidCode(String),
}

impl Currency {
    pub fn new(code: &str) -> Result<Self, CurrencyError> {
        let bytes = code.as_bytes();
        if bytes.len() != 3 || !bytes.iter().all(|b| b.is_ascii_alphabetic()) {
            return Err(CurrencyError::InvalidCode(code.to_string()));
        }
        let mut upper = [0u8; 3];
        for (i, b) in bytes.iter().enumerate() {
            upper[i] = b.to_ascii_uppercase();
        }
        Ok(Currency(upper))
    }

    pub fn as_str(&self) -> &str {
        // Safe: constructed only from validated ASCII alphabetic bytes.
        std::str::from_utf8(&self.0).unwrap()
    }

    /// Minor-unit decimal places for this currency. Defaults to 2 (the vast
    /// majority of currencies). A handful of real-world exceptions are
    /// special-cased; extend this table as coverage grows, it must never
    /// silently guess.
    pub fn minor_unit_decimals(&self) -> u32 {
        match self.as_str() {
            "JPY" | "KRW" | "VND" | "IRR" => 0,
            "BHD" | "KWD" | "OMR" | "JOD" => 3,
            _ => 2,
        }
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_case() {
        assert_eq!(Currency::new("usd").unwrap().as_str(), "USD");
    }

    #[test]
    fn rejects_bad_codes() {
        assert!(Currency::new("US").is_err());
        assert!(Currency::new("USDD").is_err());
        assert!(Currency::new("U5D").is_err());
    }

    #[test]
    fn serde_round_trips_as_plain_string() {
        let cur = Currency::new("usd").unwrap();
        assert_eq!(serde_json::to_string(&cur).unwrap(), "\"USD\"");
        let back: Currency = serde_json::from_str("\"eur\"").unwrap();
        assert_eq!(back.as_str(), "EUR");
        assert!(serde_json::from_str::<Currency>("\"US\"").is_err());
        assert!(serde_json::from_str::<Currency>("[85,83,68]").is_err());
    }
}
