use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

use super::chorus::leer_interpolado;
use super::{valor, Pedal, Rampa};

const MAXIMO_MS: f32 = 1_500.0;
const CORTE_CINTA_HZ: f32 = 2_800.0;
const CORTE_MODULADO_HZ: f32 = 6_000.0;
const WOW_HZ: f32 = 0.5;
const FLUTTER_HZ: f32 = 6.0;
const VAIVEN_MAXIMO_S: f32 = 0.35;
const MODULACION_HZ: f32 = 0.5;
const MODULACION_MS: f32 = 3.0;

#[derive(Clone, Copy, PartialEq)]
enum Tipo {
    Digital,
    Cinta,
    Reversa,
    Modulado,
}

impl Tipo {
    fn desde(valor: f32) -> Self {
        match valor.round() as i32 {
            1 => Tipo::Cinta,
            2 => Tipo::Reversa,
            3 => Tipo::Modulado,
            _ => Tipo::Digital,
        }
    }
}

pub struct Delay {
    fs: f32,
    lineas: [Vec<f32>; 2],
    escritura: usize,
    tiempo: Rampa,
    realimentacion: Rampa,
    mezcla: Rampa,
    ping_pong: bool,
    tipo: Tipo,
    previo: Tipo,
    pedido: Tipo,
    fundido: Rampa,
    fase_wow: f32,
    fase_flutter: f32,
    fase_modulacion: f32,
    filtro_cinta: [f32; 2],
    filtro_modulado: [f32; 2],
    coef_cinta: f32,
    coef_modulado: f32,
    posicion_reversa: f32,
    eco: f32,
}

impl Default for Delay {
    fn default() -> Self {
        let mut fundido = Rampa::nueva(30.0);
        fundido.fijar(1.0);
        Self {
            fs: 48_000.0,
            lineas: [Vec::new(), Vec::new()],
            escritura: 0,
            tiempo: Rampa::nueva(150.0),
            realimentacion: Rampa::nueva(30.0),
            mezcla: Rampa::nueva(30.0),
            ping_pong: false,
            tipo: Tipo::Digital,
            previo: Tipo::Digital,
            pedido: Tipo::Digital,
            fundido,
            fase_wow: 0.0,
            fase_flutter: 0.0,
            fase_modulacion: 0.0,
            filtro_cinta: [0.0; 2],
            filtro_modulado: [0.0; 2],
            coef_cinta: 0.0,
            coef_modulado: 0.0,
            posicion_reversa: 0.0,
            eco: 0.0,
        }
    }
}

fn coef_pasa_bajos(hz: f32, fs: f32) -> f32 {
    1.0 - (-TAU * hz / fs).exp()
}

impl Delay {
    fn eco(&mut self, tipo: Tipo, canal: usize, retardo: f32) -> (f32, f32) {
        let linea = &self.lineas[canal];
        match tipo {
            Tipo::Digital => {
                let e = leer_interpolado(linea, self.escritura, retardo);
                (e, e)
            }
            Tipo::Cinta => {
                let vaiven = 0.003 * (TAU * self.fase_wow).sin() + 0.0008 * (TAU * self.fase_flutter).sin();
                let e = leer_interpolado(linea, self.escritura, retardo + retardo.min(VAIVEN_MAXIMO_S * self.fs) * vaiven);
                let f = &mut self.filtro_cinta[canal];
                *f += (e - *f) * self.coef_cinta;
                (*f, f.tanh())
            }
            Tipo::Modulado => {
                let lfo = 0.5 + 0.5 * (TAU * self.fase_modulacion + canal as f32 * PI * 0.5).sin();
                let extra = MODULACION_MS * self.fs / 1000.0 * lfo;
                let e = leer_interpolado(linea, self.escritura, retardo + extra);
                let f = &mut self.filtro_modulado[canal];
                *f += (e - *f) * self.coef_modulado;
                (*f, *f)
            }
            Tipo::Reversa => {
                let largo = retardo.max(1.0);
                let mut reves = 0.0;
                for k in 0..2 {
                    let fase = (self.posicion_reversa / largo + 0.5 * k as f32).fract();
                    let ventana = (PI * fase).sin().powi(2);
                    reves += ventana * leer_interpolado(linea, self.escritura, (2.0 * fase * largo).max(0.0));
                }
                (reves, leer_interpolado(linea, self.escritura, retardo))
            }
        }
    }

