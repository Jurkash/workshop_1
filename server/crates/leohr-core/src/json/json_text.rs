//! [`JsonText`]: a `text` column holding JSON written by C# `JsonSerializer.Serialize(v)` (default options:
//! PascalCase names as declared, `JavaScriptEncoder.Default` escaping). Used for
//! `promotions.approved_criteria_labels` and `promotions.criteria_overrides`. (`jsonb` columns such as
//! `email_templates.checklist` use `sqlx::types::Json<T>` instead.)

use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgTypeInfo, PgValueRef};
use sqlx::{Decode, Encode, Postgres, Type};

/// A JSON document stored in a `text` column. A blank or `null` column reads as `T::default()`, like the
/// C# value converter. Read it with `col AS "col: JsonText<Vec<String>>"`; bind it with [`JsonText::to_db`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JsonText<T>(pub T);

impl<T: Serialize> JsonText<T> {
    /// The text the C# server would store for `value` (bind this `String` in `sqlx::query!`).
    pub fn to_db(value: &T) -> Result<String, serde_json::Error> {
        super::formatter::to_string_default_encoder(value)
    }
}

impl<T> Type<Postgres> for JsonText<T> {
    fn type_info() -> PgTypeInfo {
        <String as Type<Postgres>>::type_info()
    }

    fn compatible(ty: &PgTypeInfo) -> bool {
        <String as Type<Postgres>>::compatible(ty)
    }
}

impl<'r, T: DeserializeOwned + Default> Decode<'r, Postgres> for JsonText<T> {
    fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
        let text = <&str as Decode<'r, Postgres>>::decode(value)?;
        if text.trim().is_empty() || text.trim() == "null" {
            return Ok(Self(T::default()));
        }
        Ok(Self(super::de::from_slice(text.as_bytes())?))
    }
}

impl<T: Serialize> Encode<'_, Postgres> for JsonText<T> {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        let text = Self::to_db(&self.0)?;
        <String as Encode<'_, Postgres>>::encode(text, buf)
    }
}
