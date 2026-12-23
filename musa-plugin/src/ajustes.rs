use musa_catalogo::ParamSpec;
pub use musa_catalogo::{formatear_valor as formato, opciones};

fn paso(spec: &ParamSpec) -> f32 {
    if spec.clave.ends_with("_ms") && spec.max <= 100.0 {
        0.5
    } else if spec.discreto || spec.clave.ends_with("_ms") || spec.clave.starts_with("intervalo") {
        1.0
    } else if spec.clave.ends_with("_db") {
        0.5
    } else if spec.clave == "ratio" {
        0.1
    } else {
        0.01
    }
}

pub fn incremento_rueda(spec: &ParamSpec) -> f32 {
    paso(spec).max((spec.max - spec.min) / 100.0)
}

pub fn redondear(spec: &ParamSpec, valor: f32) -> f32 {
    let paso = paso(spec);
    ((valor / paso).round() * paso).clamp(spec.min, spec.max)
}

pub fn desde_posicion(spec: &ParamSpec, t: f32) -> f32 {
    if t <= 0.0 {
        return spec.min;
    }
    if t >= 1.0 {
        return spec.max;
    }
    redondear(spec, spec.min + t * (spec.max - spec.min))
}

pub fn posicion(spec: &ParamSpec, valor: f32) -> f32 {
    ((valor - spec.min) / (spec.max - spec.min)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use musa_catalogo::{catalogo, spec, PedalId};

    use super::*;

    fn param(id: PedalId, clave: &str) -> &'static ParamSpec {
        spec(id).params.iter().find(|p| p.clave == clave).unwrap()
    }

    #[test]
    fn todo_discreto_tiene_una_etiqueta_por_valor() {
        for pedal in catalogo() {
            for p in pedal.params.iter().filter(|p| p.discreto) {
                let total = (p.max - p.min).round() as usize + 1;
                assert_eq!(opciones(pedal.id, p.clave).len(), total, "{}", p.clave);
            }
        }
    }

    #[test]
    fn la_barra_recorre_todo_el_rango() {
        for pedal in catalogo() {
            for p in pedal.params.iter().filter(|p| !p.discreto) {
                assert_eq!(desde_posicion(p, 0.0), p.min, "{}", p.clave);
                assert!((desde_posicion(p, 1.0) - p.max).abs() < 1e-3, "{}", p.clave);
                assert!((posicion(p, desde_posicion(p, 0.5)) - 0.5).abs() < 0.05);
            }
        }
    }

    #[test]
    fn formatos_legibles() {
        assert_eq!(formato(param(PedalId::Delay, "tiempo_ms"), 480.4), "480 ms");
        assert_eq!(formato(param(PedalId::Reverb, "mezcla"), 0.35), "35 %");
        assert_eq!(formato(param(PedalId::Eq, "graves_db"), 3.0), "+3.0 dB");
        assert_eq!(formato(param(PedalId::Overdrive, "modo"), 5.0), "Metal");
        assert_eq!(formato(param(PedalId::Reverb, "tipo"), 3.0), "Shimmer");
        assert_eq!(formato(param(PedalId::Delay, "ping_pong"), 1.0), "Sí");
        assert_eq!(formato(param(PedalId::Octavador, "tipo"), 1.0), "Poli");
        assert_eq!(formato(param(PedalId::Octavador, "intervalo_1"), -12.0), "-12 octava");
    }
}
