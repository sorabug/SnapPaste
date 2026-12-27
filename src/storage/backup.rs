use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub fn export_backup(data_dir: &Path, target_zip: &Path) -> io::Result<()> {
    let file = File::create(target_zip)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for entry in WalkDir::new(data_dir).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.is_dir() {
            continue;
        }
        let rel = match path.strip_prefix(data_dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let name = rel.to_string_lossy().replace('\\', "/");
        if name.ends_with(".db-wal") || name.ends_with(".db-shm") {
            continue;
        }
        zip.start_file(&name, options)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
        let mut f = File::open(path)?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        zip.write_all(&buf)?;
    }

    zip.finish()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    Ok(())
}

pub fn import_backup(source_zip: &Path, data_dir: &Path) -> io::Result<()> {
    let file = File::open(source_zip)?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

    fs::create_dir_all(data_dir)?;

    // Validate archive contains SnapPaste.db (or legacy snappaste.db)
    let has_db = (0..archive.len()).any(|i| {
        archive
            .by_index(i)
            .map(|f| f.name() == "SnapPaste.db" || f.name() == "snappaste.db")
            .unwrap_or(false)
    });
    if !has_db {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid backup archive: missing SnapPaste.db",
        ));
    }

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let out_path = match entry.enclosed_name() {
            Some(p) => data_dir.join(p),
            None => continue,
        };
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = File::create(&out_path)?;
            io::copy(&mut entry, &mut out_file)?;
        }
    }
    Ok(())
}