    fn eco_fundido(&mut self, canal: usize, retardo: f32, m: f32) -> (f32, f32) {
        let nuevo = self.eco(self.tipo, canal, retardo);
        if m >= 1.0 {
            return nuevo;
        }
        let viejo = self.eco(self.previo, canal, retardo);
        (viejo.0 + (nuevo.0 - viejo.0) * m, viejo.1 + (nuevo.1 - viejo.1) * m)
    }
}

impl Delay {
    fn cambiar_tipo(&mut self) {
        if self.pedido != self.tipo && self.fundido.estable() {
            self.previo = self.tipo;
            self.tipo = self.pedido;
            self.fundido.fijar(0.0);
            self.fundido.objetivo(1.0);
        }
    }
}

impl Pedal for Delay {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        let largo = (2.0 * MAXIMO_MS / 1000.0 * frecuencia) as usize + 8;
        self.lineas = [vec![0.0; largo], vec![0.0; largo]];
        self.escritura = 0;
        self.coef_cinta = coef_pasa_bajos(CORTE_CINTA_HZ, frecuencia);
        self.coef_modulado = coef_pasa_bajos(CORTE_MODULADO_HZ, frecuencia);
        for rampa in [&mut self.tiempo, &mut self.realimentacion, &mut self.mezcla] {
            rampa.preparar(frecuencia);
        }
        self.fundido.preparar(frecuencia);
        self.fundido.fijar(1.0);
    }

    fn reiniciar(&mut self) {
        self.lineas.iter_mut().for_each(|l| l.fill(0.0));
        for rampa in [&mut self.tiempo, &mut self.realimentacion, &mut self.mezcla] {
            rampa.saltar();
        }
        self.tipo = self.pedido;
        self.previo = self.tipo;
        self.fundido.fijar(1.0);
        self.filtro_cinta = [0.0; 2];
        self.filtro_modulado = [0.0; 2];
        self.posicion_reversa = 0.0;
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        self.tiempo
            .objetivo(valor(valores, "tiempo_ms", 350.0).clamp(1.0, MAXIMO_MS));
        self.realimentacion
            .objetivo(valor(valores, "realimentacion", 0.4).clamp(0.0, 0.95));
        self.mezcla
            .objetivo(valor(valores, "mezcla", 0.35).clamp(0.0, 1.0));
        self.ping_pong = valor(valores, "ping_pong", 0.0) >= 0.5;
        self.pedido = Tipo::desde(valor(valores, "tipo", 0.0));
        self.cambiar_tipo();
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        self.cambiar_tipo();
        let largo = self.lineas[0].len();
        let ms_a_muestras = self.fs / 1000.0;
        self.eco = 0.0;
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let retardo = self.tiempo.siguiente() * ms_a_muestras;
            let realimentacion = self.realimentacion.siguiente();
            let mezcla = self.mezcla.siguiente();
            let m = self.fundido.siguiente();
            let (eco_izq, vuelta_izq) = self.eco_fundido(0, retardo, m);
            let (eco_der, vuelta_der) = self.eco_fundido(1, retardo, m);
            if self.ping_pong {
                self.lineas[0][self.escritura] = (*l + *r) * 0.5 + vuelta_der * realimentacion;
                self.lineas[1][self.escritura] = vuelta_izq * realimentacion;
            } else {
                self.lineas[0][self.escritura] = *l + vuelta_izq * realimentacion;
                self.lineas[1][self.escritura] = *r + vuelta_der * realimentacion;
            }
            self.eco = self.eco.max(eco_izq.abs()).max(eco_der.abs());
            *l += eco_izq * mezcla;
            *r += eco_der * mezcla;
            self.escritura = (self.escritura + 1) % largo;
            self.fase_wow = (self.fase_wow + WOW_HZ / self.fs).fract();
            self.fase_flutter = (self.fase_flutter + FLUTTER_HZ / self.fs).fract();
            self.fase_modulacion = (self.fase_modulacion + MODULACION_HZ / self.fs).fract();
            self.posicion_reversa = (self.posicion_reversa + 1.0) % retardo.max(1.0);
        }
    }

    fn pulso(&self) -> [f32; 3] {
        [self.eco, self.tiempo.actual() / 1000.0, self.realimentacion.actual()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const TIPICO: &[(&str, f32)] = &[
        ("tiempo_ms", 350.0),
        ("realimentacion", 0.6),
        ("mezcla", 0.4),
        ("ping_pong", 1.0),
    ];

    fn primer_eco(senal: &[f32], desde: usize) -> usize {
        desde
            + senal[desde..]
                .iter()
                .position(|x| x.abs() > 1e-3)
                .expect("no hay eco")
    }

    #[test]
    fn mezcla_cero_es_identidad() {
        comprobar_identidad(
            &mut Delay::default(),
            &[
                ("tiempo_ms", 300.0),
                ("realimentacion", 0.5),
                ("mezcla", 0.0),
                ("ping_pong", 0.0),
            ],
        );
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(&mut Delay::default(), TIPICO);
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(&mut Delay::default(), TIPICO);
    }

    #[test]
    fn delay_impulso_en_su_tiempo() {
        for (fs, esperado) in [(48_000.0, 12_000usize), (44_100.0, 11_025)] {
            let mut pedal = Delay::default();
            listo(
                &mut pedal,
                fs,
                &[
                    ("tiempo_ms", 250.0),
                    ("realimentacion", 0.0),
                    ("mezcla", 0.5),
                    ("ping_pong", 0.0),
                ],
            );
            let mut izq = impulso(fs as usize);
            let mut der = impulso(fs as usize);
            procesar(&mut pedal, &mut izq, &mut der, 512);
            let eco = primer_eco(&izq, 1);
            assert!(
                eco.abs_diff(esperado) <= 1,
                "eco en {eco}, esperado {esperado}"
            );
        }
    }

    #[test]
    fn delay_ping_pong_alterna() {
        let fs = 48_000.0;
        let mut pedal = Delay::default();
        listo(
            &mut pedal,
            fs,
            &[
                ("tiempo_ms", 250.0),
                ("realimentacion", 0.6),
                ("mezcla", 0.5),
                ("ping_pong", 1.0),
            ],
        );
        let mut izq = impulso(36_000);
        let mut der = impulso(36_000);
        procesar(&mut pedal, &mut izq, &mut der, 512);
        let ventana = |s: &[f32], centro: usize| pico(&s[centro - 5..centro + 5]);
        assert!(ventana(&izq, 12_000) > 0.05 && ventana(&der, 12_000) < 1e-3);
        assert!(ventana(&der, 24_000) > 0.02 && ventana(&izq, 24_000) < 1e-3);
    }

    fn huella(pares: &[(&str, f32)]) -> (f64, f64) {
        let mut pedal = Delay::default();
        listo(&mut pedal, 48_000.0, pares);
        let original: Vec<f32> = rasgueos(-12.0, 1.0, 48_000.0);
        let (mut izq, mut der) = (original.clone(), original);
        procesar(&mut pedal, &mut izq, &mut der, 64);
        (
            izq.iter().chain(&der).map(|x| f64::from(x.abs())).sum(),
            izq.iter().zip(&der).enumerate().map(|(i, (a, b))| f64::from(a - b) * (i % 97) as f64).sum(),
        )
    }

    fn con(tipo: f32, pares: &[(&'static str, f32)]) -> Vec<(&'static str, f32)> {
        let mut todo = vec![("tipo", tipo)];
        todo.extend_from_slice(pares);
        todo
    }

    fn salida(pares: &[(&str, f32)], entrada: &[f32]) -> Vec<f32> {
        let mut pedal = Delay::default();
        listo(&mut pedal, 48_000.0, pares);
        let (mut izq, mut der) = (entrada.to_vec(), entrada.to_vec());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        izq
    }

    fn golpe(muestras: usize) -> Vec<f32> {
        let ruido = ruido(muestras, 11);
        (0..muestras)
            .map(|i| if i < 4_800 { ruido[i] * (-(i as f32) / 600.0).exp() } else { 0.0 })
            .collect()
    }

    fn agudos(senal: &[f32]) -> f32 {
        senal.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / energia(senal).max(1e-12)
    }

    #[test]
    fn digital_igual_que_antes() {
        let h = huella(&con(0.0, TIPICO));
        assert!((h.0 - 2218.694198029756).abs() < 1e-3 && (h.1 - 100.99060201870452).abs() < 1e-3, "{h:?}");
    }

    #[test]
    fn cada_tipo_estable_y_sin_asignaciones() {
        for tipo in 0..4 {
            let pares = con(tipo as f32, TIPICO);
            comprobar_estable(&mut Delay::default(), &pares);
            comprobar_sin_asignaciones(&mut Delay::default(), &pares);
        }
    }

    #[test]
    fn la_cinta_no_desafina_los_ecos_largos() {
        for ms in [350.0, 1_500.0] {
            let mut pedal = Delay::default();
            listo(&mut pedal, 48_000.0, &[("tiempo_ms", ms), ("realimentacion", 0.0), ("mezcla", 1.0), ("tipo", 1.0)]);
            let seco = seno(1_000.0, 0.3, 288_000, 48_000.0);
            let (mut izq, mut der) = (seco.clone(), seco.clone());
            procesar(&mut pedal, &mut izq, &mut der, 256);
            let eco: Vec<f32> = izq.iter().zip(&seco).map(|(a, b)| a - b).collect();
            let cruces: Vec<f32> = (96_000..eco.len() - 1).filter(|i| eco[*i] < 0.0 && eco[i + 1] >= 0.0).map(|i| i as f32 + eco[i] / (eco[i] - eco[i + 1])).collect();
            let peor = cruces.windows(11).map(|v| (1_200.0 * (480.0 / (v[10] - v[0])).log2()).abs()).fold(0.0, f32::max);
            assert!(peor > 5.0 && peor < 30.0, "{ms} ms: {peor:.0} cents");
        }
    }

    #[test]
    fn cinta_oscurece_cada_repeticion() {
        let pares = con(1.0, &[("tiempo_ms", 200.0), ("realimentacion", 0.7), ("mezcla", 1.0), ("ping_pong", 0.0)]);
        let s = salida(&pares, &golpe(48_000));
        let primera = &s[9_600..9_600 + 4_800];
        let segunda = &s[19_200..19_200 + 4_800];
        assert!(agudos(segunda) < 0.8 * agudos(primera), "{} {}", agudos(segunda), agudos(primera));
    }

    #[test]
    fn reversa_suena_al_reves() {
        let pares = con(2.0, &[("tiempo_ms", 300.0), ("realimentacion", 0.0), ("mezcla", 1.0), ("ping_pong", 0.0)]);
        let entrada = golpe(48_000);
        let s: Vec<f32> = salida(&pares, &entrada).iter().zip(&entrada).map(|(a, b)| a - b).collect();
        let eco = &s[..28_800];
        let pico = eco.iter().enumerate().fold((0, 0.0f32), |m, (i, x)| if x.abs() > m.1 { (i, x.abs()) } else { m }).0;
        let antes = energia(&eco[pico.saturating_sub(4_800)..pico]);
        let despues = energia(&eco[pico..(pico + 4_800).min(eco.len())]);
        assert!(antes > 2.0 * despues, "antes {antes} despues {despues}");
    }

    #[test]
    fn modulado_varia_el_tiempo() {
        let pares = |tipo| con(tipo, &[("tiempo_ms", 300.0), ("realimentacion", 0.0), ("mezcla", 1.0), ("ping_pong", 0.0)]);
        let entrada = seno(440.0, 0.3, 96_000, 48_000.0);
        let digital = salida(&pares(0.0), &entrada);
        let modulado = salida(&pares(3.0), &entrada);
        let diferencia: f32 = digital[48_000..].iter().zip(&modulado[48_000..]).map(|(a, b)| (a - b).abs()).sum();
        assert!(diferencia > 100.0, "{diferencia}");
    }

    #[test]
    fn cambiar_tipo_no_da_golpe() {
        for (de, a) in [(0.0, 2.0), (2.0, 1.0), (1.0, 3.0), (3.0, 0.0)] {
            let base = [("tiempo_ms", 300.0), ("realimentacion", 0.5), ("mezcla", 0.5), ("ping_pong", 0.0)];
            let mut pedal = Delay::default();
            listo(&mut pedal, 48_000.0, &con(de, &base));
            let original = seno(220.0, 0.3, 96_000, 48_000.0);
            let (mut izq, mut der) = (original.clone(), original.clone());
            for (n, (i, d)) in izq.chunks_mut(64).zip(der.chunks_mut(64)).enumerate() {
                if n == 900 {
                    pedal.aplicar(&valores(&con(a, &base)));
                }
                pedal.procesar(i, d);
            }
            let salto = salto_maximo(&izq[40_000..]);
            assert!(salto < 0.15, "{de} a {a}: salto de {salto}");
        }
    }

    #[test]
    fn reversa_con_tiempo_moviendose() {
        let mut pedal = Delay::default();
        listo(&mut pedal, 48_000.0, &con(2.0, &[("tiempo_ms", 400.0), ("realimentacion", 0.6), ("mezcla", 0.5)]));
        let original = seno(220.0, 0.3, 192_000, 48_000.0);
        let (mut izq, mut der) = (original.clone(), original.clone());
        for (n, (i, d)) in izq.chunks_mut(64).zip(der.chunks_mut(64)).enumerate() {
            let tiempo = 50.0 + 1_450.0 * (n as f32 / 300.0).sin().abs();
            pedal.aplicar(&valores(&con(2.0, &[("tiempo_ms", tiempo), ("realimentacion", 0.6), ("mezcla", 0.5)])));
            pedal.procesar(i, d);
        }
        assert!(izq.iter().all(|x| x.is_finite() && x.abs() < 4.0));
        assert!(salto_maximo(&izq) < 0.4, "salto de {}", salto_maximo(&izq));
    }

    #[test]
    fn tipos_con_volumen_parecido() {
        let entrada = rasgueos(-12.0, 2.0, 48_000.0);
        let nivel = |tipo| rms_db(&salida(&con(tipo, &[("tiempo_ms", 300.0), ("realimentacion", 0.4), ("mezcla", 1.0), ("ping_pong", 0.0)]), &entrada)[24_000..]);
        let referencia = nivel(0.0);
        for tipo in [1.0, 2.0, 3.0] {
            let db = nivel(tipo) - referencia;
            assert!(db.abs() < 6.0, "tipo {tipo}: {db} dB");
        }
    }

    #[test]
    fn dos_cambios_de_tipo_seguidos_no_truenan() {
        let nota = cuerda(220.0, 0.5, 0.0, 24_000, 48_000.0);
        let pasar = |cambios: &[(usize, f32)]| {
            let mut pedal = Delay::default();
            let valores = |tipo: f32| [("tiempo_ms", 80.0), ("mezcla", 0.85), ("realimentacion", 0.4), ("tipo", tipo)];
            listo(&mut pedal, 48_000.0, &valores(0.0));
            let (mut izq, mut der) = (nota.clone(), nota.clone());
            for (n, (a, b)) in izq.chunks_mut(48).zip(der.chunks_mut(48)).enumerate() {
                if let Some((_, tipo)) = cambios.iter().find(|(k, _)| *k == n) {
                    pedal.aplicar(&valores(*tipo).iter().map(|(k, v)| (k.to_string(), *v)).collect());
                }
                pedal.procesar(a, b);
            }
            izq.windows(2).skip(12_000).map(|p| (p[1] - p[0]).abs()).fold(0.0, f32::max)
        };
        let (uno, dos) = (pasar(&[(259, 2.0)]), pasar(&[(259, 2.0), (260, 1.0)]));
        assert!(dos < uno * 1.5, "con dos cambios saltó {dos:.3}, con uno {uno:.3}");
    }
}
