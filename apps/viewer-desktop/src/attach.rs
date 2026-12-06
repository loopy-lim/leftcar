use crate::i18n::Lang;
use egui::{Context, ViewportCommand, ViewportId};
use serde::Deserialize;
use std::{io::BufRead, sync::mpsc};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scale {
    #[default]
    Fit,
    Native,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct View {
    pub diagnostics: bool,
    pub scale: Scale,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub struct Snapshot {
    v: u32,
    pub lang: Lang,
    pub view: View,
}

fn snapshots(input: impl BufRead, mut apply: impl FnMut(Snapshot)) {
    for line in input.split(b'\n').map_while(Result::ok) {
        if let Ok(snapshot @ Snapshot { v: 1, .. }) = serde_json::from_slice(&line) {
            apply(snapshot);
        }
    }
}

pub fn listen(ctx: Context) -> mpsc::Receiver<Snapshot> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        snapshots(std::io::stdin().lock(), |s| {
            let _ = tx.send(s);
            ctx.request_repaint_of(ViewportId::ROOT);
        });
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
        // Obscured windows receive no frame events, so the close command may
        // never be painted: the process still has to end with the Host.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(5));
            crate::engine_bridge::shutdown_every_engine(std::time::Duration::from_secs(3));
            std::process::exit(0);
        });
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_snapshots_change_language_and_ignore_invalid_lines() {
        let input = br#"{"v":1,"lang":"ko","view":{"diagnostics":false,"scale":"fit"}}
{"v":1,"lang":"en","view":{"diagnostics":true,"scale":"huge"}}
unfinished
{"v":2,"lang":"ko","view":{"diagnostics":false,"scale":"fit"}}
{"v":1,"lang":"en","view":{"diagnostics":true,"scale":"native"},"extra":7}
{"v":1,"lang":"ko","view":{}}
"#;
        let mut applied = vec![];
        snapshots(input.as_slice(), |s| applied.push((s.lang, s.view)));
        assert_eq!(
            applied,
            [
                (Lang::Ko, View::default()),
                (
                    Lang::En,
                    View {
                        diagnostics: true,
                        scale: Scale::Native
                    }
                )
            ]
        );
    }
}
