//! Bridge native SQL extra columns to configured transaction record attributes.
use crate::{Error, records::AttributeValue as A};
use laravel::db::{
    self,
    sqlx::{Row, TypeInfo, ValueRef},
};

pub(super) fn decode_extra(row: &db::AnyRow, index: usize) -> laravel::Result<A> {
    let (is_null, kind) = match row {
        #[cfg(feature = "sqlite")]
        db::AnyRow::Sqlite(row) => {
            let value = row.try_get_raw(index)?;
            (value.is_null(), value.type_info().name().to_owned())
        }
        #[cfg(feature = "postgres")]
        db::AnyRow::Postgres(row) => {
            let value = row.try_get_raw(index)?;
            (value.is_null(), value.type_info().name().to_owned())
        }
        #[cfg(feature = "mysql")]
        db::AnyRow::MySql(row) => {
            let value = row.try_get_raw(index)?;
            (value.is_null(), value.type_info().name().to_owned())
        }
        #[allow(unreachable_patterns)]
        _ => return Err(laravel::Error::msg("Unsupported transaction SQL backend")),
    };
    if is_null {
        return Ok(A::Null);
    }
    Ok(match kind.to_ascii_uppercase().as_str() {
        "BOOL" | "BOOLEAN" => A::Bool(row.try_get(index)?),
        "INT2" | "INT4" | "INT8" | "INT" | "INTEGER" | "SMALLINT" | "TINYINT" | "MEDIUMINT"
        | "BIGINT" => A::Integer(row.try_get(index)?),
        kind if kind.contains("UNSIGNED") => A::Integer(i64::try_from(row.try_get::<u64>(index)?)?),
        "REAL" | "FLOAT" | "FLOAT4" | "FLOAT8" | "DOUBLE" | "DOUBLE PRECISION" => {
            A::LegacyFloat(row.try_get(index)?)
        }
        // Exact SQL decimals never pass through binary floating point.
        "NUMERIC" | "DECIMAL" => {
            A::Text(row.try_get::<laravel::numeric::Decimal>(index)?.to_string())
        }
        "JSON" | "JSONB" => A::Json(
            row.try_get::<db::Json<crate::json::LiteralMetadata>>(index)?
                .0
                .0,
        ),
        "TIMESTAMP" | "TIMESTAMPTZ" | "DATETIME" => A::DateTime(
            row.try_get::<laravel::time::Timestamp>(index)?
                .to_zoned_datetime(laravel::time::tz::TimeZone::UTC),
        ),
        "DATE" => A::Text(
            row.try_get::<laravel::time::civil::Date>(index)?
                .to_string(),
        ),
        "TIME" => A::Text(
            row.try_get::<laravel::time::civil::Time>(index)?
                .to_string(),
        ),
        "TEXT" | "VARCHAR" | "NVARCHAR" | "CHAR" | "BPCHAR" | "STRING" | "CLOB" => {
            A::Text(row.try_get(index)?)
        }
        _ => {
            return Err(laravel::Error::msg(format!(
                "Unsupported transaction attribute SQL type: {kind}"
            )));
        }
    })
}
pub(super) fn binding_on(column: &str, value: A, driver: db::Driver) -> Result<db::Expr, Error> {
    let value = if column == "amount" {
        match value {
            A::Integer(value) => A::Text(value.to_string()),
            A::LegacyFloat(value) => A::Text(crate::math::legacy_float_text(value)),
            value => value,
        }
    } else {
        value
    };
    crate::repository::attribute_expression_on(column, value, driver)
}
pub(super) fn equal(left: &A, right: &A) -> bool {
    match (left, right) {
        (A::Null, A::Null) => true,
        (A::Bool(a), A::Bool(b)) => a == b,
        (A::Integer(a), A::Integer(b)) => a == b,
        (A::LegacyFloat(a), A::LegacyFloat(b)) => a.to_bits() == b.to_bits(),
        (A::Text(a), A::Text(b)) => a == b,
        (A::Json(a), A::Json(b)) => a == b,
        (A::DateTime(a), A::DateTime(b)) => a.timestamp() == b.timestamp(),
        _ => false,
    }
}

/// Canonical exact ledger text is an output boundary, after the configured
/// transformer has observed the original typed DTO and its lexical input.
pub(super) fn canonical_amount(value: A) -> Result<A, Error> {
    let text = match value {
        A::Integer(value) => value.to_string(),
        A::LegacyFloat(value) => crate::math::legacy_float_text(value),
        A::Text(value) => value,
        value => return Ok(value),
    };
    Ok(A::Text(crate::math::text_decimal::exact_sum([text])?))
}
