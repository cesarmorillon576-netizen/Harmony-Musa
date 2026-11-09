use std::time::{Duration, Instant};

use crate::generar::Paso;

pub fn formatear(d: Duration) -> String {
    let segundos = d.as_secs();
    format!("{}:{:02}", segundos / 60, segundos % 60)
}

fn nombre(paso: &Paso) -> &'static str {
    match paso {
        Paso::Pensando => "Pensando",
        Paso::DibujandoIcono => "Dibujando icono",
        Paso::Guardando => "Guardando",
        Paso::Hablando => "Hablando",
        Paso::Listo => "Listo",
        Paso::Error(_) => "Error",
    }
}

#[derive(Default)]
pub struct Cronometro {
    inicio: Option<Instant>,
    marcas: Vec<(Paso, Instant)>,
    fin: Option<Instant>,
}

impl Cronometro {
    pub fn iniciar(&mut self, ahora: Instant) {
        self.inicio = Some(ahora);
        self.marcas.clear();
        self.fin = None;
    }

    pub fn marcar(&mut self, paso: Paso, ahora: Instant) {
        if matches!(paso, Paso::Listo | Paso::Error(_)) {
            self.fin = Some(ahora);
        }
        self.marcas.push((paso, ahora));
    }

    pub fn total(&self, ahora: Instant) -> Option<Duration> {
        let inicio = self.inicio?;
        Some(self.fin.unwrap_or(ahora).saturating_duration_since(inicio))
    }

    pub fn resumen(&self) -> Option<String> {
        let fin = self.fin?;
        let mut partes = vec![format!("Total {}", formatear(self.total(fin)?))];
        for (i, (paso, desde)) in self.marcas.iter().enumerate() {
            if matches!(paso, Paso::Listo | Paso::Error(_)) {
                continue;
            }
            let hasta = self.marcas.get(i + 1).map_or(fin, |(_, t)| *t);
            partes.push(format!(
                "{} {}",
                nombre(paso),
                formatear(hasta.saturating_duration_since(*desde))
            ));
        }
        Some(partes.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatea_minutos_y_segundos() {
        assert_eq!(formatear(Duration::from_secs(0)), "0:00");
        assert_eq!(formatear(Duration::from_secs(9)), "0:09");
        assert_eq!(formatear(Duration::from_millis(272_600)), "4:32");
    }

    #[test]
    fn resume_cada_paso_y_el_total() {
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        let mut c = Cronometro::default();
        c.iniciar(t0);
        c.marcar(Paso::Pensando, s(0));
        c.marcar(Paso::DibujandoIcono, s(200));
        c.marcar(Paso::Guardando, s(235));
        c.marcar(Paso::Hablando, s(236));
        c.marcar(Paso::Listo, s(246));
        assert_eq!(c.total(s(999)), Some(Duration::from_secs(246)));
        assert_eq!(
            c.resumen().unwrap(),
            "Total 4:06 · Pensando 3:20 · Dibujando icono 0:35 · Guardando 0:01 · Hablando 0:10"
        );
    }

    #[test]
    fn en_curso_cuenta_hasta_ahora() {
        let t0 = Instant::now();
        let mut c = Cronometro::default();
        c.iniciar(t0);
        c.marcar(Paso::Pensando, t0);
        assert_eq!(
            c.total(t0 + Duration::from_secs(42)),
            Some(Duration::from_secs(42))
        );
        assert!(c.resumen().is_none());
    }

    #[test]
    fn error_cierra_el_cronometro() {
        let t0 = Instant::now();
        let mut c = Cronometro::default();
        c.iniciar(t0);
        c.marcar(Paso::Pensando, t0);
        c.marcar(Paso::Error("x".into()), t0 + Duration::from_secs(5));
        assert_eq!(
            c.total(t0 + Duration::from_secs(100)),
            Some(Duration::from_secs(5))
        );
    }

    #[test]
    fn sin_iniciar_no_hay_total() {
        assert_eq!(Cronometro::default().total(Instant::now()), None);
    }
}
