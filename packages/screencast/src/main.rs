mod cursor;

use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use signal_hook::consts::SIGINT;

const POLL_INTERVAL: Duration = Duration::from_millis(1000 / 60);
const INTERRUPT_GRACE: Duration = Duration::from_secs(3);
const SMOOTHING: f64 = 0.25;
const DIM: &str = "#00000066";

enum Mode {
    Region,
    Output,
    Follow,
}

struct Follow {
    connector: String,
    width: i64,
    height: i64,
    crop_width: i64,
    crop_height: i64,
}

struct PidFile(PathBuf);

impl Drop for PidFile {
    fn drop(&mut self) {
        if read_pid(&self.0) == Some(std::process::id() as i32) {
            let _ = fs::remove_file(&self.0);
        }
    }
}

fn read_pid(path: &Path) -> Option<i32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn same_program(pid: i32) -> bool {
    let exe = |pid: &str| fs::read_link(format!("/proc/{pid}/exe")).ok();
    exe(&pid.to_string()).is_some_and(|other| Some(other) == exe("self"))
}

fn interrupt(pid: u32) {
    unsafe { libc::kill(pid as i32, libc::SIGINT) };
}

fn notify_command(args: &[&str]) -> Command {
    let mut command = Command::new("notify-send");
    command
        .args([
            "-a",
            "screencast",
            "-h",
            "string:x-dunst-stack-tag:screencast",
        ])
        .args(args);
    command
}

