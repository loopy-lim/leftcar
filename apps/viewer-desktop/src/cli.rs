use crate::i18n::Lang;
use std::{collections::BTreeMap, path::PathBuf};
pub const USAGE: &str = "leftcar-viewer [--state-dir DIR] [--open INDEX] [--size WxH] [--lang ko|en]\nleftcar-viewer pair --host HOST [--port PORT] --code NNNNNN [--device-name NAME] [--computer-name NAME] [--state-dir DIR]";
#[derive(Debug)]
pub struct Pair {
    pub host: String,
    pub port: u16,
    pub code: String,
    pub name: String,
    pub computer_name: Option<String>,
}
#[derive(Debug)]
pub struct Options {
    pub dir: PathBuf,
    pub lang: Lang,
    pub size: [f32; 2],
    pub open: Option<u32>,
    pub pair: Option<Pair>,
}
pub fn code_ok(s: &str) -> bool {
    s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit())
}
pub fn port(s: &str) -> Result<u16, String> {
    s.parse::<u16>()
        .ok()
        .filter(|n| *n != 0)
        .ok_or_else(|| "invalid port".into())
}
impl Options {
    pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut kv = BTreeMap::new();
        let mut pairing = false;
        while let Some(key) = args.next() {
            if key == "pair" && !pairing {
                pairing = true;
                continue;
            }
            if !key.starts_with("--") {
                return Err(format!("unexpected argument: {key}"));
            }
            let value = args
                .next()
                .filter(|v| !v.starts_with("--") && !v.trim().is_empty())
                .ok_or_else(|| format!("missing value for {key}"))?;
            if kv.insert(key, value).is_some() {
                return Err("duplicate option".into());
            }
        }
        let dir = kv
            .remove("--state-dir")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("XDG_DATA_HOME")
                    .map(PathBuf::from)
                    .or_else(|| {
                        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
                    })
                    .map(|p| p.join("leftcar-viewer"))
            })
            .ok_or("supply --state-dir")?;
        let lang = match kv.remove("--lang").as_deref() {
            None => Lang::system(),
            Some("ko") => Lang::Ko,
            Some("en") => Lang::En,
            _ => return Err("expected --lang ko|en".into()),
        };
        let mut size = [1280., 760.];
        let mut open = None;
        let mut pair = None;
        if pairing {
            let code = kv
                .remove("--code")
                .filter(|s| code_ok(s))
                .ok_or("expected six-digit --code")?;
            pair = Some(Pair {
                host: kv.remove("--host").ok_or("missing --host")?,
                port: port(kv.remove("--port").as_deref().unwrap_or("7777"))?,
                code,
                computer_name: kv.remove("--computer-name"),
                name: kv
                    .remove("--device-name")
                    .unwrap_or_else(|| "Leftcar desktop".into()),
            });
        } else {
            open = kv
                .remove("--open")
                .map(|v| v.parse().map_err(|_| "invalid display index"))
                .transpose()?;
            if let Some(s) = kv.remove("--size") {
                let (w, h) = s.split_once('x').ok_or("expected WxH")?;
                size = [
                    w.parse::<u16>().map_err(|_| "invalid width")? as f32,
                    h.parse::<u16>().map_err(|_| "invalid height")? as f32,
                ];
                if size[0] < 640. || size[1] < 480. {
                    return Err("minimum size is 640x480".into());
                }
            }
        }
        if let Some(k) = kv.keys().next() {
            return Err(format!("unexpected option: {k}"));
        }
        Ok(Self {
            dir,
            lang,
            size,
            open,
            pair,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn parse(s: &str) -> Result<Options, String> {
        Options::parse(s.split_whitespace().map(str::to_owned))
    }
    #[test]
    fn gui_options() {
        let o = parse("--size 640x480 --lang en --open 0 --state-dir /tmp/test").unwrap();
        assert_eq!(o.open, Some(0));
        assert_eq!(o.size, [640., 480.]);
        assert_eq!(o.lang, Lang::En);
        assert!(parse("--size NaNx480").is_err());
        assert!(parse("--open 2 --open 1").is_err())
    }
    #[test]
    fn pair_options() {
        let p = parse("--state-dir /tmp/test pair --code 001234 --host box --device-name test")
            .unwrap()
            .pair
            .unwrap();
        assert_eq!(p.port, 7777);
        assert_eq!(p.code, "001234");
        assert!(parse("pair --code ab1234 --host box").is_err());
        assert!(parse("--port 7777").is_err())
    }
}
