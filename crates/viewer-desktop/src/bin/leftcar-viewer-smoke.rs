use std::{
    collections::HashMap,
    env,
    error::Error,
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
    sync::mpsc::RecvTimeoutError,
    time::{Duration, Instant},
};
use viewer_desktop::*;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
fn run() -> Result<()> {
    let mut a = env::args().skip(1);
    let mode = a.next().ok_or("expected pair, catalog, stream or stop")?;
    let allowed: &[&str] = match mode.as_str() {
        "pair" => &["--host", "--port", "--code"],
        "catalog" | "stop" => &[],
        "stream" => &["--source", "--seconds", "--dump-264"],
        _ => return Err("unknown command".into()),
    };
    let mut args = HashMap::new();
    let mut decode = false;
    while let Some(k) = a.next() {
        if k == "--decode" && mode == "stream" && !decode {
            decode = true;
            continue;
        }
        if k != "--state-dir" && !allowed.contains(&k.as_str()) {
            return Err(format!("unexpected option: {k}").into());
        }
        let v = a.next().ok_or("missing option value")?;
        if args.insert(k, v).is_some() {
            return Err("duplicate option".into());
        }
    }
    let dir = args
        .remove("--state-dir")
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("XDG_STATE_HOME")
                .map(PathBuf::from)
                .map(|p| p.join("leftcar-viewer"))
        })
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .map(|p| p.join(".local/state/leftcar-viewer"))
        })
        .ok_or("supply --state-dir")?;
    let ports = EnginePorts::open(dir)?;
    let target = if mode == "pair" {
        HostTarget {
            host: args.remove("--host").ok_or("missing --host")?,
            port: args
                .get("--port")
                .map(|s| s.parse())
                .transpose()?
                .unwrap_or(7777),
        }
    } else {
        ports.last_target()?.ok_or("pair with a host first")?
    };
    let seconds = args
        .get("--seconds")
        .map(|s| s.parse::<u32>())
        .transpose()?
        .unwrap_or(10);
    let source = if mode == "stream" {
        Some(
            args.get("--source")
                .ok_or("missing --source")?
                .parse::<u32>()?,
        )
    } else {
        None
    };
    let mut dump = args
        .remove("--dump-264")
        .map(|path| {
            let mut options = File::options();
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            options.write(true).create_new(true).open(path)
        })
        .transpose()?
        .map(BufWriter::new);
    let decoder: Option<Box<dyn FrameDecoder>> = if decode {
        #[cfg(not(target_os = "android"))]
        {
            Some(Box::new(viewer_decoder::OpenH264Decoder::open()?))
        }
        #[cfg(target_os = "android")]
        {
            return Err("OpenH264 desktop decoder unavailable".into());
        }
    } else {
        None
    };
    let h = DesktopViewer::start(EngineOptions { target, decoder }, ports);
    if mode == "pair" {
        h.send(ViewerCommand::PairByCode {
            code: args.remove("--code").ok_or("missing --code")?,
            device_name: "Leftcar desktop smoke".into(),
        })?;
    } else {
        h.send(ViewerCommand::Connect)?;
    }
    let mut deadline = None;
    let mut stats = StreamStats::default();
    let mut decoded = 0u64;
    let mut stopping = false;
    let mut done = false;
    let mut stream_error = None;
    while !done {
        if deadline.is_some_and(|t| Instant::now() >= t) {
            h.send(ViewerCommand::StopStream)?;
            deadline = None;
            stopping = true;
        }
        let timeout = deadline.map_or(Duration::from_secs(35), |t: Instant| {
            t.saturating_duration_since(Instant::now())
        });
        let event = match h.events.recv_timeout(timeout) {
            Ok(v) => v,
            Err(RecvTimeoutError::Timeout) if deadline.is_some() => continue,
            Err(e) => return Err(e.into()),
        };
        match event {
            ViewerEvent::Error(e) => return Err(e.into()),
            ViewerEvent::Pairing(PairingState::Paired(t)) => {
                println!("paired {}:{}", t.host, t.port);
                done = true;
            }
            ViewerEvent::Catalog(c) => {
                println!("displays={}", c.displays.len());
                for d in &c.displays {
                    println!("display {}: {} {}x{}", d.index, d.name, d.width, d.height);
                }
                match mode.as_str() {
                    "catalog" => done = true,
                    "stop" => h.send(ViewerCommand::StopStream)?,
                    "stream" => h.send(ViewerCommand::StartStream {
                        source: SourceSelector::Index(source.unwrap()),
                        width: 1280,
                        height: 720,
                        fps: 30,
                    })?,
                    _ => {}
                }
            }
            ViewerEvent::StreamStarted {
                session,
                width,
                height,
                fps,
            } => {
                println!("session={session} {width}x{height}@{fps}");
                deadline = Some(Instant::now() + Duration::from_secs(seconds.into()));
            }
            ViewerEvent::DecoderConfig(c) => {
                if let Some(sps) = &c.sps {
                    if let Some((w, h)) = viewer_decoder::parse_sps_dimensions(sps) {
                        println!("SPS={w}x{h}");
                    }
                }
                if let Some(file) = &mut dump {
                    for nal in [c.vps, c.sps, c.pps].into_iter().flatten() {
                        if !nal.starts_with(&[0, 0, 1]) && !nal.starts_with(&[0, 0, 0, 1]) {
                            file.write_all(&[0, 0, 0, 1])?;
                        }
                        file.write_all(&nal)?;
                    }
                }
            }
            ViewerEvent::AccessUnit(au) => {
                if let Some(file) = &mut dump {
                    file.write_all(&au.data)?;
                }
            }
            ViewerEvent::Stats(s) => stats = s,
            ViewerEvent::Frame(_) => decoded += 1,
            ViewerEvent::Terminated { reason } => {
                if mode == "stream" {
                    println!("datagrams={} complete_aus={} keyframes={} max_gap_ms={:.2} avg_gap_ms={:.2} feedback_sent={} naks_sent={} rtt_ms={}",stats.datagrams,stats.access_units,stats.keyframes,stats.max_gap_ms,stats.avg_gap_ms,stats.feedback_sent,stats.naks_sent,stats.rtt_ms.map_or("unknown".into(),|r|r.to_string()));
                    if decode {
                        println!("decoded_frames={decoded}");
                    }
                    if !stopping
                        || reason != "stopped"
                        || stats.access_units == 0
                        || (decode && decoded == 0)
                        || (dump.is_some() && stats.au_event_drops != 0)
                    {
                        stream_error = Some(format!("stream did not complete: {reason}"));
                    }
                }
                println!("termination={reason}");
                done = true;
            }
            _ => {}
        }
    }
    h.send(ViewerCommand::Shutdown)?;
    while let Ok(e) = h.events.recv() {
        if let ViewerEvent::Error(e) = e {
            return Err(e.into());
        }
    }
    if let Some(file) = &mut dump {
        file.flush()?;
    }
    if let Some(error) = stream_error {
        return Err(error.into());
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("leftcar-viewer-smoke: {e}");
        std::process::exit(1);
    }
}
