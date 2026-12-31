use std::collections::BTreeMap;
use std::f32::consts::TAU;

use super::biquad::{Biquad, Forma};
use super::{db_a_ganancia, valor, Pedal, Rampa};

const BOCINA_MINIMA_HZ: f32 = 3_000.0;
const BOCINA_MAXIMA_HZ: f32 = 12_300.0;
const Q_BOCINA: f32 = std::f32::consts::FRAC_1_SQRT_2;
const ASIMETRIA: f32 = 0.12;
const NIVEL_SALIDA: f32 = 0.35;
const LIMITE_DURO: f64 = 0.8;
const SOBREMUESTREO: usize = 4;
const BANDA_UTIL: f32 = 0.31;
const BLOQUE_FILTROS: usize = 8;
const PASO_FILTROS: [f32; 3] = [0.006, 0.125, 0.125];
const Q_ANTIALIAS: [f32; 3] = [0.52, 0.71, 1.93];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Caracter {
    Boost,
    Overdrive,
    Crunch,
    Distorsion,
    Fuzz,
    Metal,
}

impl Caracter {
    fn desde(valor: f32) -> Self {
        match valor.round() as i32 {
            i32::MIN..=0 => Caracter::Boost,
            1 => Caracter::Overdrive,
            2 => Caracter::Crunch,
            3 => Caracter::Distorsion,
            4 => Caracter::Fuzz,
            _ => Caracter::Metal,
        }
    }

    fn ganancia_interna_db(self) -> f32 {
        match self {
            Caracter::Boost => 0.0,
            Caracter::Overdrive => 12.0,
            Caracter::Crunch => 8.0,
            Caracter::Distorsion => 18.0,
            Caracter::Fuzz => 28.0,
            Caracter::Metal => 24.0,
        }
    }

