use std::process::ExitCode;

use dof_convert::{Format, Options, export};
use libdof::Dof;

const USAGE: &str = "\
Usage: dof-convert <FORMAT> <LAYOUT.dof> [OUTPUT] [--board FILE]

Formats:
  mana2, akl  .jsonc for mana2 and akl.gg
  kanata      .kbd for kanata
  zmk         .keymap for ZMK. With --board, the keys are in the order of that keyboard. FILE is
              a devicetree file with a zmk,physical-layout, like the ones in ZMK's
              app/dts/layouts

Without OUTPUT, the result is printed. What the format can't represent is listed on stderr.";

fn run(
    format: &str,
    input: &str,
    output: Option<&str>,
    options: &Options,
) -> Result<(), Box<dyn std::error::Error>> {
    let format = format.parse::<Format>()?;
    let json = std::fs::read_to_string(input).map_err(|e| format!("can't read {input}: {e}"))?;
    let dof =
        serde_json::from_str::<Dof>(&json).map_err(|e| format!("can't parse {input}: {e}"))?;
    let export = export(&dof, format, options)?;

    match output {
        Some(path) => {
            std::fs::write(path, export.text).map_err(|e| format!("can't write {path}: {e}"))?
        }
        None => print!("{}", export.text),
    }

    if !export.lost.is_empty() {
        eprintln!("Not everything could be converted to {}:", format.name());
        for lost in export.lost {
            eprintln!("  - {lost}");
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    let mut options = Options::default();
    if let Some(i) = args.iter().position(|arg| arg == "--board") {
        args.remove(i);
        if i == args.len() {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
        let path = args.remove(i);
        match std::fs::read_to_string(&path) {
            Ok(board) => options.board = Some(board),
            Err(e) => {
                eprintln!("can't read {path}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();

    let result = match args[..] {
        ["-h" | "--help"] => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        [format, input] => run(format, input, None, &options),
        [format, input, output] => run(format, input, Some(output), &options),
        _ => Err(USAGE.into()),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
