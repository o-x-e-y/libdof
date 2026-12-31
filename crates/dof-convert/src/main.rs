use std::process::ExitCode;

use dof_convert::{Format, export};
use libdof::Dof;

const USAGE: &str = "\
Usage: dof-convert <FORMAT> <LAYOUT.dof> [OUTPUT]

Formats:
  mana2, akl  .jsonc for mana2 and akl.gg
  kanata      .kbd for kanata

Without OUTPUT, the result is printed. What the format can't represent is listed on stderr.";

fn run(format: &str, input: &str, output: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let format = format.parse::<Format>()?;
    let json = std::fs::read_to_string(input).map_err(|e| format!("can't read {input}: {e}"))?;
    let dof =
        serde_json::from_str::<Dof>(&json).map_err(|e| format!("can't parse {input}: {e}"))?;
    let export = export(&dof, format)?;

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
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();

    let result = match args[..] {
        ["-h" | "--help"] => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        [format, input] => run(format, input, None),
        [format, input, output] => run(format, input, Some(output)),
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
