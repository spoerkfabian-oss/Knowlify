//! Knowlify: starts the window.
//!
//! `--vault <folder>` and `--open <note>` choose what is shown, `--demo` shows made-up notes,
//! `--screenshot <file.png>` saves a picture of the loaded window and quits.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use anyhow::{bail, Context as _};
use knowlify_app::app::{Action, App};
use knowlify_app::{demo, lang, look, monitor, own_folder};
use knowlify_core::path::NotePath;
use knowlify_core::settings;

/// The command line.
#[derive(Debug, Default)]
struct Args {
    vault: Option<PathBuf>,
    open: Option<NotePath>,
    demo: bool,
    screenshot: Option<PathBuf>,
}

/// Reads the command line.
fn parse_args(mut args: impl Iterator<Item = OsString>) -> anyhow::Result<Args> {
    let mut parsed = Args::default();
    while let Some(arg) = args.next() {
        let arg = arg.to_string_lossy();
        let mut value = |what: &str| args.next().with_context(|| format!("{arg} needs {what}"));
        match &*arg {
            "--vault" => parsed.vault = Some(value("a folder")?.into()),
            "--open" => {
                let note = value("a note inside the vault")?;
                let note = note.to_str().context("the note's name is not valid text")?;
                parsed.open = Some(NotePath::existing(note).with_context(|| note.to_owned())?);
            }
            "--demo" => parsed.demo = true,
            "--screenshot" => parsed.screenshot = Some(value("a .png file")?.into()),
            other => bail!(
                "unknown argument {other:?} (known: --vault <folder>, --open <note.md>, --demo, \
                 --screenshot <file.png>)"
            ),
        }
    }
    if parsed.demo && parsed.vault.is_some() {
        bail!("--demo has its own folder and cannot be combined with --vault");
    }
    Ok(parsed)
}

/// Writes `image` as a PNG file.
fn save_png(image: &egui::ColorImage, path: &Path) -> anyhow::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let [w, h] = image.size;
    let mut encoder = png::Encoder::new(file, u32::try_from(w)?, u32::try_from(h)?);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    writer.write_image_data(&bytes)?;
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let result = run();
    // The Windows program has no console that could show the reason.
    #[cfg(all(windows, not(debug_assertions)))]
    if let Err(e) = &result {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Knowlify")
            .set_description(format!("{e:#}"))
            .show();
    }
    result
}

fn run() -> anyhow::Result<()> {
    let mut args = parse_args(std::env::args_os().skip(1))?;
    // Deleted when the program ends.
    let demo = args.demo.then(demo::create).transpose()?;
    let mut settings = settings::default_folder();
    monitor::introduce();
    monitor::set(settings.as_deref().is_none_or(settings::monitor));
    if let Some(demo) = &demo {
        settings = None;
        args.vault = Some(demo.path().to_owned());
    }
    let language = settings.as_deref().and_then(settings::language);
    lang::choose(language);
    let pens = settings.as_deref().and_then(settings::pens);
    let marks = settings.as_deref().and_then(settings::marks);
    let sorting = settings.as_deref().and_then(settings::sorting);
    let vault = args
        .vault
        .or_else(|| settings.as_deref().and_then(own_folder::at_start));

    let (shot_tx, shot_rx) = mpsc::channel::<anyhow::Result<()>>();
    let screenshot = args.screenshot.clone();
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("Knowlify")
            .with_app_id("knowlify")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!(
                "../assets/icon-256.png"
            ))?)
            .with_inner_size([1100.0, 720.0]),
        ..Default::default()
    };
    let window = eframe::run_native(
        "Knowlify",
        options,
        Box::new(move |cc| {
            look::apply(&cc.egui_ctx);
            let mut app = App::new(cc.egui_ctx.clone(), settings).with_language(language);
            if let Some(pens) = pens {
                app = app.with_pens(&pens);
            }
            if let Some(sorting) = sorting {
                app = app.with_sorting(&sorting);
            }
            if let Some(marks) = marks {
                app = app.with_marks(&marks);
            }
            if let Some(vault) = vault {
                app.open_vault(vault);
                if let Some(note) = args.open {
                    app.execute(Action::Open(note), 0.0);
                }
            }
            if let Some(path) = screenshot {
                let ctx = cc.egui_ctx.clone();
                app = app.with_screenshot(Box::new(move |image| {
                    let _ = shot_tx.send(save_png(&image, &path));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }));
            }
            Ok(Box::new(app))
        }),
    );
    monitor::finish();
    window.map_err(|e| anyhow::anyhow!("the window could not be opened: {e}"))?;
    if let Some(path) = args.screenshot {
        shot_rx
            .try_recv()
            .context("the window closed before the screenshot was taken")?
            .with_context(|| format!("could not save {}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> anyhow::Result<Args> {
        parse_args(list.iter().map(OsString::from))
    }

    #[test]
    fn the_command_line_is_read() {
        let parsed = args(&["--vault", "notes", "--open", "a/b.md"]).unwrap();
        assert_eq!(parsed.vault, Some(PathBuf::from("notes")));
        assert_eq!(parsed.open.unwrap().as_str(), "a/b.md");
        assert!(args(&["--demo"]).unwrap().demo);
        assert!(args(&["--vault"]).is_err());
        assert!(args(&["--open", "../secret.md"]).is_err());
        assert!(args(&["--demo", "--vault", "x"]).is_err());
        assert!(args(&["--what"]).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt as _;
            let odd = || OsString::from_vec(vec![b'a', 0xff]);
            assert!(parse_args([odd()].into_iter()).is_err());
            let vault = parse_args(["--vault".into(), odd()].into_iter()).unwrap();
            assert_eq!(vault.vault, Some(PathBuf::from(odd())));
        }
    }
}
