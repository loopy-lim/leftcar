//! On-device decode harness (H07 device evidence).
//!
//! Usage: decode_harness <input.264>
//! Reads Annex-B H.264, decodes every AU via AMediaCodec (surfaceless),
//! prints DECODED <n> lines + final summary. Exit 0 on success.
//!
//! A tiny H.264 test pattern generator is built in: `decode_harness --gen`
//! writes a minimal SPS/PPS/IDR set that all Android AVC decoders accept.
//! Real streams come from the host encoder over adb push. On Linux LP64,
//! `--desktop-vaapi <file>` decodes through libva instead of OpenH264.

#[cfg(target_os = "android")]
use std::io::Read;
use std::io::Write;

#[cfg(target_os = "android")]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: decode_harness <input.264> | --multi <input.264> <count>");
        std::process::exit(2);
    }
    if args[1] == "--multi" {
        let count: usize = args.get(3).and_then(|c| c.parse().ok()).unwrap_or(4);
        multi_decode(&args[2], count);
        return;
    }
    if args[1] == "--gen" {
        let mut out = std::io::stdout();
        let _ = out.write_all(minimal_stream());
        return;
    }
    let mut data = Vec::new();
    if let Err(e) = std::fs::File::open(&args[1]).and_then(|mut f| f.read_to_end(&mut data)) {
        eprintln!("read error: {e}");
        std::process::exit(2);
    }
    run(&data);
}

#[cfg(not(target_os = "android"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--gen" => Ok(std::io::stdout().write_all(minimal_stream())?),
        [flag, path] if flag == "--desktop" => {
            let mut decoder = viewer_decoder::OpenH264Decoder::open()?;
            desktop_decode(&std::fs::read(path)?, false, |au, pts| decoder.decode(au, pts))
        }
        #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
        [flag, path] if flag == "--desktop-nvdec" => {
            let data = std::fs::read(path)?;
            let hevc = viewer_decoder::split_annexb(&data).iter().find_map(|n| match n.bytes {
                [0x40 | 0x42, 1..=7, ..] => Some(true),
                [header, ..] if header & 0x9f == 7 => Some(false),
                _ => None,
            }).ok_or("missing AVC SPS or HEVC VPS/SPS")?;
            let mut decoder = viewer_decoder::NvdecDecoder::open()?;
            let aus = desktop_aus(&data, hevc);
            let mut frames = 0;
            let mut elapsed = std::time::Duration::ZERO;
            for (i, au) in aus.iter().map(Some).chain(std::iter::once(None)).enumerate() {
                let start = std::time::Instant::now();
                let batch = match au {
                    Some(au) => decoder.decode(au, i as i64 * 1_000_000 / 60)?,
                    None => decoder.drain()?,
                };
                elapsed += start.elapsed();
                for f in batch {
                    frames += 1;
                    println!("DECODED {frames} {}x{} pts={}", f.width, f.height, f.pts_us);
                }
            }
            println!("SUMMARY frames={frames} decode_ms={:.3}", elapsed.as_secs_f64() * 1000.);
            if frames == 0 { return Err("no decoded frames".into()); }
            Ok(())
        }
        #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
        [flag, path] if flag == "--desktop-vaapi" => {
            let data = std::fs::read(path)?;
            let hevc = viewer_decoder::split_annexb(&data).iter().find_map(|n| match n.bytes {
                [0x40 | 0x42, 1..=7, ..] => Some(true),
                [header, ..] if header & 0x9f == 7 => Some(false),
                _ => None,
            }).ok_or("missing AVC SPS or HEVC VPS/SPS")?;
            let mut decoder = viewer_decoder::VaapiDecoder::open()?;
            desktop_decode(&data, hevc, |au, pts| decoder.decode(au, pts))
        }
        _ => Err("usage: decode_harness --desktop <input.264> | --desktop-nvdec <Annex-B file> | --desktop-vaapi <Annex-B file> (Linux LP64) | --gen".into()),
    }
}

