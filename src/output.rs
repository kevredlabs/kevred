use std::fmt::Display;
use std::io::{self, IsTerminal};

use kevred::error::Result;
use serde::Serialize;

const GREEN: &str = "32";
const RED: &str = "31";
const CYAN: &str = "36";
const DIM: &str = "2";
const BOLD: &str = "1";

pub fn success(title: impl Display) {
    println!("{} {}", paint("✅", GREEN, true), paint(title, BOLD, true));
}

pub fn info(title: impl Display) {
    println!("{} {}", paint("🔎", CYAN, true), paint(title, BOLD, true));
}

pub fn note(message: impl Display) {
    println!("{} {message}", paint("•", DIM, true));
}

pub fn field(label: &str, value: impl Display) {
    println!("  {:<12} {value}", paint(label, DIM, true));
}

/// Print one machine-readable object. Errors still go to stderr with exit code 1.
pub fn json(value: &impl Serialize) -> Result<()> {
    println!("{}", serde_json::to_string(value)?);
    Ok(())
}

pub fn error(err: impl Display) {
    eprintln!("{} {}", paint("❌", RED, false), paint(err, RED, false));
}

fn paint(text: impl Display, code: &str, stdout: bool) -> String {
    let text = text.to_string();
    if color_enabled(stdout) {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text
    }
}

fn color_enabled(stdout: bool) -> bool {
    if std::env::var_os("NO_COLOR").is_some() {
        return false;
    }
    if stdout {
        io::stdout().is_terminal()
    } else {
        io::stderr().is_terminal()
    }
}
