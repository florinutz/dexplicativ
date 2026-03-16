use std::path::Path;

use crate::db;
use crate::importer::mysql_dump;

const DUMP_URL: &str = "https://dexonline.ro/static/download/dex-database.sql.gz";

pub async fn run(file: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let db_conn = db::init().await?;
    let db_path = db::data_dir().join("surreal");

    let dump_path = match file {
        Some(path) => std::path::PathBuf::from(path),
        None => {
            let download_dir = db::data_dir();
            std::fs::create_dir_all(&download_dir)?;
            let dest = download_dir.join("dex-database.sql.gz");

            if dest.exists() {
                eprintln!("Using cached dump at {}", dest.display());
                eprintln!("Delete it and re-run to download a fresh copy.");
            } else {
                download_dump(&dest).await?;
            }
            dest
        }
    };

    if !dump_path.exists() {
        return Err(format!("File not found: {}", dump_path.display()).into());
    }

    eprintln!("Importing from {}...", dump_path.display());
    let stats = mysql_dump::import(&db_conn, &dump_path).await?;
    eprintln!("{stats}");

    let data_size = db::schema::dir_size(&db_path);
    eprintln!("  Data size: {}MB", data_size / (1024 * 1024));

    eprintln!("\nBuilding indexes:");
    let _reports = db::schema::apply_indexes(&db_conn, &db_path).await?;

    let final_size = db::schema::dir_size(&db_path);
    eprintln!("\nTotal: {}MB on disk", final_size / (1024 * 1024),);

    Ok(())
}

async fn download_dump(dest: &Path) -> Result<(), Box<dyn std::error::Error>> {
    use futures_util::StreamExt;
    use indicatif::{ProgressBar, ProgressStyle};

    eprintln!("Downloading MySQL dump from dexonline.ro...");

    let response = reqwest::get(DUMP_URL).await?.error_for_status()?;
    let total = response.content_length().unwrap_or(0);

    let pb = ProgressBar::new(total);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("{spinner:.green} [{bar:40.cyan/blue}] {bytes}/{total_bytes} ({eta})")
            .unwrap()
            .progress_chars("=>-"),
    );

    let mut file = std::fs::File::create(dest)?;
    let mut stream = response.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        pb.inc(chunk.len() as u64);
        std::io::Write::write_all(&mut file, &chunk)?;
    }

    pb.finish_with_message("Download complete");
    Ok(())
}