#[cfg(not(target_os = "android"))]
fn desktop_decode(
    data: &[u8],
    hevc: bool,
    mut decode: impl FnMut(
        &[u8],
        i64,
    ) -> Result<
        Vec<viewer_decoder::DecodedFrame>,
        viewer_decoder::DesktopDecodeError,
    >,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::time::{Duration, Instant};
    let mut frames = 0;
    let mut elapsed = Duration::ZERO;
    for (i, au) in desktop_aus(data, hevc).iter().enumerate() {
        let start = Instant::now();
        let decoded = decode(au, i as i64 * 1_000_000 / 60)?;
        elapsed += start.elapsed();
        for f in decoded {
            frames += 1;
            println!("DECODED {frames} {}x{} pts={}", f.width, f.height, f.pts_us);
        }
    }
    println!(
        "SUMMARY frames={frames} decode_ms={:.3}",
        elapsed.as_secs_f64() * 1000.
    );
    if frames == 0 {
        return Err("no decoded frames".into());
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn desktop_aus(data: &[u8], hevc: bool) -> Vec<Vec<u8>> {
    let mut aus = Vec::new();
    let mut current = Vec::new();
    let mut has_slice = false;
    for nal in viewer_decoder::split_annexb(data) {
        let (slice, prefix, header_offset) = if hevc {
            let kind = (nal.bytes[0] >> 1) & 63;
            (kind < 32, matches!(kind, 32..=35 | 39), 2)
        } else {
            let kind = nal.bytes[0] & 31;
            (matches!(kind, 1 | 5), matches!(kind, 6..=9 | 14..=18), 1)
        };
        let first_slice = slice
            && nal
                .bytes
                .get(header_offset)
                .is_some_and(|header| header & 0x80 != 0);
        if has_slice && (first_slice || prefix) {
            aus.push(std::mem::take(&mut current));
            has_slice = false;
        }
        current.extend_from_slice(&[0, 0, 0, 1]);
        current.extend_from_slice(nal.bytes);
        has_slice |= slice;
    }
    if has_slice {
        aus.push(current);
    }
    aus
}

#[cfg(all(test, not(target_os = "android")))]
#[test]
fn frames_multislice_pictures_and_associates_prefixes_with_next_picture() {
    let stream = [
        &[
            0, 0, 0, 1, 0x67, 0x42, 0, 0, 0, 1, 0x65, 0x80, 0, 0, 0, 1, 0x65, 0x40,
        ][..],
        &[0, 0, 0, 1, 0x41, 0x80, 0, 0, 0, 1, 0x41, 0x20],
        &[
            0, 0, 0, 1, 0x09, 0xf0, 0, 0, 0, 1, 0x67, 0x42, 0, 0, 0, 1, 0x65, 0x80,
        ],
    ];
    assert_eq!(desktop_aus(&stream.concat(), false), stream);
}

#[cfg(all(test, not(target_os = "android")))]
#[test]
fn sei_before_each_idr_stays_with_its_picture_without_a_phantom_eof_frame() {
    let aud = [0, 0, 0, 1, 9, 0x10];
    let headers = [
        0, 0, 0, 1, 0x67, 0x64, 0x10, 0xa, 0xac, 0xb9, 0x2d, 0x80, 0x88, 0, 0, 3, 0, 8, 0, 0, 3, 1,
        0xe0, 0x20, 0, 0, 0, 1, 0x68, 0xee, 4, 0xcb, 0x22, 0xc0,
    ];
    let sei = [&[0, 0, 0, 1, 6, 5, 16][..], &[0x76; 16], &[0x80]].concat();
    let idr = [
        0, 0, 0, 1, 0x65, 0x88, 0x84, 0x3f, 0xfe, 0xf1, 0xdc, 0xf0, 0x29, 0x9a, 0xe5, 0xc6, 0x80,
        0xcf, 0xad, 0xbf,
    ];
    let picture = [aud.as_slice(), &headers, &sei, &idr].concat();
    let stream = [picture.as_slice(), &picture, &aud].concat();
    let aus = desktop_aus(&stream, false);
    assert_eq!(aus, [picture.clone(), picture]);
    let mut decoder = match viewer_decoder::OpenH264Decoder::open() {
        Ok(d) => d,
        Err(viewer_decoder::DesktopDecodeError::LibraryUnavailable(_))
            if std::env::var_os("LEFTCAR_OPENH264_PATH").is_none() =>
        {
            return
        }
        Err(e) => panic!("{e}"),
    };
    for (i, au) in aus.iter().enumerate() {
        let frames = decoder.decode(au, i as i64).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(
            (frames[0].pts_us, frames[0].width, frames[0].height),
            (i as i64, 32, 32)
        );
    }
}

/// Baseline SPS/PPS + one IDR slice for 64x64. Fields are valid baseline
/// (profile_idc=66, level 10); decoders tolerate QP-only slices.
fn minimal_stream() -> &'static [u8] {
    &[
        // SPS (nal 0x67): baseline, 64x64
        0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0x00, 0x0a, 0xf8, 0x41, 0xa2,
        // PPS (nal 0x68)
        0x00, 0x00, 0x00, 0x01, 0x68, 0xce, 0x38, 0x80, // IDR slice (nal 0x65), minimal
        0x00, 0x00, 0x00, 0x01, 0x65, 0x88, 0x84, 0x0a, 0x02, 0x80, 0x10, 0x1f, 0xc6, 0x18, 0x80,
        0x00, 0x03, 0x00, 0x80, 0x00, 0x1e, 0x07, 0x81, 0x74, 0x90, 0x24, 0x08, 0x48, 0x20, 0x91,
        0x04, 0x24, 0x08, 0x82, 0x04, 0x28, 0x82, 0x00, 0x00, 0x03, 0x00, 0x08, 0x00, 0x00, 0x03,
        0x00, 0x04, 0x1f, 0xc0, 0x00, 0x14, 0x1f, 0xe0, 0x00, 0x28, 0x3f, 0xc0, 0x00, 0x50, 0x7f,
        0x80, 0x00, 0xa0, 0xff, 0x00, 0x01, 0x41, 0xf0, 0x00, 0x02, 0x83, 0xe0, 0x00, 0x05, 0x07,
        0xc0, 0x00, 0x0a, 0x0f, 0x80, 0x00, 0x14, 0x1f, 0x00,
    ]
}

#[cfg(target_os = "android")]
fn run(data: &[u8]) {
    // Split into access units by IDR boundaries (simplified AU framing:
    // SPS+PPS+IDR = one AU; each non-IDR slice = one AU).
    let nals = viewer_decoder::split_annexb(data);
    if nals.is_empty() {
        eprintln!("NO_NALS");
        std::process::exit(1);
    }
    let mut config: (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
    let mut aus: Vec<Vec<u8>> = Vec::new();
    let mut current: Vec<u8> = Vec::new();
    let mut saw_idr = false;
    for nal in &nals {
        match viewer_decoder::nal_type(nal.bytes) {
            Some(viewer_decoder::NAL_SPS) => {
                let mut v = vec![0, 0, 0, 1];
                v.extend_from_slice(nal.bytes);
                config.0 = v;
            }
            Some(viewer_decoder::NAL_PPS) => {
                let mut v = vec![0, 0, 0, 1];
                v.extend_from_slice(nal.bytes);
                config.1 = v;
            }
            Some(viewer_decoder::NAL_IDR) => {
                if saw_idr && !current.is_empty() {
                    aus.push(std::mem::take(&mut current));
                }
                current.extend_from_slice(&[0, 0, 0, 1]);
                current.extend_from_slice(nal.bytes);
                saw_idr = true;
            }
            Some(viewer_decoder::NAL_NON_IDR) => {
                current.extend_from_slice(&[0, 0, 0, 1]);
                current.extend_from_slice(nal.bytes);
            }
            _ => {}
        }
    }
    if !current.is_empty() {
        aus.push(current);
    }
    if config.0.is_empty() || config.1.is_empty() || aus.is_empty() {
        eprintln!(
            "BAD_STREAM config_sps={} config_pps={} aus={}",
            !config.0.is_empty(),
            !config.1.is_empty(),
            aus.len()
        );
        std::process::exit(1);
    }
    println!("AUS {}", aus.len());

    // The harness owns the surfaceless codec and its configuration for all feeds on this thread.
    unsafe {
        let mut decoder =
            match viewer_decoder::AndroidDecoder::new_h264(&config.0, &config.1, 64, 64, 0, 60) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("DECODER_CREATE_FAIL {e}");
                    std::process::exit(1);
                }
            };
        let mut rendered = 0usize;
        for (i, au) in aus.iter().enumerate() {
            let pts = i as i64 * 33_333; // ~30fps timestamps
            match decoder.feed_au(au, pts, 500_000) {
                Ok(true) => rendered += 1,
                Ok(false) => {}
                Err(e) => {
                    eprintln!("FEED_FAIL au={i} {e}");
                    std::process::exit(1);
                }
            }
            // drain a few extra outputs
            for _ in 0..4 {
                if !decoder.pump_output(50_000).unwrap_or(false) {
                    break;
                }
                rendered += 1;
            }
            if i < 3 || i % 30 == 0 {
                println!("DECODED {i}");
            }
        }
        // final drain
        for _ in 0..aus.len() * 2 {
            if !decoder.pump_output(100_000).unwrap_or(false) {
                break;
            }
            rendered += 1;
        }
        println!(
            "SUMMARY frames_rendered={} of {} aus",
            decoder.frames_rendered,
            aus.len()
        );
        let _ = rendered;
        if decoder.frames_rendered > 0 {
            println!("OK");
        } else {
            println!("NO_FRAMES_RENDERED");
            std::process::exit(1);
        }
    }
}

