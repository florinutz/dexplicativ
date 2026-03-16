use crate::db;
use std::io::{self, BufRead, Write};

pub fn run(force: bool) -> Result<(), Box<dyn std::error::Error>> {
    let path = db::data_dir();

    if !path.exists() {
        println!("No database found at {}", path.display());
        return Ok(());
    }

    let size = db::schema::dir_size(&path);
    let size_mb = size / (1024 * 1024);

    println!("Database path: {}", path.display());
    println!("Size: {} MB", size_mb);

    if !force {
        print!("Remove database? [y/N] ");
        io::stdout().flush()?;
        let mut input = String::new();
        io::stdin().lock().read_line(&mut input)?;
        if !input.trim().eq_ignore_ascii_case("y") {
            println!("Aborted.");
            return Ok(());
        }
    }

    std::fs::remove_dir_all(&path)?;
    println!("Database removed. Run `dex update` to rebuild.");

    Ok(())
}
