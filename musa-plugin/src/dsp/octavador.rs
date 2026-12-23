use std::collections::BTreeMap;

use super::biquad::{Biquad, Forma};
use super::granos::{Cabeza, Granos};
use super::{valor, Pedal, Rampa};

const Q: f32 = std::f32::consts::FRAC_1_SQRT_2;
const PISO: f32 = 0.001;
const HISTERESIS: f32 = 0.1;

#[derive(Default)]
struct Divisor {
    alto: bool,
    primero: f32,
    segundo: f32,
}

impl Divisor {
    fn reiniciar(&mut self) {
        *self = Self { alto: false, primero: 1.0, segundo: 1.0 };
    }

    fn avanzar(&mut self, x: f32, envolvente: f32) {
        let umbral = (HISTERESIS * envolvente).max(PISO);
        if !self.alto && x > umbral {
            self.alto = true;
            self.primero = -self.primero;
            if self.primero > 0.0 {
                self.segundo = -self.segundo;
            }
        } else if self.alto && x < -umbral {
            self.alto = false;
        }
    }
}

struct Voz {
    cabeza: Cabeza,
    octava: usize,
    octava_previa: usize,
    cambio: Rampa,
    granos: Rampa,
    poli: Rampa,
}

impl Default for Voz {
    fn default() -> Self {
        Self {
            cabeza: Cabeza::default(),
            octava: 1,
            octava_previa: 1,
            cambio: Rampa::nueva(15.0),
            granos: Rampa::nueva(20.0),
            poli: Rampa::nueva(20.0),
        }
    }
}

pub struct Octavador {
    fs: f32,
    pasa_altos: Biquad,
    pasa_bajos: [Biquad; 2],
    suavizar: [Biquad; 2],
    quitar_dc: [Biquad; 2],
    envolvente: f32,
    ataque: f32,
    liberacion: f32,
    divisor: Divisor,
    granos: Granos,
    voces: [Voz; 2],
    intervalos: [i32; 2],
    niveles: [Rampa; 2],
    directo: Rampa,
}

impl Default for Octavador {
    fn default() -> Self {
        Self {
            fs: 48_000.0,
            pasa_altos: Biquad::default(),
            pasa_bajos: [Biquad::default(); 2],
            suavizar: [Biquad::default(); 2],
            quitar_dc: [Biquad::default(); 2],
            envolvente: 0.0,
            ataque: 0.0,
            liberacion: 0.0,
            divisor: Divisor::default(),
            granos: Granos::default(),
            voces: [Voz::default(), Voz::default()],
            intervalos: [-12, 12],
            niveles: [Rampa::nueva(30.0), Rampa::nueva(30.0)],
            directo: Rampa::nueva(30.0),
        }
    }
}

fn coeficiente(ms: f32, fs: f32) -> f32 {
    (-1.0 / (ms / 1000.0 * fs)).exp()
}

impl Octavador {
    fn mono(&mut self, x: f32) -> [f32; 5] {
        let f = self.pasa_bajos[0].procesar(self.pasa_altos.procesar(x));
        let f = self.pasa_bajos[1].procesar(f);
        let magnitud = f.abs();
        let k = if magnitud > self.envolvente { self.ataque } else { self.liberacion };
        self.envolvente = magnitud + (self.envolvente - magnitud) * k;
        self.divisor.avanzar(f, self.envolvente);
        let abajo_1 = self.suavizar[0].procesar(self.divisor.primero * self.envolvente);
        let abajo_2 = self.suavizar[1].procesar(self.divisor.segundo * self.envolvente);
        let arriba_1 = 2.0 * self.quitar_dc[0].procesar(f.abs());
        let arriba_2 = 2.0 * self.quitar_dc[1].procesar(arriba_1.abs());
        [abajo_2, abajo_1, f, arriba_1, arriba_2]
    }

    fn poli(&mut self, voz: usize, x: f32) -> f32 {
        let razon = 2f32.powf(self.intervalos[voz] as f32 / 12.0);
        let v = &mut self.voces[voz];
        let suma = self.granos.leer(&mut v.cabeza, razon);
        let granos = v.granos.siguiente();
        x + (suma - x) * granos
    }