/// F-03 device evidence: `count` concurrent hardware decoder instances decode
/// the same golden stream simultaneously (docs/02 F-03, docs/08 H08).
#[cfg(target_os = "android")]
fn multi_decode(path: &str, count: usize) {
    let mut data = Vec::new();
    if let Err(e) = std::fs::File::open(path).and_then(|mut f| f.read_to_end(&mut data)) {
        eprintln!("read error: {e}");
        std::process::exit(2);
    }
    let (config, aus) = match frame_stream(&data) {
        Some(v) => v,
        None => {
            eprintln!("BAD_STREAM");
            std::process::exit(1);
        }
    };
    // Each surfaceless codec has a distinct native handle, exclusively used on this thread.
    unsafe {
        let mut decoders = Vec::new();
        for i in 0..count {
            match viewer_decoder::AndroidDecoder::new_h264(&config.0, &config.1, 320, 240, 0, 60) {
                Ok(d) => {
                    println!("INSTANCE {i} CREATED");
                    decoders.push(d);
                }
                Err(e) => {
                    println!("INSTANCE {i} FAILED {e}");
                    std::process::exit(1);
                }
            }
        }
        // round-robin feed all instances concurrently
        for (round, au) in aus.iter().enumerate() {
            for d in decoders.iter_mut() {
                let pts = round as i64 * 33_333;
                let _ = d.feed_au(au, pts, 200_000);
            }
        }
        // drain all
        for d in decoders.iter_mut() {
            for _ in 0..aus.len() * 2 {
                if !d.pump_output(100_000).unwrap_or(false) {
                    break;
                }
            }
        }
        let sum: u64 = decoders.iter().map(|d| d.frames_rendered).sum();
        println!(
            "SUMMARY instances={} frames_rendered={} of {} aus",
            count,
            sum,
            aus.len() * count
        );
        for (i, d) in decoders.iter().enumerate() {
            println!("INSTANCE {i} frames={}", d.frames_rendered);
        }
        if sum >= aus.len() as u64 * count as u64 / 2 {
            println!("OK");
        } else {
            println!("TOO_FEW_FRAMES");
            std::process::exit(1);
        }
    }
}

