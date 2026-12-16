//! The options that are handled before any window opens.
//!
//! GITKRAB_EXE names the program to test instead of the one built with the
//! tests: on Windows the tests run apart from where they were built.

use std::process::{Command, Output};

fn gitkrab(argument: &str) -> Output {
    let program =
        std::env::var_os("GITKRAB_EXE").unwrap_or_else(|| env!("CARGO_BIN_EXE_gitkrab").into());
    Command::new(program).arg(argument).output().expect("gitkrab runs")
}

#[test]
fn version() {
    for argument in ["--version", "-V"] {
        let output = gitkrab(argument);
        assert!(output.status.success());
        let expected = format!("gitkrab {}\n", env!("CARGO_PKG_VERSION"));
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    }
}

#[test]
fn help() {
    for argument in ["--help", "-h"] {
        let output = gitkrab(argument);
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("Usage: gitkrab [PATH]"));
    }
}

#[test]
fn unknown_options_are_not_paths() {
    for argument in ["--verison", "-x"] {
        let output = gitkrab(argument);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(&format!("unknown option {argument}")), "{stderr}");
        assert!(stderr.contains("Usage: gitkrab [PATH]"), "{stderr}");
    }
}
