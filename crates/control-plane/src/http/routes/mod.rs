pub mod audit;
pub mod auth;
pub mod groups;
pub mod inbounds;
pub mod install;
pub mod nodes;
pub mod outbounds;
pub mod settings;
pub mod stats;
pub mod sub;
pub mod subscription_admin;
pub mod tools;
pub mod users;
pub mod xray;

use serde::{Deserialize, Deserializer};

/// Distinguishes "field absent" (`None`) from "field is null" (`Some(None)`) in PATCH bodies.
pub fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// Common `?limit=&offset=` handling. Not deserialized with `#[serde(flatten)]`: serde_urlencoded
/// cannot parse numbers through flatten, so handlers copy the two fields in.
#[derive(Debug)]
pub struct Page {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

impl Page {
    pub fn resolve(&self, default_limit: i64) -> (i64, i64) {
        (
            self.limit.unwrap_or(default_limit).clamp(1, 500),
            self.offset.unwrap_or(0).max(0),
        )
    }
}
