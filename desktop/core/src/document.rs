use crate::error::LedgerError;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// Per master-prompt §22 ("Document Vault... receipts, invoices,
/// contracts, warranties, loan agreements, tax documents, bank
/// statements, asset documents, business documents... linkable to:
/// transactions, accounts, assets, customers, suppliers, loans,
/// employees").
///
/// This is metadata only, `file_path` is a reference to where the
/// actual file lives (on the local filesystem, in this local-first
/// architecture), not embedded file content. That's a deliberate scope
/// boundary consistent with Phase 1 discovery's own finding on receipt
/// image attachments: storing raw file bytes inside this crate was
/// already explicitly deferred, and a document vault that quietly
/// started embedding blobs would be re-opening that exact deferred
/// decision as an unstated side effect of building something else.
/// Actual file storage/retrieval is real, separate future work for
/// whichever client layer owns the filesystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentType {
    Receipt,
    Invoice,
    Contract,
    Warranty,
    LoanAgreement,
    TaxDocument,
    BankStatement,
    AssetDocument,
    BusinessDocument,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unrecognized document type: {0:?}")]
pub struct ParseDocumentTypeError(String);

impl DocumentType {
    pub fn as_str(&self) -> &'static str {
        match self {
            DocumentType::Receipt => "receipt",
            DocumentType::Invoice => "invoice",
            DocumentType::Contract => "contract",
            DocumentType::Warranty => "warranty",
            DocumentType::LoanAgreement => "loan_agreement",
            DocumentType::TaxDocument => "tax_document",
            DocumentType::BankStatement => "bank_statement",
            DocumentType::AssetDocument => "asset_document",
            DocumentType::BusinessDocument => "business_document",
            DocumentType::Other => "other",
        }
    }
}

impl FromStr for DocumentType {
    type Err = ParseDocumentTypeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "receipt" => Ok(DocumentType::Receipt),
            "invoice" => Ok(DocumentType::Invoice),
            "contract" => Ok(DocumentType::Contract),
            "warranty" => Ok(DocumentType::Warranty),
            "loan_agreement" => Ok(DocumentType::LoanAgreement),
            "tax_document" => Ok(DocumentType::TaxDocument),
            "bank_statement" => Ok(DocumentType::BankStatement),
            "asset_document" => Ok(DocumentType::AssetDocument),
            "business_document" => Ok(DocumentType::BusinessDocument),
            "other" => Ok(DocumentType::Other),
            _ => Err(ParseDocumentTypeError(s.to_string())),
        }
    }
}

/// A document record. `linked_entity` names what this document is
/// evidence *for*, e.g. `("transaction", "tx-123")`,
/// `("asset", "asset-7")`, as a plain `(type, id)` string pair rather
/// than a closed enum of linkable types, the same choice
/// `AuditEntry::entity_type` already makes and for the identical
/// reason: new linkable entity types (assets, loans, employees, and
/// whatever comes later) shouldn't require touching this type every
/// time one is added.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub id: String,
    pub title: String,
    pub document_type: DocumentType,
    pub file_path: String,
    pub linked_entity: Option<(String, String)>,
    pub uploaded_at: DateTime<Utc>,
}

impl Document {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        document_type: DocumentType,
        file_path: impl Into<String>,
        uploaded_at: DateTime<Utc>,
    ) -> Result<Self, LedgerError> {
        let title = title.into();
        let file_path = file_path.into();
        if title.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("document title cannot be empty".into()));
        }
        if file_path.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("document file_path cannot be empty".into()));
        }
        Ok(Document { id: id.into(), title, document_type, file_path, linked_entity: None, uploaded_at })
    }

    pub fn link_to(&mut self, entity_type: impl Into<String>, entity_id: impl Into<String>) {
        self.linked_entity = Some((entity_type.into(), entity_id.into()));
    }

    pub fn unlink(&mut self) {
        self.linked_entity = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-08-24T10:00:00Z").unwrap().with_timezone(&Utc)
    }

    #[test]
    fn rejects_blank_title_or_file_path() {
        assert!(Document::new("d1", "   ", DocumentType::Receipt, "/path/to/file.pdf", now()).is_err());
        assert!(Document::new("d1", "Receipt", DocumentType::Receipt, "  ", now()).is_err());
    }

    #[test]
    fn starts_unlinked_and_can_be_linked_and_unlinked() {
        let mut doc = Document::new("d1", "Grocery receipt", DocumentType::Receipt, "/vault/d1.pdf", now()).unwrap();
        assert_eq!(doc.linked_entity, None);

        doc.link_to("transaction", "tx-42");
        assert_eq!(doc.linked_entity, Some(("transaction".to_string(), "tx-42".to_string())));

        doc.unlink();
        assert_eq!(doc.linked_entity, None);
    }

    #[test]
    fn document_type_round_trips_through_its_string_form() {
        let all = [
            DocumentType::Receipt, DocumentType::Invoice, DocumentType::Contract,
            DocumentType::Warranty, DocumentType::LoanAgreement, DocumentType::TaxDocument,
            DocumentType::BankStatement, DocumentType::AssetDocument, DocumentType::BusinessDocument,
            DocumentType::Other,
        ];
        for dt in all {
            assert_eq!(dt.as_str().parse::<DocumentType>().unwrap(), dt);
        }
    }

    #[test]
    fn unrecognized_document_type_string_is_rejected() {
        assert!("not-a-real-type".parse::<DocumentType>().is_err());
    }
}
