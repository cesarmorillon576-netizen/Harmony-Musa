use std::collections::BTreeMap;

use super::biquad::{Biquad, Forma};
use super::granos::{Cabeza, Granos};
use super::tono::Seguidor;
use super::{valor, Pedal, Rampa};

const Q: f32 = std::f32::consts::FRAC_1_SQRT_2;
const CORTE_FUERZA_HZ: f32 = 700.0;
const CORTE_SINTE_HZ: f32 = 1_200.0;
const NIVEL_SINTE: f32 = 0.5;

struct Voz {
    cabeza: Cabeza,
    granos: Rampa,
    poli: Rampa,
    fase: f32,
    razon: f32,
    razon_meta: f32,
    filtro: Biquad,
    corte: f32,
}

impl Default for Voz {
    fn default() -> Self {
        Self {
            cabeza: Cabeza::default(),
            granos: Rampa::nueva(20.0),
            poli: Rampa::nueva(20.0),
            fase: 0.0,
            razon: 1.0,
            razon_meta: 1.0,
            filtro: Biquad::default(),
            corte: 0.0,
        }
    }
}

fn escalon_suave(fase: f32, paso: f32) -> f32 {
    if fase < paso {
        let t = fase / paso;
        t + t - t * t - 1.0
    } else if fase > 1.0 - paso {
        let t = (fase - 1.0) / paso;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

impl Voz {
    fn sinte(&mut self, hz: f32, fs: f32, coef_razon: f32) -> f32 {
        self.razon += (self.razon_meta - self.razon) * coef_razon;
        let salida_hz = hz * self.razon;
        let corte = CORTE_SINTE_HZ.max(3.5 * salida_hz).min(fs * 0.4);
        if (corte - self.corte).abs() > 0.05 * self.corte {
            self.corte = corte;
            self.filtro.configurar(Forma::PasaBajos(Q), corte, fs, 0.0);
        }
        let paso = (salida_hz / fs).clamp(1e-6, 0.45);
        self.fase = (self.fase + paso).fract();
        let cuadrada = if self.fase < 0.5 { 1.0 } else { -1.0 };
        cuadrada + escalon_suave(self.fase, paso) - escalon_suave((self.fase + 0.5).fract(), paso)
    }
}

pub struct Octavador {
    fs: f32,
    seguidor: Seguidor,
    hz: f32,
    presencia: Rampa,
    cuerpo: Biquad,
    envolvente: f32,
    fuerza: f32,
    ataque: f32,
    liberacion: f32,
    coef_fuerza: f32,
    coef_tono: f32,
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
            seguidor: Seguidor::default(),
            hz: 0.0,
            presencia: Rampa::nueva(12.0),
            cuerpo: Biquad::default(),
            envolvente: 0.0,
            fuerza: 0.0,
            ataque: 0.0,
            liberacion: 0.0,
            coef_fuerza: 0.0,
            coef_tono: 0.0,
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
    fn seguir(&mut self, x: f32) {
        self.seguidor.escuchar(x);
        let hz = self.seguidor.hz();
        self.presencia.objetivo(if hz > 0.0 { 1.0 } else { 0.0 });
        if hz > 0.0 {
            self.hz = if self.hz > 0.0 { self.hz + (hz - self.hz) * self.coef_tono } else { hz };
        } else if self.presencia.actual() == 0.0 {
            self.hz = 0.0;
        }
        let magnitud = self.cuerpo.procesar(x).abs();
        let k = if magnitud > self.envolvente { self.ataque } else { self.liberacion };
        self.envolvente = magnitud + (self.envolvente - magnitud) * k;
        self.fuerza += (self.envolvente - self.fuerza) * self.coef_fuerza;
    }

    fn poli(&mut self, voz: usize, x: f32) -> f32 {
        let razon = 2f32.powf(self.intervalos[voz] as f32 / 12.0);
        let v = &mut self.voces[voz];
        let suma = self.granos.leer(&mut v.cabeza, razon);
        let granos = v.granos.siguiente();
        x + (suma - x) * granos
    }
}

impl Pedal for Octavador {
    fn preparar(&mut self, frecuencia: f32, _max_bloque: usize) {
        self.fs = frecuencia;
        self.seguidor.preparar(frecuencia);
        self.presencia.preparar(frecuencia);
        self.cuerpo.configurar(Forma::PasaBajos(Q), CORTE_FUERZA_HZ, frecuencia, 0.0);
        self.ataque = coeficiente(2.0, frecuencia);
        self.liberacion = coeficiente(60.0, frecuencia);
        self.coef_fuerza = 1.0 - coeficiente(5.0, frecuencia);
        self.coef_tono = 1.0 - coeficiente(6.0, frecuencia);
        self.granos.preparar(frecuencia);
        for voz in &mut self.voces {
            voz.granos.preparar(frecuencia);
            voz.poli.preparar(frecuencia);
            voz.corte = 0.0;
        }
        self.niveles.iter_mut().for_each(|r| r.preparar(frecuencia));
        self.directo.preparar(frecuencia);
    }

    fn reiniciar(&mut self) {
        self.seguidor.reiniciar();
        self.presencia.fijar(0.0);
        self.cuerpo.reiniciar();
        self.hz = 0.0;
        self.envolvente = 0.0;
        self.fuerza = 0.0;
        self.granos.reiniciar();
        for voz in &mut self.voces {
            voz.cabeza.reiniciar();
            voz.granos.saltar();
            voz.poli.saltar();
            voz.filtro.reiniciar();
            voz.fase = 0.0;
            voz.razon = voz.razon_meta;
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
            voz.poli.objetivo(if poli { 1.0 } else { 0.0 });
            voz.razon_meta = 2f32.powf(intervalo as f32 / 12.0);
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
            self.seguir(x);
            let fuerza = NIVEL_SINTE * self.fuerza * self.presencia.siguiente();
            let mut salida = self.directo.siguiente() * x;
            for voz in 0..2 {
                let nivel = self.niveles[voz].siguiente();
                let callada = nivel == 0.0 && self.niveles[voz].estable();
                let v = &mut self.voces[voz];
                let mezcla = v.poli.siguiente();
                let quieta = v.poli.estable();
                let onda = v.sinte(self.hz, self.fs, self.coef_tono);
                let mono = v.filtro.procesar(onda * fuerza);
                let poli = if callada || (quieta && mezcla == 0.0) { 0.0 } else { self.poli(voz, x) };
                salida += nivel * (mono * (1.0 - mezcla) + poli * mezcla);
            }
            self.granos.avanzar();
            *l = salida;
            *r = salida;
        }
    }

    fn pulso(&self) -> [f32; 3] {
        [self.envolvente, self.hz, 0.0]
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
    fn una_cuerda_sonando_no_pierde_la_voz() {
        for tipo in [0.0, 1.0] {
            for hz in [41.2f32, 82.41, 98.0, 110.0, 146.8, 196.0] {
                for fundamental in [1.0, 0.25] {
                    for intervalo in [-12.0f32, -5.0, 7.0, 12.0] {
                        let entrada = cuerda(hz, fundamental, 0.003, 48_000 * 4, 48_000.0);
                        let salida = pasar(
                            &[("tipo", tipo), ("intervalo_1", intervalo), ("nivel_1", 1.0), ("nivel_2", 0.0), ("directo", 0.0)],
                            &entrada,
                        );
                        let nota = hz * 2f32.powf(intervalo / 12.0);
                        let tramo = (48_000.0 * (6.0 / nota).max(0.12)) as usize;
                        let mut fuerzas: Vec<f32> = (9_600..entrada.len() - tramo)
                            .step_by(tramo)
                            .map(|a| {
                                let voz = (-4..=4).map(|d| energia_en(&salida[a..a + tramo], nota * (1.0 + d as f32 * 0.008), 48_000.0)).fold(0.0, f32::max);
                                voz / (energia(&entrada[a..a + tramo]) / tramo as f32).sqrt()
                            })
                            .collect();
                        fuerzas.sort_by(f32::total_cmp);
                        let (peor, tipica) = (fuerzas[0], fuerzas[fuerzas.len() / 2]);
                        assert!(peor > 0.4 * tipica, "tipo {tipo}, {hz} Hz (fundamental {fundamental}), {intervalo}: baja a {:.2}", peor / tipica);
                    }
                }
            }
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

