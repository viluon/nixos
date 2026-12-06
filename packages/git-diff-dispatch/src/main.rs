use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufWriter, IsTerminal, Read, Write};
use std::iter;
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::process::Command;

use anyhow::{Context, Result, ensure};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::{self, FilterType};
use image::{ImageFormat, Pixel, Rgba, RgbaImage};

const DIFFT_COMMAND: &str = env!("DIFFT_COMMAND");
const KITTY_IMAGE_PLACEHOLDER: &str = env!("KITTY_IMAGE_PLACEHOLDER");
const ROW_COLUMN_DIACRITICS: &str = include_str!(env!("ROW_COLUMN_DIACRITICS"));

const SNIFF_LENGTH: u64 = 64;
const PREVIEW_HEIGHT: u32 = 1024;
const PANEL_BORDER: u32 = 8;
const DIFFERENCE_GAIN: u16 = 4;
const TRANSMISSION_CHUNK: usize = 4096;

struct Picture {
    format: ImageFormat,
    pixels: RgbaImage,
    file_size: u64,
}

enum Revision {
    Absent,
    Present(Picture),
}

enum Change {
    Added(Picture),
    Removed(Picture),
    Modified(Picture, Picture),
}

impl Change {
    fn sides(&self) -> (Option<&Picture>, Option<&Picture>) {
        match self {
            Change::Added(new) => (None, Some(new)),
            Change::Removed(old) => (Some(old), None),
            Change::Modified(old, new) => (Some(old), Some(new)),
        }
    }
}

fn main() -> Result<()> {
    restore_default_sigpipe();
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    if let [path, old, _, _, new, _, _] = args.as_slice()
        && let Some(change) = load_change(old, new)
    {
        return diff_images(path, &change);
    }
    Err(exec_difft(&args)).context("cannot run difft")
}

fn restore_default_sigpipe() {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

fn exec_difft(args: &[OsString]) -> io::Error {
    let mut command = DIFFT_COMMAND.lines();
    Command::new(command.next().unwrap_or("difft"))
        .args(command)
        .args(args)
        .exec()
}

fn load_change(old: &OsStr, new: &OsStr) -> Option<Change> {
    match (load_revision(old)?, load_revision(new)?) {
        (Revision::Absent, Revision::Present(new)) => Some(Change::Added(new)),
        (Revision::Present(old), Revision::Absent) => Some(Change::Removed(old)),
        (Revision::Present(old), Revision::Present(new)) => Some(Change::Modified(old, new)),
        (Revision::Absent, Revision::Absent) => None,
    }
}

fn load_revision(path: &OsStr) -> Option<Revision> {
    if path == "/dev/null" {
        return Some(Revision::Absent);
    }
    let mut header = Vec::new();
    File::open(path)
        .ok()?
        .take(SNIFF_LENGTH)
        .read_to_end(&mut header)
        .ok()?;
    let format = image::guess_format(&header).ok()?;
    let bytes = fs::read(path).ok()?;
    let pixels = image::load_from_memory_with_format(&bytes, format)
        .ok()?
        .into_rgba8();
    Some(Revision::Present(Picture {
        format,
        pixels,
        file_size: bytes.len() as u64,
    }))
}

fn diff_images(path: &OsStr, change: &Change) -> Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    let path = path.to_string_lossy();
    if writes_to_terminal() {
        writeln!(out, "\x1b[1m{path}\x1b[0m --- image")?;
    } else {
        writeln!(out, "{path} --- image")?;
    }
    let (old, new) = change.sides();
    writeln!(out, "old: {}", describe(old))?;
    writeln!(out, "new: {}", describe(new))?;
    if let Change::Modified(old, new) = change
        && let Some(psnr) = measure_psnr(&old.pixels, &new.pixels)
    {
        writeln!(out, "PSNR: {psnr:.1} dB")?;
    }
    if let Some(terminal) = open_graphics_terminal()
        && show_inline(&mut out, terminal, &render_comparison(change)).is_err()
    {
        writeln!(out, "(preview failed)")?;
    }
    writeln!(out)?;
    out.flush()?;
    Ok(())
}

