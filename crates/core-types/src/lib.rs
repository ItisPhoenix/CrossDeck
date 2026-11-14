//! Shared build metadata. No device identity or session implementation in M0.
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Brand {
    pub name: String,
    pub short_name: String,
    pub windows_id: String,
    pub android_id: String,
    pub repository: String,
    pub accent: String,
}

pub fn brand() -> Result<Brand, serde_json::Error> {
    serde_json::from_str(include_str!("../../../brand.json"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn shared_brand_is_complete() {
        let brand = super::brand().unwrap();
        assert!(!brand.name.is_empty());
        assert!(brand.repository.starts_with("https://"));
        assert_eq!(brand.accent.len(), 7);
        assert!(brand.android_id.contains('.'));
    }
}
