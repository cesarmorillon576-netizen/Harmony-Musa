fn main() {
    std::env::set_var("MUSA_SOLO", "1");
    musa_plugin::ventana::seguir_tamano("Harmony Musa");
    nih_plug::nih_export_standalone::<musa_plugin::Musa>();
}
