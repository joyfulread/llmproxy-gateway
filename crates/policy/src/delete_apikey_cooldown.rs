use serde::Deserialize;

/// We require that the api key not to be deleted
/// within a certain period after the last topup.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct DeleteApiKeyCoolDown {
    pub seconds: Option<u64>,
}

impl DeleteApiKeyCoolDown {
    pub fn from_reader<R: std::io::Read>(rdr: R) -> Result<Self, &'static str> {
        serde_yml::from_reader(rdr).map_err(|_| "failed to parse delete api key cool down")
    }
}
