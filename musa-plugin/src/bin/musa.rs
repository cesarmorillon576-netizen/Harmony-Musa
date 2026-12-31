#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    std::env::set_var("MUSA_SOLO", "1");
    musa_plugin::ventana::seguir_tamano("Harmony Musa");
    nih_plug::wrapper::standalone::nih_export_standalone_with_args::<musa_plugin::Musa, _>(musa_plugin::ventana::argumentos());
}