    fn corte_previo_hz(self) -> f32 {
        match self {
            Caracter::Boost => 40.0,
            Caracter::Overdrive => 90.0,
            Caracter::Crunch => 70.0,
            Caracter::Distorsion => 120.0,
            Caracter::Fuzz => 30.0,
            Caracter::Metal => 160.0,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct TanhSuave {
    previo: f64,
    integral: Option<f64>,
}

fn integral_tanh(x: f64) -> f64 {
    let magnitud = x.abs();
    magnitud + (-2.0 * magnitud).exp().ln_1p() - std::f64::consts::LN_2
}

impl TanhSuave {
    fn procesar(&mut self, x: f32) -> f32 {
        let x = f64::from(x);
        let anterior = self.previo;
        self.previo = x;
        let diferencia = x - anterior;
        let integral = self.integral.take();
        let salida = if diferencia.abs() < 1e-5 {
            (0.5 * (x + anterior)).tanh()
        } else {
            let actual = integral_tanh(x);
            self.integral = Some(actual);
            (actual - integral.unwrap_or_else(|| integral_tanh(anterior))) / diferencia
        };
        salida as f32
    }
}

#[derive(Default, Clone, Copy)]
struct RecorteDuro {
    previo: f64,
}

fn integral_recorte(x: f64) -> f64 {
    let magnitud = x.abs();
    if magnitud <= LIMITE_DURO {
        0.5 * x * x
    } else {
        LIMITE_DURO * (magnitud - 0.5 * LIMITE_DURO)
    }
}

impl RecorteDuro {
    fn procesar(&mut self, x: f32) -> f32 {
        let x = f64::from(x);
        let anterior = self.previo;
        self.previo = x;
        let diferencia = x - anterior;
        let salida = if diferencia.abs() < 1e-5 {
            (0.5 * (x + anterior)).clamp(-LIMITE_DURO, LIMITE_DURO)
        } else {
            (integral_recorte(x) - integral_recorte(anterior)) / diferencia
        };
        salida as f32
    }
}

#[derive(Default, Clone, Copy)]
struct PasaAltos {
    salida: f32,
    previo: f32,
}

impl PasaAltos {
    fn procesar(&mut self, x: f32, coef: f32) -> f32 {
        self.salida = coef * (self.salida + x - self.previo);
        self.previo = x;
        self.salida
    }
}

fn coef_pasa_altos(hz: f32, fs: f32) -> f32 {
    1.0 / (1.0 + TAU * hz / fs)
}

pub struct Overdrive {
    fs: f32,
    ganancia: Rampa,
    mezcla: Rampa,
    tono: f32,
    graves_db: f32,
    medios_db: f32,
    puestos: [f32; 3],
    nivel: Rampa,
    graves: [Biquad; 2],
    medios: [Biquad; 2],
    caracter: Caracter,
    pedido: Caracter,
    presencia: Rampa,
    ganancia_db: f32,
    empuje: f32,
    previo: [PasaAltos; 2],
    posterior: [PasaAltos; 2],
    sin_dc: [PasaAltos; 2],
    coef_sin_dc: f32,
    coef_previo: f32,
    coef_posterior: f32,
    empuje_medios: [Biquad; 2],
    recorte_medios: [Biquad; 2],
    bocina: [[Biquad; 2]; 2],
    subida: [[Biquad; 3]; 2],
    bajada: [[Biquad; 3]; 2],
    etapas: [[TanhSuave; 3]; 2],
    recorte: [RecorteDuro; 2],
    gemelos: bool,
    turno: usize,
}

impl Default for Overdrive {
    fn default() -> Self {
        Self {
            fs: 48_000.0,
            ganancia: Rampa::nueva(40.0),
            mezcla: Rampa::nueva(30.0),
            tono: 0.5,
            graves_db: 0.0,
            medios_db: 0.0,
            puestos: [0.5, 0.0, 0.0],
            nivel: Rampa::nueva(30.0),
            graves: [Biquad::default(); 2],
            medios: [Biquad::default(); 2],
            caracter: Caracter::Overdrive,
            pedido: Caracter::Overdrive,
            presencia: Rampa::nueva(8.0),
            ganancia_db: 18.0,
            empuje: 0.0,
            previo: [PasaAltos::default(); 2],
            posterior: [PasaAltos::default(); 2],
            sin_dc: [PasaAltos::default(); 2],
            coef_sin_dc: 0.0,
            coef_previo: 0.0,
            coef_posterior: 0.0,
            empuje_medios: [Biquad::default(); 2],
            recorte_medios: [Biquad::default(); 2],
            bocina: [[Biquad::default(); 2]; 2],
            subida: [[Biquad::default(); 3]; 2],
            bajada: [[Biquad::default(); 3]; 2],
            etapas: [[TanhSuave::default(); 3]; 2],
            recorte: [RecorteDuro::default(); 2],
            gemelos: true,
            turno: 0,
        }
    }
}

impl Overdrive {
    fn fs_interna(&self) -> f32 {
        self.fs * SOBREMUESTREO as f32
    }

    fn pedidos(&self) -> [f32; 3] {
        [self.tono, self.graves_db, self.medios_db]
    }

    fn afinar(&mut self, puestos: [f32; 3]) {
        self.puestos = puestos;
        let [tono, graves_db, medios_db] = puestos;
        let fs = self.fs_interna();
        let corte = BOCINA_MINIMA_HZ * (BOCINA_MAXIMA_HZ / BOCINA_MINIMA_HZ).powf(tono);
        let corte = corte.min(self.fs * 0.45);
        for canal in &mut self.bocina {
            for filtro in canal.iter_mut() {
                filtro.configurar(Forma::PasaBajos(Q_BOCINA), corte, fs, 0.0);
            }
        }
        for filtro in &mut self.graves {
            filtro.configurar(Forma::EstanteBajo, 120.0, self.fs, graves_db);
        }
        for filtro in &mut self.medios {
            filtro.configurar(Forma::Campana(0.8), 800.0, self.fs, medios_db);
        }
    }

    fn mover_filtros(&mut self) {
        let pedidos = self.pedidos();
        if pedidos != self.puestos {
            self.afinar(std::array::from_fn(|i| {
                self.puestos[i] + (pedidos[i] - self.puestos[i]).clamp(-PASO_FILTROS[i], PASO_FILTROS[i])
            }));
        }
    }

    fn configurar(&mut self) {
        self.afinar(self.pedidos());
        let fs = self.fs_interna();
        for filtro in &mut self.empuje_medios {
            filtro.configurar(Forma::Campana(0.8), 900.0, fs, 9.0);
        }
        for filtro in &mut self.recorte_medios {
            filtro.configurar(Forma::Campana(0.7), 650.0, fs, -7.0);
        }
        let banda = self.fs * BANDA_UTIL;
        for canal in self.subida.iter_mut().chain(self.bajada.iter_mut()) {
            for (filtro, q) in canal.iter_mut().zip(Q_ANTIALIAS) {
                filtro.configurar(Forma::PasaBajos(q), banda, fs, 0.0);
            }
        }
        self.coef_previo = coef_pasa_altos(self.caracter.corte_previo_hz(), fs);
        self.coef_posterior = coef_pasa_altos(120.0, fs);
        self.coef_sin_dc = coef_pasa_altos(15.0, fs);
    }

    fn saturar_sobremuestreado(&mut self, canal: usize, x: f32, ganancia: f32) -> f32 {
        let mut salida = 0.0;
        for k in 0..SOBREMUESTREO {
            let entrada = if k == 0 {
                x * SOBREMUESTREO as f32
            } else {
                0.0
            };
            let subida = self.subida[canal]
                .iter_mut()
                .fold(entrada, |s, f| f.procesar(s));
            let saturado = self.saturar(canal, subida, ganancia);
            salida = self.bajada[canal]
                .iter_mut()
                .fold(saturado, |s, f| f.procesar(s));
        }
        salida
    }

    fn saturar(&mut self, canal: usize, x: f32, ganancia: f32) -> f32 {
        let desplazamiento = ASIMETRIA.tanh();
        let filtrado = self.previo[canal].procesar(x, self.coef_previo);
        let [e1, e2, e3] = &mut self.etapas[canal];
        match self.caracter {
            Caracter::Boost => e1.procesar(ganancia * filtrado),
            Caracter::Overdrive => {
                let primera = e1.procesar(ganancia * filtrado + ASIMETRIA) - desplazamiento;
                let segunda = e2.procesar(1.5 * primera);
                let centrado = self.sin_dc[canal].procesar(segunda, self.coef_sin_dc);
                self.bocina[canal]
                    .iter_mut()
                    .fold(centrado * NIVEL_SALIDA, |s, f| f.procesar(s))
            }
            Caracter::Crunch => {
                let sesgo = 0.6f32;
                let primera = e1.procesar(ganancia * filtrado + sesgo) - sesgo.tanh();
                let segunda = e2.procesar(0.8 * primera);
                let centrado = self.sin_dc[canal].procesar(segunda, self.coef_sin_dc);
                self.bocina[canal]
                    .iter_mut()
                    .fold(centrado * NIVEL_SALIDA, |s, f| f.procesar(s))
            }
            Caracter::Distorsion => {
                let primera = e1.procesar(ganancia * filtrado);
                let dura = self.recorte[canal].procesar(3.0 * primera);
                let segunda = e2.procesar(2.0 * dura);
                let empujado = self.empuje_medios[canal].procesar(segunda);
                self.bocina[canal]
                    .iter_mut()
                    .fold(empujado * NIVEL_SALIDA * 0.6, |s, f| f.procesar(s))
            }
            Caracter::Fuzz => {
                let sesgo = 0.3f32;
                let primera = e1.procesar(ganancia * filtrado + sesgo) - sesgo.tanh();
                let segunda = e2.procesar(6.0 * primera);
                let tercera = e3.procesar(6.0 * segunda);
                let centrado = self.sin_dc[canal].procesar(tercera, self.coef_sin_dc);
                let hueco = self.recorte_medios[canal].procesar(centrado);
                self.bocina[canal]
                    .iter_mut()
                    .fold(hueco * NIVEL_SALIDA * 0.8, |s, f| f.procesar(s))
            }
            Caracter::Metal => {
                let empujado = self.empuje_medios[canal].procesar(filtrado);
                let primera = e1.procesar(ganancia * empujado + ASIMETRIA) - desplazamiento;
                let segunda = e2.procesar(3.0 * primera);
                let tercera = e3.procesar(2.0 * segunda);
                let apretado = self.posterior[canal].procesar(tercera, self.coef_posterior);
                let esculpido = self.recorte_medios[canal].procesar(apretado);
                self.bocina[canal]
                    .iter_mut()
                    .fold(esculpido * NIVEL_SALIDA, |s, f| f.procesar(s))
            }
        }
    }
}

impl Overdrive {
    fn limpiar(&mut self) {
        self.previo = [PasaAltos::default(); 2];
        self.posterior = [PasaAltos::default(); 2];
        self.sin_dc = [PasaAltos::default(); 2];
        self.etapas = [[TanhSuave::default(); 3]; 2];
        self.gemelos = true;
        self.recorte = [RecorteDuro::default(); 2];
        for filtro in self
            .empuje_medios
            .iter_mut()
            .chain(&mut self.recorte_medios)
            .chain(&mut self.graves)
            .chain(&mut self.medios)
            .chain(self.bocina.iter_mut().flatten())
            .chain(self.subida.iter_mut().flatten())
            .chain(self.bajada.iter_mut().flatten())
        {
            filtro.reiniciar();
        }
    }

    fn igualar_canales(&mut self) {
        self.previo[1] = self.previo[0];
        self.posterior[1] = self.posterior[0];
        self.sin_dc[1] = self.sin_dc[0];
        self.empuje_medios[1] = self.empuje_medios[0];
        self.recorte_medios[1] = self.recorte_medios[0];
        self.graves[1] = self.graves[0];
        self.medios[1] = self.medios[0];
        self.bocina[1] = self.bocina[0];
        self.subida[1] = self.subida[0];
        self.bajada[1] = self.bajada[0];
        self.etapas[1] = self.etapas[0];
        self.recorte[1] = self.recorte[0];
    }

    fn ganancia_total(&self) -> f32 {
        db_a_ganancia(self.ganancia_db + self.caracter.ganancia_interna_db())
    }

    fn adoptar_pedido(&mut self) {
        self.caracter = self.pedido;
        self.limpiar();
        self.configurar();
        self.ganancia.fijar(self.ganancia_total());
    }
}

impl Pedal for Overdrive {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        self.ganancia.preparar(frecuencia);
        self.mezcla.preparar(frecuencia);
        self.nivel.preparar(frecuencia);
        self.presencia.preparar(frecuencia);
        self.presencia.fijar(1.0);
        self.configurar();
    }

    fn reiniciar(&mut self) {
        self.adoptar_pedido();
        self.presencia.fijar(1.0);
        self.mezcla.saltar();
        self.nivel.saltar();
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.pedido = Caracter::desde(valor(valores, "modo", 1.0));
        self.presencia
            .objetivo(if self.pedido == self.caracter { 1.0 } else { 0.0 });
        self.ganancia_db = valor(valores, "ganancia_db", 18.0).clamp(0.0, 45.0);
        self.ganancia.objetivo(self.ganancia_total());
        self.mezcla
            .objetivo(valor(valores, "mezcla", 1.0).clamp(0.0, 1.0));
        self.tono = valor(valores, "tono", 0.5).clamp(0.0, 1.0);
        self.graves_db = valor(valores, "graves_db", 0.0).clamp(-12.0, 12.0);
        self.medios_db = valor(valores, "medios_db", 0.0).clamp(-12.0, 12.0);
        self.nivel
            .objetivo(db_a_ganancia(valor(valores, "nivel_db", 0.0).clamp(-12.0, 12.0)));
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        self.empuje = super::pico_de(izq, der) * self.ganancia.actual();
        let iguales = izq == der;
        if self.gemelos && !iguales {
            self.igualar_canales();
        }
        self.gemelos &= iguales;
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            if self.turno == 0 {
                self.mover_filtros();
            }
            self.turno = (self.turno + 1) % BLOQUE_FILTROS;
            let presencia = self.presencia.siguiente();
            if presencia == 0.0 && self.pedido != self.caracter {
                let gemelos = self.gemelos;
                self.adoptar_pedido();
                self.gemelos = gemelos;
                self.presencia.objetivo(1.0);
            }
            let ganancia = self.ganancia.siguiente();
            let mezcla = self.mezcla.siguiente();
            let nivel = self.nivel.siguiente();
            for (canal, muestra) in [&mut *l, &mut *r].into_iter().take(if self.gemelos { 1 } else { 2 }).enumerate() {
                let x = *muestra;
                let saturado = self.saturar_sobremuestreado(canal, x, ganancia);
                let con_graves = self.graves[canal].procesar(saturado);
                let mojado = self.medios[canal].procesar(con_graves) * presencia;
                *muestra = (x + (mojado - x) * mezcla) * nivel;
            }
            if self.gemelos {
                *r = *l;
            }
        }
    }

    fn pulso(&self) -> [f32; 3] {
        [self.empuje / (3.0 + self.empuje), 0.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const FS: f32 = 48_000.0;
    const TIPICO: &[(&str, f32)] = &[("ganancia_db", 24.0), ("tono", 0.5), ("mezcla", 1.0)];

    fn magnitud(senal: &[f32], frecuencia: f32) -> f32 {
        let w = std::f32::consts::TAU * frecuencia / FS;
        let (re, im) = senal
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(re, im), (n, x)| {
                (re + x * (w * n as f32).cos(), im - x * (w * n as f32).sin())
            });
        (re * re + im * im).sqrt()
    }

    fn distorsion(senal: &[f32], fundamental: f32) -> f32 {
        let base = magnitud(senal, fundamental);
        let armonicos: f32 = (2..=6)
            .map(|k| magnitud(senal, fundamental * k as f32).powi(2))
            .sum();
        armonicos.sqrt() / base
    }

    fn rms(senal: &[f32]) -> f32 {
        (energia(senal) / senal.len() as f32).sqrt()
    }

    #[test]
    fn mezcla_cero_es_identidad() {
        comprobar_identidad(
            &mut Overdrive::default(),
            &[("ganancia_db", 30.0), ("tono", 0.5), ("mezcla", 0.0)],
        );
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(
            &mut Overdrive::default(),
            &[("ganancia_db", 40.0), ("tono", 1.0), ("mezcla", 1.0)],
        );
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(&mut Overdrive::default(), TIPICO);
    }

    #[test]
    fn overdrive_satura() {
        let mut pedal = Overdrive::default();
        listo(
            &mut pedal,
            FS,
            &[("ganancia_db", 30.0), ("tono", 0.7), ("mezcla", 1.0)],
        );
        let original = seno(196.0, 0.5, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let cola = &izq[12_000..];
        let factor_cresta = pico(cola) / rms(cola);
        assert!(factor_cresta < 1.3, "no satura: cresta {factor_cresta}");
        assert!(pico(cola) < 1.0);
    }

    #[test]
    fn nivel_parecido_al_original() {
        let mut pedal = Overdrive::default();
        listo(&mut pedal, FS, TIPICO);
        let original = seno(196.0, 0.3, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let relacion_db = 20.0 * (rms(&izq[12_000..]) / rms(&original[12_000..])).log10();
        assert!(
            relacion_db.abs() < 6.0,
            "cambia el volumen {relacion_db} dB"
        );
    }

    #[test]
    fn filtro_de_bocina_corta_agudos_asperos() {
        let mut pedal = Overdrive::default();
        listo(
            &mut pedal,
            FS,
            &[("ganancia_db", 0.0), ("tono", 0.5), ("mezcla", 1.0)],
        );
        let original = seno(12_000.0, 0.01, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        assert!(
            pico(&izq[12_000..]) < 0.01 * 0.25,
            "12 kHz pasa casi completo"
        );
    }

    #[test]
    fn se_nota_con_guitarra_directa() {
        let mut pedal = Overdrive::default();
        listo(
            &mut pedal,
            FS,
            &[("ganancia_db", 18.0), ("tono", 0.6), ("mezcla", 1.0)],
        );
        let original = seno(196.0, 0.1, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let cola = &izq[12_000..];
        let thd = distorsion(cola, 196.0);
        assert!(thd > 0.15, "casi no distorsiona: THD {thd}");
        let relacion_db = 20.0 * (rms(cola) / rms(&original[12_000..])).log10();
        assert!(
            relacion_db > 3.0,
            "queda más bajo que el limpio: {relacion_db} dB"
        );
    }

    fn procesar_seno(pares: &[(&str, f32)], frecuencia: f32, amplitud: f32) -> Vec<f32> {
        let mut pedal = Overdrive::default();
        listo(&mut pedal, FS, pares);
        let original = seno(frecuencia, amplitud, 24_000, FS);
        let (mut izq, mut der) = (original.clone(), original);
        procesar(&mut pedal, &mut izq, &mut der, 64);
        izq[12_000..].to_vec()
    }

    #[test]
    fn modo_boost_casi_limpio_y_mas_fuerte() {
        let salida = procesar_seno(
            &[
                ("ganancia_db", 8.0),
                ("tono", 0.7),
                ("mezcla", 1.0),
                ("modo", 0.0),
            ],
            196.0,
            0.1,
        );
        let thd = distorsion(&salida, 196.0);
        assert!(thd < 0.05, "el boost distorsiona demasiado: {thd}");
        let relacion_db = 20.0 * (rms(&salida) / (0.1 / 2f32.sqrt())).log10();
        assert!(
            relacion_db > 4.0,
            "el boost no sube el volumen: {relacion_db} dB"
        );
    }

    #[test]
    fn modo_distorsion_comprime_mas_que_overdrive() {
        let rango = |modo: f32| {
            let pares = |_: ()| {
                [
                    ("ganancia_db", 20.0),
                    ("tono", 0.6),
                    ("mezcla", 1.0),
                    ("modo", modo),
                ]
            };
            let fuerte = rms(&procesar_seno(&pares(()), 196.0, 0.1));
            let suave = rms(&procesar_seno(&pares(()), 196.0, 0.01));
            20.0 * (fuerte / suave).log10()
        };
        let (od, dist) = (rango(1.0), rango(5.0));
        assert!(
            dist < od - 3.0,
            "rango dinámico: overdrive {od} dB, distorsión {dist} dB"
        );
    }

    #[test]
    fn modo_distorsion_es_tight_en_graves() {
        let base = [("ganancia_db", 30.0), ("tono", 0.6), ("mezcla", 1.0)];
        let od = procesar_seno(&[base[0], base[1], base[2], ("modo", 1.0)], 70.0, 0.1);
        let dist = procesar_seno(&[base[0], base[1], base[2], ("modo", 5.0)], 70.0, 0.1);
        assert!(
            magnitud(&dist, 70.0) < magnitud(&od, 70.0) * 0.7,
            "los graves no se aprietan"
        );
    }

    #[test]
    fn la_saturacion_no_mete_ruido_en_los_picos() {
        let mut pedal = Overdrive::default();
        listo(
            &mut pedal,
            FS,
            &[
                ("ganancia_db", 45.0),
                ("tono", 1.0),
                ("mezcla", 1.0),
                ("modo", 0.0),
            ],
        );
        let original = seno(50.0, 0.5, 48_000, FS);
        let (mut izq, mut der) = (original.clone(), original.clone());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        let meseta: Vec<f32> = izq[24_000..]
            .windows(2)
            .filter(|w| w[0].abs() > 0.999 && w[1].abs() > 0.999)
            .map(|w| (w[1] - w[0]).abs())
            .collect();
        assert!(meseta.len() > 1000);
        let peor = meseta.iter().cloned().fold(0.0, f32::max);
        assert!(peor < 1e-3, "salto de {peor} en la meseta");
    }

    #[test]
    fn ningun_modo_inventa_notas() {
        for modo in 0..6 {
            for hz in [1_013.0f32, 2_999.0, 4_999.0] {
                let mut pedal = Overdrive::default();
                listo(&mut pedal, FS, &[("ganancia_db", 45.0), ("tono", 1.0), ("mezcla", 1.0), ("modo", modo as f32)]);
                let mut salida = seno(hz, 0.5, 60_000, FS);
                let mut otra = salida.clone();
                procesar(&mut pedal, &mut salida, &mut otra, 256);
                let tramo: Vec<f64> = salida[salida.len() - 48_000..].iter().map(|x| f64::from(*x)).collect();
                let media = tramo.iter().sum::<f64>() / 48_000.0;
                let mut resto = tramo.iter().map(|x| (x - media).powi(2)).sum::<f64>() / 48_000.0;
                let mut fundamental = 0.0;
                for armonico in 1..=(24_000.0 / hz) as usize {
                    let paso = std::f64::consts::TAU * f64::from(hz) * armonico as f64 / 48_000.0;
                    let (c, s) = tramo.iter().enumerate().fold((0.0, 0.0), |(c, s), (i, x)| (c + x * (paso * i as f64).cos(), s + x * (paso * i as f64).sin()));
                    let energia = 2.0 * (c * c + s * s) / 48_000.0f64.powi(2);
                    resto -= energia;
                    if armonico == 1 {
                        fundamental = energia;
                    }
                }
                let falso = 10.0 * (resto.max(1e-15) / fundamental).log10();
                assert!(falso < -42.0, "modo {modo} a {hz} Hz: {falso:.1} dB");
            }
        }
    }

    #[test]
    fn el_sobremuestreo_evita_aliasing() {
        let salida = procesar_seno(
            &[
                ("ganancia_db", 40.0),
                ("tono", 1.0),
                ("mezcla", 1.0),
                ("modo", 5.0),
            ],
            5_000.0,
            0.3,
        );
        let fundamental = magnitud(&salida, 5_000.0);
        for alias in [3_000.0, 8_000.0] {
            let relacion_db = 20.0 * (magnitud(&salida, alias) / fundamental).log10();
            assert!(
                relacion_db < -40.0,
                "alias en {alias} Hz a {relacion_db:.1} dB"
            );
        }
    }

    #[test]
    fn modo_distorsion_estable_y_sin_asignaciones() {
        let pares = [
            ("ganancia_db", 45.0),
            ("tono", 1.0),
            ("mezcla", 1.0),
            ("modo", 5.0),
        ];
        comprobar_estable(&mut Overdrive::default(), &pares);
        comprobar_sin_asignaciones(&mut Overdrive::default(), &pares);
    }

    fn huella(pares: &[(&str, f32)]) -> (f64, f64) {
        let mut pedal = Overdrive::default();
        listo(&mut pedal, FS, pares);
        let original: Vec<f32> = seno(220.0, 0.3, 9600, FS).iter().zip(ruido(9600, 5)).map(|(a, b)| a + 0.05 * b).collect();
        let (mut izq, mut der) = (original.clone(), original);
        procesar(&mut pedal, &mut izq, &mut der, 64);
        (
            izq.iter().map(|x| f64::from(x.abs())).sum(),
            izq.iter().enumerate().map(|(i, x)| f64::from(*x) * (i % 97) as f64).sum(),
        )
    }

    const BASE: [(&str, f32); 3] = [("ganancia_db", 24.0), ("tono", 0.5), ("mezcla", 1.0)];

    fn con(modo: f32, extra: &[(&'static str, f32)]) -> Vec<(&'static str, f32)> {
        let mut pares = BASE.to_vec();
        pares.push(("modo", modo));
        pares.extend_from_slice(extra);
        pares
    }

    #[test]
    fn perillas_en_cero_no_cambian_el_sonido() {
        let ceros = [("graves_db", 0.0), ("medios_db", 0.0), ("nivel_db", 0.0)];
        for modo in 0..6 {
            assert_eq!(huella(&con(modo as f32, &ceros)), huella(&con(modo as f32, &[])));
        }
    }

    #[test]
    fn metal_suena_como_el_modo_2_viejo() {
        let h = huella(&con(5.0, &[]));
        assert!((h.0 - 2154.3461243733764).abs() < 1e-3 * 2154.0 && (h.1 - -755.8914503715932).abs() < 1.0, "{h:?}");
    }

    fn perfil(modo: f32) -> Vec<f32> {
        let salida = procesar_seno(&con(modo, &[]), 220.0, 0.3);
        let base = magnitud(&salida, 220.0);
        (2..=7).map(|k| magnitud(&salida, 220.0 * k as f32) / base).collect()
    }

    #[test]
    fn cada_tipo_satura_distinto() {
        let perfiles: Vec<Vec<f32>> = (0..6).map(|m| perfil(m as f32)).collect();
        for a in 0..6 {
            for b in a + 1..6 {
                let diferencia: f32 = perfiles[a].iter().zip(&perfiles[b]).map(|(x, y)| (x - y).abs()).sum();
                assert!(diferencia > 0.05, "tipos {a} y {b} suenan casi igual ({diferencia})");
            }
        }
    }

    #[test]
    fn fuzz_satura_mas_que_distorsion() {
        let rango = |modo: f32| {
            let fuerte = rms(&procesar_seno(&con(modo, &[]), 196.0, 0.1));
            let suave = rms(&procesar_seno(&con(modo, &[]), 196.0, 0.01));
            20.0 * (fuerte / suave).log10()
        };
        let (fuzz, dist, crunch) = (rango(4.0), rango(3.0), rango(2.0));
        assert!(fuzz < dist && dist < crunch, "rango dinámico: fuzz {fuzz} dist {dist} crunch {crunch}");
    }

    #[test]
    fn tipos_con_volumen_parecido() {
        let referencia = rms(&procesar_seno(&con(1.0, &[]), 220.0, 0.3));
        for modo in [2.0, 3.0, 4.0] {
            let db = 20.0 * (rms(&procesar_seno(&con(modo, &[]), 220.0, 0.3)) / referencia).log10();
            assert!(db.abs() < 6.0, "tipo {modo}: {db} dB");
        }
    }

    #[test]
    fn nivel_sube_y_baja() {
        let normal = rms(&procesar_seno(&con(1.0, &[]), 220.0, 0.3));
        let arriba = rms(&procesar_seno(&con(1.0, &[("nivel_db", 6.0)]), 220.0, 0.3));
        let abajo = rms(&procesar_seno(&con(1.0, &[("nivel_db", -6.0)]), 220.0, 0.3));
        assert!((arriba / normal - 2.0).abs() < 0.1, "{}", arriba / normal);
        assert!((abajo / normal - 0.5).abs() < 0.05, "{}", abajo / normal);
    }

    #[test]
    fn graves_y_medios_mueven_su_banda() {
        let banda = |extra: &[(&'static str, f32)], f: f32| magnitud(&procesar_seno(&con(0.0, extra), f, 0.05), f);
        assert!(banda(&[("graves_db", 12.0)], 100.0) > 2.0 * banda(&[], 100.0));
        assert!(banda(&[("medios_db", 12.0)], 800.0) > 2.0 * banda(&[], 800.0));
        assert!(banda(&[("medios_db", -12.0)], 800.0) < 0.5 * banda(&[], 800.0));
    }

    #[test]
    fn ningun_tipo_deja_corriente_continua() {
        for modo in 0..6 {
            let salida = procesar_seno(&[("ganancia_db", 30.0), ("tono", 0.5), ("mezcla", 1.0), ("modo", modo as f32)], 110.0, 0.3);
            let media = salida.iter().sum::<f32>() / salida.len() as f32;
            assert!(media.abs() < 0.1 * rms(&salida), "tipo {modo}: media {media} rms {}", rms(&salida));
        }
    }

    #[test]
    fn ningun_tipo_mete_notas_falsas() {
        for modo in 0..6 {
            let mut pedal = Overdrive::default();
            listo(&mut pedal, FS, &[("modo", modo as f32), ("ganancia_db", 30.0), ("tono", 0.6)]);
            let original = seno(2_637.0, 0.3, 96_000, FS);
            let (mut izq, mut der) = (original.clone(), original);
            procesar(&mut pedal, &mut izq, &mut der, 64);
            let cola = &izq[48_000..];
            let potencia = |k: usize| {
                let (re, im) = cola.iter().enumerate().fold((0.0f64, 0.0f64), |(re, im), (n, x)| {
                    let w = std::f64::consts::TAU * ((k * n) % 48_000) as f64 / 48_000.0;
                    (re + f64::from(*x) * w.cos(), im + f64::from(*x) * w.sin())
                });
                2.0 * (re * re + im * im) / 48_000f64.powi(2)
            };
            let total = f64::from(energia(cola)) / 48_000.0;
            let legitima: f64 = potencia(0) / 2.0 + (1..=9).map(|k| potencia(2_637 * k)).sum::<f64>();
            let falsas_db = 10.0 * ((total - legitima).max(1e-12) / total).log10();
            assert!(falsas_db < -38.0, "tipo {modo}: notas falsas a {falsas_db:.1} dB");
        }
    }

    #[test]
    fn mover_las_perillas_no_truena() {
        for (clave, desde, hasta) in [("tono", 1.0, 0.0), ("tono", 0.0, 1.0), ("medios_db", 12.0, -12.0), ("graves_db", -12.0, 12.0)] {
            let mut pedal = Overdrive::default();
            listo(&mut pedal, FS, &[(clave, desde)]);
            let mut izq = seno(146.8, 0.1, 24_576, FS);
            let mut der = izq.clone();
            for (n, (l, r)) in izq.chunks_mut(256).zip(der.chunks_mut(256)).enumerate() {
                if n == 48 {
                    pedal.aplicar(&valores(&[(clave, hasta)]));
                }
                pedal.procesar(l, r);
            }
            let quiebre = |v: &[f32]| v.windows(4).fold(0.0f32, |m, w| m.max((w[3] - 3.0 * w[2] + 3.0 * w[1] - w[0]).abs()));
            let quieto = quiebre(&izq[8_192..12_288]).max(quiebre(&izq[20_480..]));
            let salto = quiebre(&izq[12_288..16_384]);
            assert!(salto < 2.0 * quieto + 0.002, "{clave} {desde} a {hasta}: {salto} contra {quieto}");
        }
    }

    #[test]
    fn sin_gabinete_no_empuja_la_bocina() {
        for modo in 0..6 {
            let mut pedal = Overdrive::default();
            listo(&mut pedal, FS, &[("modo", modo as f32), ("ganancia_db", 45.0), ("graves_db", 12.0)]);
            let mut izq = seno(100.0, 0.2, 48_000, FS);
            let mut der = izq.clone();
            pedal.procesar(&mut izq, &mut der);
            let dc = izq[24_000..].iter().sum::<f32>() / 24_000.0;
            assert!(dc.abs() < 0.003, "modo {modo}: {dc}");
        }
    }

    #[test]
    fn cambiar_de_tipo_no_da_golpe() {
        for de in 0..6 {
            for a in (0..6).filter(|a| *a != de) {
                let mut pedal = Overdrive::default();
                listo(&mut pedal, FS, &con(de as f32, &[]));
                let original = seno(110.0, 0.3, 48_000, FS);
                let (mut izq, mut der) = (original.clone(), original);
                for (n, (i, d)) in izq.chunks_mut(100).zip(der.chunks_mut(100)).enumerate() {
                    if n == 201 {
                        pedal.aplicar(&valores(&con(a as f32, &[])));
                    }
                    pedal.procesar(i, d);
                }
                let normal = salto_maximo(&izq[10_000..20_000]).max(salto_maximo(&izq[38_000..]));
                let cambio = salto_maximo(&izq[20_000..30_000]);
                assert!(cambio < 1.3 * normal + 0.01, "{de} a {a}: salto {cambio}, normal {normal}");
            }
        }
    }

    #[test]
    fn cambiar_de_tipo_no_pierde_un_lado() {
        let mut pedal = Overdrive::default();
        listo(&mut pedal, FS, &[("modo", 1.0)]);
        pedal.aplicar(&valores(&[("modo", 0.0)]));
        let mut der = seno(220.0, 0.2, 8_192, FS);
        pedal.procesar(&mut vec![0.0; 8_192], &mut der);
        assert!(der[6_000..].iter().fold(0.0f32, |m, x| m.max(x.abs())) > 0.05);
    }

    #[test]
    fn calcular_un_solo_lado_da_lo_mismo() {
        for modo in 0..6 {
            let pares = [("ganancia_db", 30.0), ("modo", modo as f32), ("graves_db", 4.0), ("medios_db", -3.0)];
            let (mut junto, mut aparte) = (Overdrive::default(), Overdrive::default());
            listo(&mut junto, FS, &pares);
            listo(&mut aparte, FS, &pares);
            aparte.gemelos = false;
            let entrada = cuerda(110.0, 0.5, 0.0, 9_600, FS);
            let mut lados = [entrada.clone(), entrada.clone(), entrada.clone(), entrada];
            lados[1][6_400..].iter_mut().for_each(|x| *x *= 0.5);
            lados[3][6_400..].iter_mut().for_each(|x| *x *= 0.5);
            let [a, b, c, d] = &mut lados;
            procesar(&mut junto, a, b, 256);
            procesar(&mut aparte, c, d, 256);
            assert!(lados[0] == lados[2] && lados[1] == lados[3], "modo {modo}");
        }
    }
}