fn describe(picture: Option<&Picture>) -> String {
    match picture {
        None => "(none)".to_owned(),
        Some(picture) => format!(
            "{} {}x{}, {}",
            format!("{:?}", picture.format).to_uppercase(),
            picture.pixels.width(),
            picture.pixels.height(),
            format_file_size(picture.file_size),
        ),
    }
}

fn format_file_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    match unit {
        0 => format!("{bytes}B"),
        _ if value < 10.0 => format!("{:.1}{}", (value * 10.0).ceil() / 10.0, UNITS[unit]),
        _ => format!("{}{}", value.ceil(), UNITS[unit]),
    }
}

fn measure_psnr(old: &RgbaImage, new: &RgbaImage) -> Option<f64> {
    if old.dimensions() != new.dimensions() {
        return None;
    }
    let (squared_error, sample_count) = sample_colours(old)
        .zip(sample_colours(new))
        .fold((0_u64, 0_u64), |(sum, count), (a, b)| {
            (sum + u64::from(a.abs_diff(b)).pow(2), count + 1)
        });
    (squared_error > 0).then(|| {
        let mean_squared_error =
            squared_error as f64 / sample_count as f64 / f64::from(u8::MAX).powi(2);
        -10.0 * mean_squared_error.log10()
    })
}

fn sample_colours(image: &RgbaImage) -> impl Iterator<Item = u8> {
    image.pixels().flat_map(|pixel| pixel.to_rgb().0)
}

fn writes_to_terminal() -> bool {
    io::stdout().is_terminal()
        || env::var_os("GIT_PAGER_IN_USE").is_some_and(|value| value == "true")
}

fn open_graphics_terminal() -> Option<File> {
    let in_kitty = env::var_os("KITTY_WINDOW_ID").is_some_and(|id| !id.is_empty())
        || env::var_os("TERM").is_some_and(|term| term == "xterm-kitty");
    if !in_kitty || !writes_to_terminal() {
        return None;
    }
    OpenOptions::new().write(true).open("/dev/tty").ok()
}

fn render_comparison(change: &Change) -> RgbaImage {
    match change {
        Change::Added(only) | Change::Removed(only) => {
            shrink_to_fit(&only.pixels, u32::MAX, PREVIEW_HEIGHT)
        }
        Change::Modified(old, new) => {
            let mut panels = vec![
                scale_to_height(&old.pixels, PREVIEW_HEIGHT),
                scale_to_height(&new.pixels, PREVIEW_HEIGHT),
            ];
            if old.pixels.dimensions() == new.pixels.dimensions() {
                let difference = amplify_difference(&old.pixels, &new.pixels);
                panels.push(scale_to_height(&difference, PREVIEW_HEIGHT));
            }
            join_side_by_side(&panels)
        }
    }
}

fn amplify_difference(old: &RgbaImage, new: &RgbaImage) -> RgbaImage {
    let amplify = |a: u8, b: u8| (u16::from(a.abs_diff(b)) * DIFFERENCE_GAIN).min(255) as u8;
    RgbaImage::from_fn(old.width(), old.height(), |x, y| {
        let (a, b) = (old.get_pixel(x, y), new.get_pixel(x, y));
        Rgba([
            amplify(a[0], b[0]),
            amplify(a[1], b[1]),
            amplify(a[2], b[2]),
            u8::MAX,
        ])
    })
}

fn scale_to_height(image: &RgbaImage, height: u32) -> RgbaImage {
    let width = scale_length(image.width(), height, image.height());
    imageops::resize(image, width, height, FilterType::Lanczos3)
}

fn shrink_to_fit(image: &RgbaImage, max_width: u32, max_height: u32) -> RgbaImage {
    let (width, height) = image.dimensions();
    if width <= max_width && height <= max_height {
        return image.clone();
    }
    let (width, height) =
        if u64::from(width) * u64::from(max_height) > u64::from(height) * u64::from(max_width) {
            (max_width, scale_length(height, max_width, width))
        } else {
            (scale_length(width, max_height, height), max_height)
        };
    imageops::resize(image, width, height, FilterType::Lanczos3)
}

