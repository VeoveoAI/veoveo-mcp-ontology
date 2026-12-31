//! Directory publication is independent of native record descriptions.
use super::{BundleRoot, IdentityError};
use serde::{Deserialize, Serialize};
use veoveo_hub_sdk::publication::Publication;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Okf {
    #[serde(deserialize_with = "version")]
    revision: u8,
    profile: Format,
    pub root: BundleRoot,
}

#[derive(Debug, Serialize, Deserialize)]
enum Format {
    #[serde(rename = "okf")]
    Okf,
}

fn version<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    match u8::deserialize(d)? {
        1 => Ok(1),
        _ => Err(serde::de::Error::custom(
            "unsupported OKF declaration revision",
        )),
    }
}

impl Okf {
    pub fn from_directory(path: impl Into<String>) -> Result<Self, IdentityError> {
        Ok(Self {
            revision: 1,
            profile: Format::Okf,
            root: BundleRoot::parse(path)?,
        })
    }
}
impl Publication for Okf {
    const EXTENSION: &'static str = veoveo_hub_sdk::ontology::EXTENSION_ID;
    const AUTHORITY: &'static str = "okf";
    const DEFINITIONS: bool = true;
    fn path(&self) -> &str {
        self.root.as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_both_ends_of_the_declaration() {
        for root in ["", "nested/source", "a b/é"] {
            let value = serde_json::to_value(Okf::from_directory(root).unwrap()).unwrap();
            assert_eq!(serde_json::from_value::<Okf>(value).unwrap().path(), root);
        }
        assert!(Okf::from_directory(["a"; 17].join("/")).is_err());
        for (revision, root) in [(2, "a"), (1, "a/../b")] {
            assert!(
                serde_json::from_value::<Okf>(
                    serde_json::json!({"revision":revision,"root":root,"profile":"okf"})
                )
                .is_err()
            );
        }
    }
}
