mod config;
mod cronometro;
mod generar;
mod prompt;
mod ui;

fn main() -> eframe::Result {
    let (cfg, aviso_config) = config::AppConfig::cargar();
    let opciones = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Harmony Musa")
            .with_app_id("harmony-musa")
            .with_inner_size([980.0, 760.0])
            .with_min_inner_size([760.0, 580.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Harmony Musa",
        opciones,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(ui::visuales());
            Ok(Box::new(ui::App::nueva(cfg, aviso_config)))
        }),
    )
}
