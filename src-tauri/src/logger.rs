//! Writes the launcher log to `logs/launcher.log` (the previous five runs are kept as launcher-1.log ...).
//! Access tokens are never logged; [`redact`] removes anything that looks like one from command lines.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::sync::Mutex;

struct FileLogger {
    file: Mutex<File>,
}

impl log::Log for FileLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info || m.target().starts_with("mlb_launcher")
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let line = format!("[{}] [{}] {}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), r.level(), r.args());
        if let Ok(mut f) = self.file.lock() {
            let _ = f.write_all(line.as_bytes());
        }
        #[cfg(debug_assertions)]
        eprint!("{line}");
    }

    fn flush(&self) {
        if let Ok(mut f) = self.file.lock() {
            let _ = f.flush();
        }
    }
}

pub fn init() {
    let dir = crate::paths::logs_dir();
    let _ = fs::create_dir_all(&dir);
    // rotate: launcher.log -> launcher-1.log -> ... -> launcher-5.log
    for i in (1..5).rev() {
        let _ = fs::rename(dir.join(format!("launcher-{i}.log")), dir.join(format!("launcher-{}.log", i + 1)));
    }
    let _ = fs::rename(dir.join("launcher.log"), dir.join("launcher-1.log"));
    let file = OpenOptions::new().create(true).append(true).open(dir.join("launcher.log"));
    if let Ok(file) = file {
        let _ = log::set_boxed_logger(Box::new(FileLogger { file: Mutex::new(file) }));
        log::set_max_level(log::LevelFilter::Debug);
    }
}

/// Replaces the value after `--accessToken` and any long JWT-like string with `<hidden>`.
pub fn redact(text: &str) -> String {
    let mut out = Vec::new();
    let mut hide_next = false;
    for part in text.split(' ') {
        if hide_next {
            out.push("<hidden>".to_string());
            hide_next = false;
            continue;
        }
        if part == "--accessToken" {
            hide_next = true;
        }
        if part.len() > 120 && part.matches('.').count() >= 2 && !part.contains(std::path::MAIN_SEPARATOR) {
            out.push("<hidden>".to_string());
        } else {
            out.push(part.to_string());
        }
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn hides_tokens() {
        let jwt = format!("eyJ{}.{}.{}", "a".repeat(60), "b".repeat(60), "c".repeat(40));
        let line = format!("java -cp x Main --username Steve --accessToken {jwt} --uuid 123");
        let r = super::redact(&line);
        assert!(!r.contains(&jwt));
        assert!(r.contains("--accessToken <hidden>"));
        assert!(r.contains("--username Steve"));
        assert!(super::redact(&format!("Bearer {jwt}")).contains("<hidden>"));
    }
}
