//! Canonical native Lore and bundle path identities.
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, fmt};

pub use veoveo_hub_sdk::registration::RepositoryId;
pub const MAX_PATH_BYTES: usize = 512;
pub const MAX_PATH_DEPTH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid immutable bundle identity or path")]
pub struct IdentityError;

fn valid_path(value: &str, empty: bool) -> bool {
    if value.is_empty() {
        return empty;
    }
    value.len() <= MAX_PATH_BYTES
        && value.split('/').count() <= MAX_PATH_DEPTH
        && value.split('/').all(valid_segment)
}
pub(crate) fn valid_segment(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains(['/', '\\'])
        && !value.chars().any(char::is_control)
}

macro_rules! scalar{
    ($name:ident,$validate:expr,$description:literal)=>{
        #[derive(Debug,Clone,PartialEq,Eq,PartialOrd,Ord,Hash,Serialize,Deserialize)]
        #[serde(try_from="String",into="String")]
        pub struct $name(String);
        impl $name{
            pub fn parse(value:impl Into<String>)->Result<Self,IdentityError>{
                let value=value.into();
                if ($validate)(&value){Ok(Self(value))}else{Err(IdentityError)}
            }
            pub fn as_str(&self)->&str{&self.0}
        }
        impl TryFrom<String> for $name{
            type Error=IdentityError;
            fn try_from(value:String)->Result<Self,Self::Error>{Self::parse(value)}
        }
        impl From<$name> for String{fn from(value:$name)->Self{value.0}}
        impl fmt::Display for $name{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(&self.0)}}
        impl JsonSchema for $name{
            fn schema_name()->Cow<'static,str>{stringify!($name).into()}
            fn json_schema(_: &mut SchemaGenerator)->Schema{json_schema!({"type":"string","description":$description})}
        }
    }
}
scalar!(
    Revision,
    |value: &str| value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
    "A 64 digit lowercase hexadecimal Lore revision."
);
scalar!(
    RelativePath,
    |value: &str| valid_path(value, false),
    "A bounded, decoded bundle-relative path."
);
scalar!(
    BundleRoot,
    |value: &str| valid_path(value, true),
    "The decoded relative bundle root, or empty for the repository root."
);

impl BundleRoot {
    pub fn key(&self) -> String {
        if self.0.is_empty() {
            "_".to_owned()
        } else {
            URL_SAFE_NO_PAD.encode(self.as_str().as_bytes())
        }
    }
    pub fn from_key(value: &str) -> Result<Self, IdentityError> {
        if value == "_" {
            return Self::parse("");
        }
        if value.len() > MAX_PATH_BYTES * 2 {
            return Err(IdentityError);
        }
        let bytes = URL_SAFE_NO_PAD.decode(value).map_err(|_| IdentityError)?;
        let root = Self::parse(String::from_utf8(bytes).map_err(|_| IdentityError)?)?;
        if root.key() != value {
            return Err(IdentityError);
        }
        Ok(root)
    }
    pub fn join(&self, path: &RelativePath) -> Result<RelativePath, IdentityError> {
        if self.as_str().is_empty() {
            Ok(path.clone())
        } else {
            RelativePath::parse(format!("{self}/{path}"))
        }
    }
}
