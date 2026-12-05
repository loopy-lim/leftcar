mod app;
mod cli;
mod discovery;
mod engine_bridge;
mod i18n;
mod input;
mod video;
fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1).peekable();
    let attached = args.next_if_eq("--attached").is_some();
    let args = args.collect::<Vec<_>>();
    if args == ["--help"] || args == ["-h"] {
        println!("{}", cli::USAGE);
        return Ok(());
    }
    let mut o = cli::Options::parse(args.into_iter())?;
    if let Some(p) = o.pair.take() {
        return engine_bridge::pair_cli(&o.dir, p, o.lang);
    }
    let native = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_app_id(if cfg!(target_os = "linux") {
                "leftcar-host-desktop"
            } else {
                "leftcar-viewer"
            })
            .with_title(o.lang.text("Leftcar · 화면 보기", "Leftcar · View screens"))
            .with_inner_size(o.size)
            .with_min_inner_size([640., 480.]),
        ..Default::default()
    };
    eframe::run_native(
        "leftcar-viewer",
        native,
        Box::new(move |cc| {
            if attached {
                let ctx = cc.egui_ctx.clone();
                std::thread::spawn(move || {
                    use std::io::Read;
                    let _ = std::io::stdin().read(&mut [0]);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            }
            Ok(Box::new(app::App::new(o, &cc.egui_ctx)))
        }),
    )
    .map_err(|e| e.to_string())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("leftcar-viewer: {e}");
        std::process::exit(1)
    }
}
