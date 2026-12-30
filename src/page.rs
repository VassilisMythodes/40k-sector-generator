//! The command line in a web page. `web/site/worker.js` calls [`run`] with what the
//! visitor typed and receives the text that a terminal would show.

use std::io;
use std::process::ExitCode;

use clap::Parser as _;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = page)]
    pub fn stdout(text: &str);
    #[wasm_bindgen(js_namespace = page)]
    pub fn stderr(text: &str);
}

// A browser has no terminal: there, the macros of `std` print nothing.
macro_rules! print {
    ($($arg:tt)*) => { crate::page::stdout(&format!($($arg)*)) };
}
macro_rules! println {
    ($($arg:tt)*) => { crate::page::stdout(&(format!($($arg)*) + "\n")) };
}
macro_rules! eprintln {
    ($($arg:tt)*) => { crate::page::stderr(&(format!($($arg)*) + "\n")) };
}

pub struct Stderr;

impl io::Write for Stderr {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        stderr(&String::from_utf8_lossy(bytes));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Runs one command and returns its exit code. `args` does not include the program name.
#[wasm_bindgen]
pub fn run(args: Vec<String>) -> u8 {
    std::panic::set_hook(Box::new(|info| stderr(&format!("{info}\n"))));
    let args = std::iter::once("sectorforge".to_string()).chain(args);
    let code = match crate::cli::Cli::try_parse_from(args) {
        Ok(cli) => crate::run(cli),
        Err(e) => {
            let show = if e.use_stderr() { stderr } else { stdout };
            show(&e.render().to_string());
            return e.exit_code() as u8;
        }
    };
    // `ExitCode` can be compared but not read.
    let is_code = |n: &u8| ExitCode::from(*n) == code;
    (0..=u8::MAX).find(is_code).unwrap_or(1)
}
