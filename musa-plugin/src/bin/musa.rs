fn main() {
    std::env::set_var("MUSA_SOLO", "1");
    nih_plug::nih_export_standalone::<musa_plugin::Musa>();
}
