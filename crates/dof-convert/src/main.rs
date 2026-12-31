use std::{error::Error, path::Path, process::ExitCode};

use dof_convert::{Format, export, import};
use libdof::{Dof, DofInternal};

const USAGE: &str = "\
Usage: dof-convert <INPUT> <OUTPUT> [--from FORMAT] [--to FORMAT]

Formats:
  dof         .dof
  mana2, akl  .jsonc for mana2 and akl.gg
  kanata      .kbd for kanata, only as output

The formats follow from the file names. Use --from and --to for files with another extension.
What can't be converted is listed on stderr.";

/// `None` is for .dof.
fn format(path: &str, option: &str, name: Option<&str>) -> Result<Option<Format>, Box<dyn Error>> {
    if let Some(name) = name {
        return match name {
            "dof" => Ok(None),
            name => Ok(Some(name.parse()?)),
        };
    }

    let extension = Path::new(path).extension().unwrap_or_default();
    let is_extension = |other: &str| extension.eq_ignore_ascii_case(other);
    if is_extension("dof") {
        return Ok(None);
    }
    let format = Format::ALL
        .into_iter()
        .find(|f| is_extension(f.extension()));
    format.map(Some).ok_or_else(|| {
        let names = Format::ALL.map(Format::name).join(", ");
        format!(
            "can't tell the format of {path} from its name, add {option} with one of: dof, {names}"
        )
        .into()
    })
}

fn report(title: &str, lost: &[String]) {
    if !lost.is_empty() {
        eprintln!("{title}");
        for lost in lost {
            eprintln!("  - {lost}");
        }
    }
}

fn run(
    input: &str,
    output: &str,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    let from = format(input, "--from", from)?;
    let to = format(output, "--to", to)?;

    let text = std::fs::read_to_string(input).map_err(|e| format!("can't read {input}: {e}"))?;
    let dof = match from {
        None => {
            serde_json::from_str::<Dof>(&text).map_err(|e| format!("can't parse {input}: {e}"))?
        }
        Some(format) => {
            let import = import(&text, format).map_err(|e| format!("can't parse {input}: {e}"))?;
            report("Not everything could be read:", &import.lost);

            let mut dof = DofInternal::from(import.dof);
            let name = Path::new(input).file_stem().unwrap_or_default();
            dof.name = name.to_string_lossy().into_owned();
            dof.into()
        }
    };

    let text = match to {
        None => serde_json::to_string_pretty(&dof)? + "\n",
        Some(format) => {
            let export = export(&dof, format)?;
            let title = format!("Not everything could be converted to {}:", format.name());
            report(&title, &export.lost);
            export.text
        }
    };
    std::fs::write(output, text).map_err(|e| format!("can't write {output}: {e}"))?;

    Ok(())
}

fn main() -> ExitCode {
    let mut files = Vec::new();
    let mut from = None;
    let mut to = None;

    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        let format = match arg {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--from" => &mut from,
            "--to" => &mut to,
            file => {
                files.push(file);
                continue;
            }
        };
        *format = args.next();
        if format.is_none() {
            eprintln!("{arg} needs a format\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    }

    let result = match files[..] {
        [input, output] => run(input, output, from, to),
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