/// Shared AU extraction used by both run() and multi_decode().
#[cfg(target_os = "android")]
type ConfigAndAus = ((Vec<u8>, Vec<u8>), Vec<Vec<u8>>);

#[cfg(target_os = "android")]
fn frame_stream(data: &[u8]) -> Option<ConfigAndAus> {
    let nals = viewer_decoder::split_annexb(data);
    if nals.is_empty() {
        return None;
    }
    let mut config = (Vec::new(), Vec::new());
    let mut aus: Vec<Vec<u8>> = Vec::new();
    let mut current: Vec<u8> = Vec::new();
    let mut saw_idr = false;
    for nal in &nals {
        match viewer_decoder::nal_type(nal.bytes) {
            Some(viewer_decoder::NAL_SPS) => {
                let mut v = vec![0, 0, 0, 1];
                v.extend_from_slice(nal.bytes);
                config.0 = v;
            }
            Some(viewer_decoder::NAL_PPS) => {
                let mut v = vec![0, 0, 0, 1];
                v.extend_from_slice(nal.bytes);
                config.1 = v;
            }
            Some(viewer_decoder::NAL_IDR) => {
                if saw_idr && !current.is_empty() {
                    aus.push(std::mem::take(&mut current));
                }
                current.extend_from_slice(&[0, 0, 0, 1]);
                current.extend_from_slice(nal.bytes);
                saw_idr = true;
            }
            Some(viewer_decoder::NAL_NON_IDR) => {
                current.extend_from_slice(&[0, 0, 0, 1]);
                current.extend_from_slice(nal.bytes);
            }
            _ => {}
        }
    }
    if !current.is_empty() {
        aus.push(current);
    }
    if config.0.is_empty() || config.1.is_empty() || aus.is_empty() {
        return None;
    }
    Some((config, aus))
}
