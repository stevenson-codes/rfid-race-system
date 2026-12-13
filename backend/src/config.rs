#[derive(Debug)]
pub enum ConfigError {
    Missing(String),
    Empty(String),
}

pub struct Config {
    /// Base URL including the scheme, e.g. "https://impinj-01-23-45.local",
    /// or "http://localhost:3001" for the fake reader.
    pub reader_url: String,
    pub reader_username: String,
    pub reader_password: String,
    pub listen_address: String,
}

impl Config {
    pub fn get_envs() -> Result<Config, ConfigError> {
        Ok(Config {
            reader_url: required("READER_URL")?,
            reader_username: required("READER_USERNAME")?,
            reader_password: required("READER_PASSWORD")?,
            listen_address: required("LISTEN_ADDRESS")?,
        })
    }

    pub fn stream_url(&self) -> String {
        // trim_end_matches avoids a double slash if the URL ends in "/".
        format!("{}/api/v1/data/stream", self.reader_url.trim_end_matches('/'))
    }
}

fn required(name: &str) -> Result<String, ConfigError> {
    let value = std::env::var(name).map_err(|_| ConfigError::Missing(name.to_string()))?;
    if value.is_empty() {
        return Err(ConfigError::Empty(name.to_string()));
    }
    Ok(value)
}
