//! Keys that are UUIDs.

use crate::key::{ColumnType, Key};
use diesel::{
    backend::Backend,
    deserialize::{self, FromSql},
    pg::Pg,
    serialize::{self, Output, ToSql},
    sql_types,
};
use std::{fmt, ops::Deref, str::FromStr};
use uuid::Uuid;

impl ColumnType for sql_types::Uuid {
    type Base = Self;
}

impl Key for Uuid {
    type Sql = sql_types::Uuid;
}

/// Why a text or a UUID is no key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotAKey {
    /// The text is no UUID.
    NotAUuid(uuid::Error),
    /// The UUID has the version `found`, and the key takes only `expected`.
    WrongVersion {
        /// The version of the key.
        expected: usize,
        /// The version of the UUID.
        found: usize,
    },
}

impl fmt::Display for NotAKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAUuid(error) => write!(f, "{error}"),
            Self::WrongVersion { expected, found } => {
                write!(f, "a UUID of version {found}, and not {expected}")
            }
        }
    }
}

impl std::error::Error for NotAKey {}

macro_rules! versions {
    ($($(#[$doc:meta])* $name:ident = $version:literal;)+) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(Uuid);

        impl Key for $name {
            type Sql = sql_types::Uuid;
        }

        impl TryFrom<Uuid> for $name {
            type Error = NotAKey;

            fn try_from(uuid: Uuid) -> Result<Self, NotAKey> {
                match uuid.get_version_num() {
                    $version => Ok(Self(uuid)),
                    found => Err(NotAKey::WrongVersion {
                        expected: $version,
                        found,
                    }),
                }
            }
        }

        impl FromStr for $name {
            type Err = NotAKey;

            fn from_str(text: &str) -> Result<Self, NotAKey> {
                text.parse::<Uuid>().map_err(NotAKey::NotAUuid)?.try_into()
            }
        }

        impl Deref for $name {
            type Target = Uuid;

            fn deref(&self) -> &Uuid {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }

        impl FromSql<sql_types::Uuid, Pg> for $name {
            fn from_sql(bytes: <Pg as Backend>::RawValue<'_>) -> deserialize::Result<Self> {
                let uuid = <Uuid as FromSql<sql_types::Uuid, Pg>>::from_sql(bytes)?;
                Ok(uuid.try_into()?)
            }
        }

        impl ToSql<sql_types::Uuid, Pg> for $name {
            fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
                ToSql::<sql_types::Uuid, Pg>::to_sql(&self.0, out)
            }
        }

        #[cfg(feature = "serde")]
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.0.serialize(serializer)
            }
        }
    )+};
}

versions! {
    /// A UUID of version 4, checked when it is read and when it is made.
    UuidV4 = 4;
    /// A UUID of version 7, checked when it is read and when it is made.
    UuidV7 = 7;
}
