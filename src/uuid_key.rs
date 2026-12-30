//! Keys that are UUIDs.

use crate::key::{ChosenKey, ColumnType, Key};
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

impl ChosenKey for Uuid {}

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

        impl ChosenKey for $name {}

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

        /// For a request: the key is from outside until a query returns the id.
        #[cfg(feature = "serde")]
        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let uuid = Uuid::deserialize(deserializer)?;
                uuid.try_into().map_err(serde::de::Error::custom)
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
    /// A UUID of version 4, checked when it is read and when it is made. Only the version is, as the
    /// usual domain in Postgres does; the variant is not.
    UuidV4 = 4;
    /// A UUID of version 7, checked when it is read and when it is made. Only the version is, as the
    /// usual domain in Postgres does; the variant is not.
    UuidV7 = 7;
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use super::*;

    #[test]
    fn a_key_reads_only_its_version() {
        let seven = Uuid::now_v7();
        let four = Uuid::new_v4();
        let json = |uuid: Uuid| format!("\"{uuid}\"");
        let key: UuidV7 = serde_json::from_str(&json(seven)).expect("a version 7");
        assert_eq!((*key, key.to_string()), (seven, seven.to_string()));
        assert_eq!(serde_json::to_string(&key).expect("a key"), json(seven));
        assert_eq!(
            serde_json::from_str::<UuidV7>(&json(four))
                .expect_err("a version 4")
                .to_string(),
            "a UUID of version 4, and not 7"
        );
        assert_eq!(
            four.to_string().parse::<UuidV7>(),
            Err(NotAKey::WrongVersion {
                expected: 7,
                found: 4
            })
        );
        assert!(matches!("7".parse::<UuidV4>(), Err(NotAKey::NotAUuid(_))));
        assert!(UuidV4::try_from(four).is_ok());
    }
}
