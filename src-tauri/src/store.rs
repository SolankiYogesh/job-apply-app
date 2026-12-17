use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, sync::Mutex};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Settings {
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub gmail: String,
    pub country_code: String,
    pub resume_path: String,
    /// Attach a PDF resume unchanged instead of converting and tailoring it.
    pub keep_pdf: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Draft {
    pub id: String,
    pub source: String,
    pub jd: String,
    pub company: String,
    pub role: String,
    /// "email", "whatsapp" or "manual"
    pub channel: String,
    pub to: String,
    pub phone: String,
    pub subject: String,
    pub body: String,
    pub pdf: String,
    /// "review", "sent" or "whatsapp_opened"
    pub status: String,
    pub warnings: Vec<String>,
}

pub fn load<T: DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    match fs::read_to_string(path) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{} is damaged: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

pub fn save<T: Serialize>(path: &PathBuf, value: &T) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(value).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn entry(name: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new("job-apply", name).map_err(|e| e.to_string())
}
/// Read once per launch, so the Keychain asks at most once.
static READ: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

pub fn set_secret(name: &str, value: &str) -> Result<(), String> {
    entry(name)?.set_password(value).map_err(|e| e.to_string())?;
    READ.lock().map_err(|e| e.to_string())?.insert(name.into(), value.into());
    Ok(())
}
pub fn get_secret(name: &str) -> Result<String, String> {
    let mut read = READ.lock().map_err(|e| e.to_string())?;
    if let Some(value) = read.get(name) {
        return Ok(value.clone());
    }
    let value = entry(name)?.get_password().map_err(|_| format!("No {name} saved. Add it in Settings."))?;
    read.insert(name.into(), value.clone());
    Ok(value)
}