    fn mono_voz(&mut self, voz: usize, mono: &[f32; 5]) -> f32 {
        let v = &mut self.voces[voz];
        let m = v.cambio.siguiente();
        mono[v.octava_previa] + (mono[v.octava] - mono[v.octava_previa]) * m
    }
}

impl Pedal for Octavador {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        self.pasa_altos.configurar(Forma::PasaAltos(Q), 70.0, frecuencia, 0.0);
        self.pasa_bajos.iter_mut().for_each(|b| b.configurar(Forma::PasaBajos(Q), 500.0, frecuencia, 0.0));
        self.suavizar.iter_mut().for_each(|b| b.configurar(Forma::PasaBajos(Q), 1200.0, frecuencia, 0.0));
        self.quitar_dc.iter_mut().for_each(|b| b.configurar(Forma::PasaAltos(Q), 20.0, frecuencia, 0.0));
        self.ataque = coeficiente(2.0, frecuencia);
        self.liberacion = coeficiente(60.0, frecuencia);
        self.granos.preparar(frecuencia);
        for voz in &mut self.voces {
            voz.cambio.preparar(frecuencia);
            voz.cambio.fijar(1.0);
            voz.granos.preparar(frecuencia);
            voz.poli.preparar(frecuencia);
        }
        self.niveles.iter_mut().for_each(|r| r.preparar(frecuencia));
        self.directo.preparar(frecuencia);
    }

    fn reiniciar(&mut self) {
        self.pasa_altos.reiniciar();
        self.pasa_bajos.iter_mut().chain(&mut self.suavizar).chain(&mut self.quitar_dc).for_each(|b| b.reiniciar());
        self.envolvente = 0.0;
        self.divisor.reiniciar();
        self.granos.reiniciar();
        for voz in &mut self.voces {
            voz.cabeza.reiniciar();
            voz.octava_previa = voz.octava;
            voz.cambio.fijar(1.0);
            voz.granos.saltar();
            voz.poli.saltar();
        }
        self.niveles.iter_mut().for_each(|r| r.saltar());
        self.directo.saltar();
    }

    fn aplicar(&mut self, valores: &BTreeMap<String, f32>) {
        let poli = valor(valores, "tipo", 0.0) >= 0.5;
        self.intervalos = [
            valor(valores, "intervalo_1", -12.0).round().clamp(-24.0, 24.0) as i32,
            valor(valores, "intervalo_2", 12.0).round().clamp(-24.0, 24.0) as i32,
        ];
        for (voz, intervalo) in self.voces.iter_mut().zip(self.intervalos) {
            let octava = (intervalo / 12 + 2) as usize;
            let exacta = intervalo % 12 == 0;
            voz.poli.objetivo(if poli || !exacta { 1.0 } else { 0.0 });
            if exacta && octava != voz.octava {
                voz.octava_previa = voz.octava;
                voz.octava = octava;
                voz.cambio.fijar(0.0);
                voz.cambio.objetivo(1.0);
            }
            voz.granos.objetivo(if intervalo == 0 { 0.0 } else { 1.0 });
        }
        self.niveles[0].objetivo(valor(valores, "nivel_1", 0.7).clamp(0.0, 1.0));
        self.niveles[1].objetivo(valor(valores, "nivel_2", 0.0).clamp(0.0, 1.0));
        self.directo.objetivo(valor(valores, "directo", 1.0).clamp(0.0, 1.0));
    }

    fn procesar(&mut self, izq: &mut [f32], der: &mut [f32]) {
        for (l, r) in izq.iter_mut().zip(der.iter_mut()) {
            let x = *l;
            self.granos.escribir(x);
            let mono = self.mono(x);
            let mut salida = self.directo.siguiente() * x;
            for voz in 0..2 {
                let nivel = self.niveles[voz].siguiente();
                let mezcla = self.voces[voz].poli.siguiente();
                let solo_mono = mezcla == 0.0 && self.voces[voz].poli.estable();
                let mono_voz = self.mono_voz(voz, &mono);
                let callada = nivel == 0.0 && self.niveles[voz].estable();
                let poli = if solo_mono || callada { 0.0 } else { self.poli(voz, x) };
                salida += nivel * (mono_voz * (1.0 - mezcla) + poli * mezcla);
            }
            self.granos.avanzar();
            *l = salida;
            *r = salida;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::*;

    const TIPICO: &[(&str, f32)] = &[
        ("tipo", 0.0),
        ("intervalo_1", -12.0),
        ("nivel_1", 0.7),
        ("intervalo_2", 12.0),
        ("nivel_2", 0.3),
        ("directo", 1.0),
    ];

    fn energia_en(senal: &[f32], frecuencia: f32, fs: f32) -> f32 {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (n, x) in senal.iter().enumerate() {
            let w = std::f32::consts::TAU * frecuencia * n as f32 / fs;
            re += x * w.cos();
            im += x * w.sin();
        }
        (re * re + im * im).sqrt() / senal.len() as f32
    }

    fn energia_banda(senal: &[f32], centro: f32) -> f32 {
        (-16..=16)
            .map(|k| energia_en(senal, centro + k as f32 * 1.25, 48_000.0).powi(2))
            .sum()
    }

    fn pasar(pares: &[(&str, f32)], entrada: &[f32]) -> Vec<f32> {
        let mut pedal = Octavador::default();
        listo(&mut pedal, 48_000.0, pares);
        let (mut izq, mut der) = (entrada.to_vec(), entrada.to_vec());
        procesar(&mut pedal, &mut izq, &mut der, 64);
        izq
    }

    #[test]
    fn solo_directo_es_identidad() {
        comprobar_identidad(
            &mut Octavador::default(),
            &[("nivel_1", 0.0), ("nivel_2", 0.0), ("directo", 1.0)],
        );
    }

    #[test]
    fn estable_con_ruido() {
        comprobar_estable(&mut Octavador::default(), TIPICO);
        comprobar_estable(
            &mut Octavador::default(),
            &[("tipo", 1.0), ("intervalo_1", -12.0), ("nivel_1", 0.7), ("intervalo_2", 7.0), ("nivel_2", 0.5), ("directo", 1.0)],
        );
    }

    #[test]
    fn sin_asignaciones_en_procesar() {
        comprobar_sin_asignaciones(&mut Octavador::default(), TIPICO);
        comprobar_sin_asignaciones(
            &mut Octavador::default(),
            &[("tipo", 1.0), ("nivel_1", 0.7), ("nivel_2", 0.5)],
        );
    }

    #[test]
    fn mono_saca_la_octava_de_abajo() {
        let entrada = seno(220.0, 0.5, 48_000, 48_000.0);
        let salida = pasar(
            &[("tipo", 0.0), ("intervalo_1", -12.0), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)],
            &entrada,
        );
        let cola = &salida[9_600..];
        assert!(energia_en(cola, 110.0, 48_000.0) > 4.0 * energia_en(cola, 220.0, 48_000.0));
    }

    #[test]
    fn mono_respeta_los_intervalos_que_no_son_octavas() {
        let entrada = seno(220.0, 0.5, 48_000, 48_000.0);
        for (intervalo, esperada) in [(5.0, 293.7), (-5.0, 164.8), (7.0, 329.6), (-10.0, 123.5)] {
            let salida = pasar(
                &[("tipo", 0.0), ("intervalo_1", intervalo), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)],
                &entrada,
            );
            let cola = &salida[9_600..];
            assert!(energia_banda(cola, esperada) > 4.0 * energia_banda(cola, 220.0), "intervalo {intervalo}");
        }
    }

    #[test]
    fn poli_saca_la_quinta() {
        let entrada = seno(220.0, 0.5, 48_000, 48_000.0);
        let salida = pasar(
            &[("tipo", 1.0), ("intervalo_1", 7.0), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)],
            &entrada,
        );
        let cola = &salida[9_600..];
        assert!(energia_banda(cola, 329.6) > 4.0 * energia_banda(cola, 220.0));
    }

    #[test]
    fn poli_unisono_no_tiembla() {
        let entrada = seno(220.0, 0.5, 48_000, 48_000.0);
        let salida = pasar(
            &[("tipo", 1.0), ("intervalo_1", 0.0), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)],
            &entrada,
        );
        for (a, b) in salida[4_800..].iter().zip(&entrada[4_800..]) {
            assert!((a - b).abs() < 1e-3);
        }
    }

    #[test]
    fn mono_en_silencio_calla() {
        let entrada: Vec<f32> = ruido(48_000, 9).iter().map(|x| x * 0.0005).collect();
        let salida = pasar(
            &[("tipo", 0.0), ("intervalo_1", -12.0), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)],
            &entrada,
        );
        assert!(rms_db(&salida[9_600..]) < -60.0, "{}", rms_db(&salida[9_600..]));
    }

    #[test]
    fn cambiar_tipo_no_da_golpe() {
        let fs = 48_000.0;
        let mut pedal = Octavador::default();
        listo(&mut pedal, fs, TIPICO);
        let original = seno(220.0, 0.5, 96_000, fs);
        let (mut izq, mut der) = (original.clone(), original.clone());
        for (n, (i, d)) in izq.chunks_mut(64).zip(der.chunks_mut(64)).enumerate() {
            if n == 400 {
                pedal.aplicar(&valores(&[
                    ("tipo", 1.0),
                    ("intervalo_1", -12.0),
                    ("nivel_1", 0.7),
                    ("intervalo_2", 12.0),
                    ("nivel_2", 0.3),
                    ("directo", 1.0),
                ]));
            }
            pedal.procesar(i, d);
        }
        assert!(salto_maximo(&izq[24_000..]) < 0.15, "salto de {}", salto_maximo(&izq[24_000..]));
    }

    fn rms_minimo_relativo(senal: &[f32]) -> f32 {
        let bloques: Vec<f32> = senal.chunks(240).map(|b| (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32).sqrt()).collect();
        let maximo = bloques.iter().cloned().fold(0.0, f32::max);
        bloques.iter().cloned().fold(f32::MAX, f32::min) / maximo
    }

    #[test]
    fn poli_no_tiembla_en_notas_de_guitarra() {
        for frecuencia in [196.0, 200.0, 246.9, 280.0, 110.0] {
            for intervalo in [-12.0, 7.0, 12.0] {
                let entrada = seno(frecuencia, 0.5, 48_000, 48_000.0);
                let salida = pasar(
                    &[("tipo", 1.0), ("intervalo_1", intervalo), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)],
                    &entrada,
                );
                let relativo = rms_minimo_relativo(&salida[9_600..]);
                assert!(relativo > 0.5, "{frecuencia} Hz, {intervalo}: baja a {relativo}");
            }
        }
    }

    fn salto_al_cambiar(antes: &[(&str, f32)], despues: &[(&str, f32)], bloque: usize) -> f32 {
        let fs = 48_000.0;
        let mut pedal = Octavador::default();
        listo(&mut pedal, fs, antes);
        let original = seno(220.0, 0.5, 96_000, fs);
        let (mut izq, mut der) = (original.clone(), original.clone());
        for (n, (i, d)) in izq.chunks_mut(64).zip(der.chunks_mut(64)).enumerate() {
            if n == bloque {
                pedal.aplicar(&valores(despues));
            }
            pedal.procesar(i, d);
        }
        salto_maximo(&izq[24_000..])
    }

    #[test]
    fn mover_el_intervalo_no_da_golpe() {
        let base = [("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)];
        let con = |tipo: f32, intervalo: f32| [&base[..], &[("tipo", tipo), ("intervalo_1", intervalo)]].concat();
        for (tipo, de, a) in [(0.0, -7.0, -5.0), (0.0, 5.0, 7.0), (0.0, -18.0, -19.0), (1.0, 0.0, 2.0), (1.0, -1.0, 0.0)] {
            for bloque in [400, 401, 402, 403, 405, 409] {
                let salto = salto_al_cambiar(&con(tipo, de), &con(tipo, a), bloque);
                assert!(salto < 0.15, "tipo {tipo}, {de} a {a}, bloque {bloque}: salto de {salto}");
            }
        }
    }
}

