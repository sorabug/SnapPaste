use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use parking_lot::Mutex;

static LOG_FILE: OnceLock<Mutex<PathBuf>> = OnceLock::new();

pub fn init(logs_dir: PathBuf) {
    let _ = fs::create_dir_all(&logs_dir);
    let path = logs_dir.join("SnapPaste.log");
    // Rotate if > 2 MB
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 2 * 1024 * 1024 {
            let backup = logs_dir.join("SnapPaste.log.old");
            let _ = fs::rename(&path, backup);
        }
    }
    let _ = LOG_FILE.set(Mutex::new(path));
    info("SnapPaste logger initialized");
}

pub fn info(msg: &str) {
    write_line("INFO", msg);
}

pub fn error(msg: &str) {
    write_line("ERROR", msg);
}

fn write_line(level: &str, msg: &str) {
    let Some(lock) = LOG_FILE.get() else {
        return;
    };
    let path = lock.lock();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&*path) {
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        let _ = writeln!(file, "[{}] [{}] {}", ts, level, msg);
    }
}