fn notify(args: &[&str]) -> Result<String> {
    let output = notify_command(args).output().context("notify-send")?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn show_stop_button(stop: Arc<AtomicBool>) -> Result<Child> {
    let mut notification = notify_command(&[
        "-t",
        "0",
        "-A",
        "default=Stop recording",
        "Recording",
        "Click or press the shortcut again to stop",
    ])
    .stdout(Stdio::piped())
    .spawn()
    .context("notify-send")?;
    let mut stdout = notification.stdout.take().context("notify-send stdout")?;
    thread::spawn(move || {
        let mut action = String::new();
        if stdout.read_to_string(&mut action).is_ok() && action.trim() == "default" {
            stop.store(true, Ordering::SeqCst);
        }
    });
    Ok(notification)
}

fn remux(recording: &Path, output: &Path) -> Result<()> {
    let result = run(Command::new("ffmpeg")
        .args(["-loglevel", "error", "-i"])
        .arg(recording)
        .args(["-c", "copy", "-movflags", "+faststart"])
        .arg(output));
    if result.is_ok() {
        fs::remove_file(recording)?;
    }
    result
}

fn run(command: &mut Command) -> Result<()> {
    let status = command.status().with_context(|| format!("{command:?}"))?;
    ensure!(status.success(), "{command:?} failed with {status}");
    Ok(())
}

fn capture(command: &mut Command) -> Result<String> {
    let output = command.output().with_context(|| format!("{command:?}"))?;
    ensure!(
        output.status.success(),
        "{command:?} failed with {}",
        output.status
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

fn wait_until_stopped(child: &mut Child, stop: &AtomicBool) -> Result<ExitStatus> {
    let mut interrupted_at = None;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        match interrupted_at {
            None if stop.load(Ordering::SeqCst) => {
                interrupt(child.id());
                interrupted_at = Some(Instant::now());
            }
            Some(at) if at.elapsed() > INTERRUPT_GRACE => child.kill()?,
            _ => {}
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn select(format: &str, stop: &AtomicBool) -> Result<Option<String>> {
    let mut slurp = Command::new("slurp")
        .args(["-d", "-b", DIM, "-f", format])
        .stdout(Stdio::piped())
        .spawn()
        .context("slurp")?;
    if !wait_until_stopped(&mut slurp, stop)?.success() || stop.load(Ordering::SeqCst) {
        return Ok(None);
    }
    let mut selection = String::new();
    slurp
        .stdout
        .take()
        .context("slurp stdout")?
        .read_to_string(&mut selection)?;
    Ok(Some(selection.trim().to_owned()))
}

fn niri(request: &str) -> Result<Value> {
    Ok(serde_json::from_str(&capture(
        Command::new("niri").args(["msg", "-j", request]),
    )?)?)
}

fn follow_target(selection: &str) -> Result<Follow> {
    let [x, y, w, h]: [f64; 4] = selection
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .ok()
        .context("unexpected slurp output")?;
    let outputs = niri("outputs")?;
    let output = outputs
        .as_object()
        .context("niri outputs")?
        .values()
        .find(|output| {
            let logical = &output["logical"];
            let left = logical["x"].as_f64().unwrap_or_default();
            let top = logical["y"].as_f64().unwrap_or_default();
            let right = left + logical["width"].as_f64().unwrap_or_default();
            let bottom = top + logical["height"].as_f64().unwrap_or_default();
            (left..right).contains(&x) && (top..bottom).contains(&y)
        })
        .context("selection is not on any output")?;
    let scale = output["logical"]["scale"]
        .as_f64()
        .context("output scale")?;
    let mode = &output["modes"][output["current_mode"].as_u64().context("output mode")? as usize];
    let width = mode["width"].as_i64().context("mode width")?;
    let height = mode["height"].as_i64().context("mode height")?;
    let even = |size: f64, limit: i64| (size as i64).min(limit) & !1;
    Ok(Follow {
        connector: output["name"].as_str().context("output name")?.to_owned(),
        width,
        height,
        crop_width: even(w * scale, width),
        crop_height: even(h * scale, height),
    })
}

fn track_cursor(
    tracker: cursor::Tracker,
    start: Instant,
    done: Arc<AtomicBool>,
) -> thread::JoinHandle<Result<Vec<(f64, i64, i64)>>> {
    thread::spawn(move || {
        let mut samples = Vec::new();
        while !done.load(Ordering::SeqCst) {
            if let Some((x, y)) = tracker.position()? {
                samples.push((start.elapsed().as_secs_f64(), x, y));
            }
            thread::sleep(POLL_INTERVAL);
        }
        Ok(samples)
    })
}

fn crop_commands(follow: &Follow, samples: &[(f64, i64, i64)]) -> String {
    let place = |centre: f64, crop: i64, size: i64| {
        ((centre - crop as f64 / 2.0) as i64).clamp(0, size - crop)
    };
    let Some(&(_, x0, y0)) = samples.first() else {
        return format!(
            "0 crop x {}, crop y {};\n",
            (follow.width - follow.crop_width) / 2,
            (follow.height - follow.crop_height) / 2
        );
    };
    let (mut sx, mut sy) = (x0 as f64, y0 as f64);
    let mut last = None;
    let mut commands = String::new();
    for (index, &(time, x, y)) in samples.iter().enumerate() {
        sx += (x as f64 - sx) * SMOOTHING;
        sy += (y as f64 - sy) * SMOOTHING;
        let position = (
            place(sx, follow.crop_width, follow.width),
            place(sy, follow.crop_height, follow.height),
        );
        if last != Some(position) {
            let time = if index == 0 { 0.0 } else { time };
            commands += &format!("{time:.3} crop x {}, crop y {};\n", position.0, position.1);
            last = Some(position);
        }
    }
    commands
}

fn crop(
    recording: &Path,
    output: &Path,
    follow: &Follow,
    samples: &[(f64, i64, i64)],
) -> Result<()> {
    let commands = output.with_extension("cmd");
    fs::write(&commands, crop_commands(follow, samples))?;
    let result = run(Command::new("ffmpeg")
        .args(["-loglevel", "error", "-i"])
        .arg(recording)
        .arg("-vf")
        .arg(format!(
            "sendcmd=f='{}',crop={}:{}:0:0",
            commands.display(),
            follow.crop_width,
            follow.crop_height
        ))
        .args([
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p",
        ])
        .arg(output));
    let _ = fs::remove_file(&commands);
    if result.is_ok() {
        fs::remove_file(recording)?;
    }
    result
}

fn copy(path: &Path) -> Result<()> {
    let mut wl_copy = Command::new("wl-copy")
        .args(["-t", "text/uri-list"])
        .stdin(Stdio::piped())
        .spawn()
        .context("wl-copy")?;
    writeln!(
        wl_copy.stdin.take().context("wl-copy stdin")?,
        "file://{}",
        path.display()
    )?;
    ensure!(wl_copy.wait()?.success(), "wl-copy failed");
    Ok(())
}

fn offer_conversions(dir: &Path, video: &Path) -> Result<()> {
    let action = notify(&[
        "-A",
        "gif=Copy as GIF",
        "-A",
        "webp=Copy as WebP",
        "-A",
        "folder=Show folder",
        "Screencast saved",
        "MP4 copied to clipboard",
    ])?;
    let converted = video.with_extension(&action);
    match action.as_str() {
        "gif" => {
            notify(&["-t", "0", "Encoding GIF"])?;
            run(Command::new("gifski")
                .args(["--quiet", "--fps", "15", "--width", "960", "-o"])
                .arg(&converted)
                .arg(video))?;
        }
        "webp" => {
            notify(&["-t", "0", "Encoding WebP"])?;
            run(Command::new("ffmpeg")
                .args(["-loglevel", "error", "-i"])
                .arg(video)
                .args(["-vf", "fps=15,scale='min(960,iw)':-2:flags=lanczos"])
                .args(["-c:v", "libwebp", "-quality", "75", "-loop", "0"])
                .arg(&converted))?;
        }
        "folder" => return run(Command::new("xdg-open").arg(dir)),
        _ => return Ok(()),
    }
    copy(&converted)?;
    notify(&[&format!("{} copied to clipboard", action.to_uppercase())])?;
    Ok(())
}

fn record() -> Result<()> {
    let mode = match env::args().nth(1).as_deref() {
        None | Some("region") => Mode::Region,
        Some("output") => Mode::Output,
        Some("follow") => Mode::Follow,
        Some(_) => bail!("usage: screencast [region|output|follow]"),
    };

    let pid_path = PathBuf::from(env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR")?)
        .join("screencast.pid");
    if let Some(pid) = read_pid(&pid_path).filter(|&pid| same_program(pid)) {
        interrupt(pid as u32);
        return Ok(());
    }
    fs::write(&pid_path, std::process::id().to_string())?;
    let pid_file = PidFile(pid_path);

    let stop = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(SIGINT, Arc::clone(&stop))?;

    let (target, follow) = match mode {
        Mode::Region => match select("%x,%y %wx%h", &stop)? {
            Some(geometry) => (vec!["-g".to_owned(), geometry], None),
            None => return Ok(()),
        },
        Mode::Output => {
            let name = niri("focused-output")?["name"]
                .as_str()
                .context("output name")?
                .to_owned();
            (vec!["-o".to_owned(), name], None)
        }
        Mode::Follow => match select("%x %y %w %h", &stop)? {
            Some(selection) => {
                let follow = follow_target(&selection)?;
                (
                    vec!["-o".to_owned(), follow.connector.clone()],
                    Some(follow),
                )
            }
            None => return Ok(()),
        },
    };
    let tracker = follow
        .as_ref()
        .map(|follow| cursor::Tracker::open(&follow.connector))
        .transpose()?;

    let home = env::var_os("HOME").context("HOME")?;
    let dir = env::var_os("XDG_VIDEOS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(&home).join("Videos"))
        .join("Screencasts");
    fs::create_dir_all(&dir)?;
    let video = dir.join(capture(Command::new("date").arg("+%Y-%m-%d_%H-%M-%S"))? + ".mp4");
    let recording = video.with_extension("mkv");

    let mut stop_button = show_stop_button(Arc::clone(&stop))?;
    let mut recorder = Command::new("wf-recorder")
        .args(&target)
        .args(["-x", "yuv420p", "-f"])
        .arg(&recording)
        .spawn()
        .context("wf-recorder")?;
    let done = Arc::new(AtomicBool::new(false));
    let cursor_thread =
        tracker.map(|tracker| track_cursor(tracker, Instant::now(), Arc::clone(&done)));
    wait_until_stopped(&mut recorder, &stop)?;
    done.store(true, Ordering::SeqCst);
    drop(pid_file);
    let _ = stop_button.kill();
    let _ = stop_button.wait();

    ensure!(
        fs::metadata(&recording).is_ok_and(|metadata| metadata.len() > 0),
        "wf-recorder produced no video"
    );
    match (&follow, cursor_thread) {
        (Some(follow), Some(cursor_thread)) => {
            notify(&["-t", "0", "Cropping screencast"])?;
            let samples = cursor_thread.join().expect("cursor thread panicked")?;
            crop(&recording, &video, follow, &samples)?;
        }
        _ => remux(&recording, &video)?,
    }

    copy(&video)?;
    offer_conversions(&dir, &video)
}

fn main() -> ExitCode {
    match record() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            let _ = notify(&["-u", "critical", "Screencast failed", &format!("{error:#}")]);
            ExitCode::FAILURE
        }
    }
}
