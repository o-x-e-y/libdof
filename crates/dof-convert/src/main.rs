use std::{
    error::Error,
    fs::OpenOptions,
    io::{ErrorKind, Write},
    path::Path,
    process::ExitCode,
};

use dof_convert::{Format, Options, export, import};
use libdof::{Dof, DofInternal};

const USAGE: &str = "\
Usage: dof-convert <INPUT> <OUTPUT> [--from FORMAT] [--to FORMAT] [--board FILE] [-f | --force]

Formats:
  dof         .dof
  mana2, akl  .jsonc for mana2 and akl.gg
  kanata      .kbd for kanata, only as output
  zmk         .keymap for ZMK, only as output

The formats follow from the file names. Use --from and --to for files with another extension.
With --board, a keymap for ZMK has the keys in the order of that keyboard. FILE is a devicetree file
with a zmk,physical-layout, like the ones in ZMK's app/dts/layouts.
If OUTPUT exists already, it's only replaced with --force.
What can't be converted is listed on stderr.";

/// `None` is for .dof.
fn format(path: &str, option: &str, name: Option<&str>) -> Result<Option<Format>, Box<dyn Error>> {
    let names = Format::ALL.map(Format::name).join(", ");
    if let Some(name) = name {
        if name.eq_ignore_ascii_case("dof") {
            return Ok(None);
        }
        let format = name.parse().map(Some);
        return format
            .map_err(|_| format!("unknown format '{name}', expected one of: dof, {names}").into());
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
    board: Option<&str>,
    force: bool,
) -> Result<(), Box<dyn Error>> {
    let from = format(input, "--from", from)?;
    let to = format(output, "--to", to)?;
    if board.is_some() && to != Some(Format::Zmk) {
        return Err("--board is only for converting to zmk".into());
    }
    let board = board
        .map(|path| std::fs::read_to_string(path).map_err(|e| format!("can't read {path}: {e}")));
    let options = Options {
        board: board.transpose()?,
    };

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
            let export = export(&dof, format, &options)?;
            let title = format!("Not everything could be converted to {}:", format.name());
            report(&title, &export.lost);
            export.text
        }
    };

    let mut file = OpenOptions::new();
    match force {
        true => file.create(true).truncate(true),
        false => file.create_new(true),
    };
    let file = file.write(true).open(output);
    file.and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => {
                format!("{output} already exists, use --force to replace it").into()
            }
            _ => format!("can't write {output}: {e}").into(),
        })
}

fn main() -> ExitCode {
    let mut files = Vec::new();
    let mut from = None;
    let mut to = None;
    let mut board = None;
    let mut force = false;

    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        let option = match arg {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--from" => &mut from,
            "--to" => &mut to,
            "--board" => &mut board,
            "-f" | "--force" => {
                force = true;
                continue;
            }
            file => {
                files.push(file);
                continue;
            }
        };
        *option = args.next();
        if option.is_none() {
            let value = if arg == "--board" { "file" } else { "format" };
            eprintln!("{arg} needs a {value}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    }

    let result = match files[..] {
        [input, output] => run(input, output, from, to, board, force),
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
