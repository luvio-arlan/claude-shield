pub mod extras;
pub mod protection;
pub mod spaces;
pub mod switches;
pub mod telemetry;

use claude_shield_core::config::ShieldConfig;
use serde::Serialize;

pub type Reply<T> = Result<T, String>;

pub fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub async fn blocking<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Reply<T> {
    tokio::task::spawn_blocking(job).await.map_err(err)
}

pub fn config() -> ShieldConfig {
    ShieldConfig::load_cached()
}

#[derive(Serialize)]
pub struct Message {
    pub ok: bool,
    pub message: String,
}
