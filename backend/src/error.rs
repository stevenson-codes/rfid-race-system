use crate::config::ConfigError;
use crate::reader::ReaderError;

#[derive(Debug)]
pub enum AppError {
    Config(ConfigError),
    Io(std::io::Error),
    Reader(ReaderError),
}

impl From<ConfigError> for AppError {
    fn from(e: ConfigError) -> Self {
        AppError::Config(e)
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::Io(e)
    }
}

impl From<ReaderError> for AppError {
    fn from(e: ReaderError) -> Self {
        AppError::Reader(e)
    }
}
