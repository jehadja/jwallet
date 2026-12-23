//! Typed transaction DTOs and the configured persistence extraction boundary.
use crate::{
    Error, Metadata, NumberInput, models::TransactionType, records::Attributes, state::WalletKey,
};
use laravel::time::ZonedDateTime;

pub trait TransactionDtoContract: Send + Sync {
    fn uuid(&self) -> &str;
    fn payable_type(&self) -> &str;
    fn payable_id(&self) -> &WalletKey;
    fn wallet_id(&self) -> i64;
    fn transaction_type(&self) -> TransactionType;
    fn amount(&self) -> &NumberInput;
    fn confirmed(&self) -> bool;
    fn meta(&self) -> Option<&Metadata>;
    fn created_at(&self) -> &ZonedDateTime;
    fn updated_at(&self) -> &ZonedDateTime;
}
/// Explicit caller-supplied DTO fields; accessor storage does not create wallet behavior.
pub struct TransactionDto {
    pub uuid: String,
    pub payable_type: String,
    pub payable_id: WalletKey,
    pub wallet_id: i64,
    pub transaction_type: TransactionType,
    pub amount: NumberInput,
    pub confirmed: bool,
    pub meta: Option<Metadata>,
    pub created_at: ZonedDateTime,
    pub updated_at: ZonedDateTime,
}
impl TransactionDtoContract for TransactionDto {
    fn uuid(&self) -> &str {
        &self.uuid
    }
    fn payable_type(&self) -> &str {
        &self.payable_type
    }
    fn payable_id(&self) -> &WalletKey {
        &self.payable_id
    }
    fn wallet_id(&self) -> i64 {
        self.wallet_id
    }
    fn transaction_type(&self) -> TransactionType {
        self.transaction_type
    }
    fn amount(&self) -> &NumberInput {
        &self.amount
    }
    fn confirmed(&self) -> bool {
        self.confirmed
    }
    fn meta(&self) -> Option<&Metadata> {
        self.meta.as_ref()
    }
    fn created_at(&self) -> &ZonedDateTime {
        &self.created_at
    }
    fn updated_at(&self) -> &ZonedDateTime {
        &self.updated_at
    }
}
pub trait TransactionDtoTransformer: Send + Sync {
    fn extract(&self, dto: &dyn TransactionDtoContract) -> Result<Attributes, Error>;
}
#[derive(Default)]
pub struct DefaultTransactionDtoTransformer;
impl TransactionDtoTransformer for DefaultTransactionDtoTransformer {
    fn extract(&self, dto: &dyn TransactionDtoContract) -> Result<Attributes, Error> {
        use crate::records::AttributeValue as A;
        Ok(vec![
            ("uuid".into(), A::Text(dto.uuid().into())),
            ("payable_type".into(), A::Text(dto.payable_type().into())),
            (
                "payable_id".into(),
                crate::persistence::key_value(dto.payable_id()),
            ),
            ("wallet_id".into(), A::Integer(dto.wallet_id())),
            (
                "type".into(),
                A::Text(
                    match dto.transaction_type() {
                        TransactionType::Deposit => "deposit",
                        TransactionType::Withdraw => "withdraw",
                    }
                    .into(),
                ),
            ),
            (
                "amount".into(),
                match dto.amount() {
                    NumberInput::Integer(value) => A::Integer(*value),
                    NumberInput::LegacyFloat(value) => A::LegacyFloat(*value),
                    NumberInput::Text(value) => A::Text(value.clone()),
                },
            ),
            ("confirmed".into(), A::Bool(dto.confirmed())),
            (
                "meta".into(),
                dto.meta().cloned().map(A::Json).unwrap_or(A::Null),
            ),
            ("created_at".into(), A::DateTime(dto.created_at().clone())),
            ("updated_at".into(), A::DateTime(dto.updated_at().clone())),
        ])
    }
}

/// Typed transfer data at the configurable persistence extraction boundary.
pub trait TransferDtoContract: Send + Sync {
    fn uuid(&self) -> &str;
    fn deposit_id(&self) -> i64;
    fn withdraw_id(&self) -> i64;
    fn status(&self) -> crate::transfer::TransferStatus;
    fn sender_id(&self) -> i64;
    fn receiver_id(&self) -> i64;
    fn discount(&self) -> i64;
    fn fee(&self) -> &str;
    fn extra(&self) -> Option<&Metadata>;
    fn created_at(&self) -> &ZonedDateTime;
    fn updated_at(&self) -> &ZonedDateTime;
}
pub struct TransferDto {
    pub uuid: String,
    pub deposit_id: i64,
    pub withdraw_id: i64,
    pub status: crate::transfer::TransferStatus,
    pub from_id: i64,
    pub to_id: i64,
    /// Absolute source integer deduction, distinct from exact text fee amounts.
    pub discount: i64,
    pub fee: String,
    pub extra: Option<Metadata>,
    pub created_at: ZonedDateTime,
    pub updated_at: ZonedDateTime,
}
impl TransferDtoContract for TransferDto {
    fn uuid(&self) -> &str {
        &self.uuid
    }
    fn deposit_id(&self) -> i64 {
        self.deposit_id
    }
    fn withdraw_id(&self) -> i64 {
        self.withdraw_id
    }
    fn status(&self) -> crate::transfer::TransferStatus {
        self.status
    }
    fn sender_id(&self) -> i64 {
        self.from_id
    }
    fn receiver_id(&self) -> i64 {
        self.to_id
    }
    fn discount(&self) -> i64 {
        self.discount
    }
    fn fee(&self) -> &str {
        &self.fee
    }
    fn extra(&self) -> Option<&Metadata> {
        self.extra.as_ref()
    }
    fn created_at(&self) -> &ZonedDateTime {
        &self.created_at
    }
    fn updated_at(&self) -> &ZonedDateTime {
        &self.updated_at
    }
}
pub trait TransferDtoTransformer: Send + Sync {
    fn extract(&self, dto: &dyn TransferDtoContract) -> Result<Attributes, Error>;
}
pub struct DefaultTransferDtoTransformer;
impl TransferDtoTransformer for DefaultTransferDtoTransformer {
    fn extract(&self, dto: &dyn TransferDtoContract) -> Result<Attributes, Error> {
        use crate::records::AttributeValue as A;
        Ok(vec![
            ("uuid".into(), A::Text(dto.uuid().into())),
            ("deposit_id".into(), A::Integer(dto.deposit_id())),
            ("withdraw_id".into(), A::Integer(dto.withdraw_id())),
            ("status".into(), A::Text(dto.status().name().into())),
            ("from_id".into(), A::Integer(dto.sender_id())),
            ("to_id".into(), A::Integer(dto.receiver_id())),
            ("discount".into(), A::Integer(dto.discount())),
            ("fee".into(), A::Text(dto.fee().into())),
            (
                "extra".into(),
                dto.extra().cloned().map(A::Json).unwrap_or(A::Null),
            ),
            ("created_at".into(), A::DateTime(dto.created_at().clone())),
            ("updated_at".into(), A::DateTime(dto.updated_at().clone())),
        ])
    }
}
