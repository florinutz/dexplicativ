use crate::db;
use crate::db::queries;
use crate::importer::xml_v5;

pub async fn run(full: bool) -> Result<(), Box<dyn std::error::Error>> {
    let db_conn = db::connect().await?;

    if !queries::is_populated(&db_conn).await? {
        return Err("Database is empty. Run `dex update` first to import the dictionary.".into());
    }

    let last_sync = if full {
        None
    } else {
        queries::get_meta(&db_conn, "last_sync").await?
    };

    eprintln!(
        "Syncing{}...",
        match &last_sync {
            Some(date) => format!(" (changes since {date})"),
            None => " (full XML snapshot)".into(),
        }
    );

    let (new_date, stats) = xml_v5::sync(&db_conn, last_sync.as_deref()).await?;

    queries::set_meta(&db_conn, "last_sync", &new_date).await?;

    eprintln!("{stats}");
    eprintln!("Sync date stored: {new_date}");

    Ok(())
}