fn scale_length(length: u32, numerator: u32, denominator: u32) -> u32 {
    let scaled = u64::from(length) * u64::from(numerator) / u64::from(denominator);
    u32::try_from(scaled).unwrap_or(u32::MAX).max(1)
}

fn join_side_by_side(panels: &[RgbaImage]) -> RgbaImage {
    let width = panels
        .iter()
        .map(|panel| panel.width() + 2 * PANEL_BORDER)
        .sum();
    let height = panels.iter().map(RgbaImage::height).max().unwrap_or(0) + 2 * PANEL_BORDER;
    let mut canvas = RgbaImage::new(width, height);
    let mut left = 0;
    for panel in panels {
        imageops::replace(
            &mut canvas,
            panel,
            i64::from(left + PANEL_BORDER),
            i64::from(PANEL_BORDER),
        );
        left += panel.width() + 2 * PANEL_BORDER;
    }
    canvas
}

fn show_inline(out: &mut impl Write, mut terminal: File, image: &RgbaImage) -> Result<()> {
    let size = query_window_size(&terminal)?;
    let [columns, rows, width, height] =
        [size.ws_col, size.ws_row, size.ws_xpixel, size.ws_ypixel].map(u32::from);
    if [columns, rows, width, height].contains(&0) {
        return Ok(());
    }
    let fitted = shrink_to_fit(image, width, height / 2);
    let cell_columns = (fitted.width() * columns).div_ceil(width);
    let cell_rows = (fitted.height() * rows).div_ceil(height);
    let id = pick_image_id();
    transmit(&mut terminal, &fitted, id, cell_columns, cell_rows)?;
    print_placeholders(out, id, cell_columns, cell_rows)
}

fn query_window_size(terminal: &File) -> io::Result<libc::winsize> {
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    if unsafe { libc::ioctl(terminal.as_raw_fd(), libc::TIOCGWINSZ, &mut size) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(size)
}

fn pick_image_id() -> u32 {
    (RandomState::new().hash_one(()) as u32 & 0xFF_FFFF) | 1
}

fn transmit(
    terminal: &mut File,
    image: &RgbaImage,
    id: u32,
    columns: u32,
    rows: u32,
) -> Result<()> {
    let mut png = Vec::new();
    image.write_with_encoder(PngEncoder::new_with_quality(
        &mut png,
        CompressionType::Fast,
        PngFilter::Adaptive,
    ))?;
    let encoded = BASE64.encode(png);
    let chunks: Vec<&[u8]> = encoded.as_bytes().chunks(TRANSMISSION_CHUNK).collect();
    let mut terminal = BufWriter::new(terminal);
    let mut keys = format!("a=T,U=1,f=100,q=2,i={id},c={columns},r={rows},");
    for (index, chunk) in chunks.iter().enumerate() {
        let more = u8::from(index + 1 < chunks.len());
        write!(terminal, "\x1b_G{keys}m={more};")?;
        terminal.write_all(chunk)?;
        terminal.write_all(b"\x1b\\")?;
        keys.clear();
    }
    terminal.flush()?;
    Ok(())
}

fn print_placeholders(out: &mut impl Write, id: u32, columns: u32, rows: u32) -> Result<()> {
    let placeholder = parse_codepoint(KITTY_IMAGE_PLACEHOLDER)?;
    let diacritics = ROW_COLUMN_DIACRITICS
        .lines()
        .map(parse_codepoint)
        .collect::<Result<Vec<char>>>()?;
    ensure!(
        rows as usize <= diacritics.len(),
        "{rows} rows exceed the diacritics table"
    );
    let [_, red, green, blue] = id.to_be_bytes();
    let first_column = diacritics[0];
    let rest: String = iter::repeat_n(placeholder, columns as usize - 1).collect();
    for row in &diacritics[..rows as usize] {
        writeln!(
            out,
            "\x1b[38;2;{red};{green};{blue}m{placeholder}{row}{first_column}{rest}\x1b[39m"
        )?;
    }
    Ok(())
}

fn parse_codepoint(hex: &str) -> Result<char> {
    u32::from_str_radix(hex, 16)
        .ok()
        .and_then(char::from_u32)
        .with_context(|| format!("invalid codepoint {hex}"))
}
