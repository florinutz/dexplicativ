pub mod queries;
pub mod schema;

use std::path::PathBuf;
use surrealdb::engine::local::{Db, RocksDb};
use surrealdb::Surreal;

/// Get the XDG data directory for dex.
pub fn data_dir() -> PathBuf {
    let base = dirs_or_default();
    base.join("dex")
}

fn dirs_or_default() -> PathBuf {
    // XDG_DATA_HOME or ~/.local/share
    std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            PathBuf::from(home).join(".local").join("share")
        })
}

/// Initialize SurrealDB with embedded RocksDB backend.
pub async fn connect() -> Result<Surreal<Db>, Box<dyn std::error::Error>> {
    let db_path = data_dir().join("surreal");
    std::fs::create_dir_all(&db_path)?;

    let db = Surreal::new::<RocksDb>(db_path.to_str().unwrap()).await?;
    db.use_ns("dexplicativ").use_db("dexplicativ").await?;

    Ok(db)
}

/// Initialize SurrealDB and apply schema.
pub async fn init() -> Result<Surreal<Db>, Box<dyn std::error::Error>> {
    let db = connect().await?;
    schema::apply_tables(&db).await?;
    Ok(db)
}
