const HZ_MINIMO: f32 = 27.0;
const HZ_MAXIMO: f32 = 1_400.0;
const FS_GRUESA: f32 = 8_000.0;
const CADA_MS: f32 = 5.0;
const CORTE_HZ: f32 = 500.0;
const VENTANA_MINIMA_MS: f32 = 10.0;
const FACTOR_VENTANA: f32 = 1.3;
const CERCA_DEL_MAXIMO: f32 = 0.92;
const APEGO: f32 = 0.75;
const CLARIDAD_ALTA: f32 = 0.75;
const CLARIDAD_BAJA: f32 = 0.45;
const MISMA_NOTA: f32 = 0.04;
const CONFIRMACIONES: usize = 2;
const PERDON: usize = 40;
const ENERGIA_MINIMA: f32 = 1e-7;

#[derive(Default)]
pub struct Seguidor {
    fs: f32,
    salto: usize,
    fina: Vec<f32>,
    gruesa: Vec<f32>,
    orden_fina: Vec<f32>,
    orden_gruesa: Vec<f32>,
    curva: Vec<f32>,
    i_fina: usize,
    i_gruesa: usize,
    suma: f32,
    grave: f32,
    coef_grave: f32,
    contados: usize,
    desde_analisis: usize,
    cada: usize,
    hz: f32,
    candidata: f32,
    votos: usize,
    perdidos: usize,
}

fn parecido(x: &[f32], retardo: usize, ventana: usize) -> f32 {
    let n = x.len();
    let (a, b) = (&x[n - ventana..], &x[n - ventana - retardo..n - retardo]);
    let mut sumas = [[0.0f32; 8]; 2];
    for (p, q) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
        for k in 0..8 {
            sumas[0][k] += p[k] * q[k];
            sumas[1][k] += p[k] * p[k] + q[k] * q[k];
        }
    }
    let [producto, energia] = sumas.map(|s| s.iter().sum::<f32>());
    2.0 * producto / (energia + 1e-12)
}

fn ordenar(anillo: &[f32], desde: usize, destino: &mut [f32]) {
    let corte = anillo.len() - desde;
    destino[..corte].copy_from_slice(&anillo[desde..]);
    destino[corte..].copy_from_slice(&anillo[..desde]);
}

impl Seguidor {
    pub fn preparar(&mut self, fs: f32) {
        self.fs = fs;
        self.salto = (fs / FS_GRUESA).round().max(1.0) as usize;
        let maximo = (fs / self.salto as f32 / HZ_MINIMO) as usize + 2;
        let largo = (maximo as f32 * (1.0 + FACTOR_VENTANA)) as usize + 16;
        self.gruesa = vec![0.0; largo];
        self.orden_gruesa = vec![0.0; largo];
        self.curva = vec![0.0; maximo + 1];
        self.fina = vec![0.0; largo * self.salto];
        self.orden_fina = vec![0.0; largo * self.salto];
        self.coef_grave = 1.0 - (-std::f32::consts::TAU * CORTE_HZ / fs).exp();
        self.cada = (CADA_MS / 1_000.0 * fs) as usize;
        self.reiniciar();
    }

    pub fn reiniciar(&mut self) {
        self.fina.fill(0.0);
        self.gruesa.fill(0.0);
        self.i_fina = 0;
        self.i_gruesa = 0;
        self.suma = 0.0;
        self.grave = 0.0;
        self.contados = 0;
        self.desde_analisis = 0;
        self.hz = 0.0;
        self.candidata = 0.0;
        self.votos = 0;
        self.perdidos = 0;
    }

    pub fn hz(&self) -> f32 {
        self.hz
    }

    pub fn escuchar(&mut self, x: f32) {
        self.grave += (x - self.grave) * self.coef_grave;
        let x = self.grave;
        self.fina[self.i_fina] = x;
        self.i_fina = (self.i_fina + 1) % self.fina.len();
        self.suma += x;
        self.contados += 1;
        if self.contados == self.salto {
            self.gruesa[self.i_gruesa] = self.suma / self.salto as f32;
            self.i_gruesa = (self.i_gruesa + 1) % self.gruesa.len();
            self.suma = 0.0;
            self.contados = 0;
        }
        self.desde_analisis += 1;
        if self.desde_analisis >= self.cada {
            self.desde_analisis = 0;
            let medida = self.analizar();
            self.decidir(medida);
        }
    }

    fn analizar(&mut self) -> Option<(f32, f32)> {
        ordenar(&self.gruesa, self.i_gruesa, &mut self.orden_gruesa);
        let x = &self.orden_gruesa;
        let fs = self.fs / self.salto as f32;
        let reciente = &x[x.len() - (fs * 0.02) as usize..];
        if reciente.iter().map(|v| v * v).sum::<f32>() / (reciente.len() as f32) < ENERGIA_MINIMA {
            return None;
        }
        let base = (VENTANA_MINIMA_MS / 1_000.0 * fs) as usize;
        let ventana = |r: usize| base.max((r as f32 * FACTOR_VENTANA) as usize);
        let minimo = ((fs / HZ_MAXIMO) as usize).max(2);
        let maximo = self.curva.len() - 1;
        for r in minimo - 1..=maximo {
            self.curva[r] = parecido(x, r, ventana(r));
        }
        let cresta = |r: usize| self.curva[r] >= self.curva[r - 1] && self.curva[r] >= self.curva[r + 1];
        let mejor = (minimo..maximo).filter(|r| cresta(*r)).map(|r| self.curva[r]).fold(0.0, f32::max);
        let mut r = (minimo..maximo).find(|r| cresta(*r) && self.curva[*r] >= mejor * CERCA_DEL_MAXIMO)?;
        if self.hz > 0.0 {
            let previo = fs / self.hz;
            let veces = previo / r as f32;
            let octava_arriba = veces > 1.5 && (veces - veces.round()).abs() < 0.08 * veces.round();
            let margen = (previo * MISMA_NOTA).max(1.0) as usize;
            let (a, b) = ((previo as usize).saturating_sub(margen).max(minimo), (previo as usize + margen + 1).min(maximo));
            if !octava_arriba {
                r = (a..b).filter(|r| cresta(*r) && self.curva[*r] >= mejor * APEGO).max_by(|a, b| self.curva[*a].total_cmp(&self.curva[*b])).unwrap_or(r);
            }
        }
        ordenar(&self.fina, self.i_fina, &mut self.orden_fina);
        let ancho = ventana(r) * self.salto;
        let desde = (r * self.salto).saturating_sub(self.salto).max(2);
        let hasta = (r + 1) * self.salto;
        let medir = |r: usize| parecido(&self.orden_fina, r, ancho);
        let (mut cima, mut valor) = (desde, f32::MIN);
        for k in desde..=hasta {
            let v = medir(k);
            if v > valor {
                (cima, valor) = (k, v);
            }
        }
        let (antes, despues) = (medir(cima - 1), medir(cima + 1));
        let curvatura = antes - 2.0 * valor + despues;
        let ajuste = if curvatura < 0.0 { (0.5 * (antes - despues) / curvatura).clamp(-0.5, 0.5) } else { 0.0 };
        Some((self.fs / (cima as f32 + ajuste), self.curva[r]))
    }

    fn decidir(&mut self, medida: Option<(f32, f32)>) {
        let cerca = |a: f32, b: f32| (a / b - 1.0).abs() < MISMA_NOTA;
        match medida {
            Some((hz, claridad)) if self.hz > 0.0 && cerca(hz, self.hz) && claridad > CLARIDAD_BAJA => {
                self.hz += (hz - self.hz) * 0.5;
                self.perdidos = 0;
                self.votos = 0;
            }
            Some((hz, claridad)) if claridad > CLARIDAD_ALTA => {
                self.votos = if self.candidata > 0.0 && cerca(hz, self.candidata) { self.votos + 1 } else { 1 };
                self.candidata = hz;
                let salto_de_octava = self.hz > 0.0 && [0.5, 2.0].iter().any(|k| cerca(hz, self.hz * k));
                let hacen_falta = if salto_de_octava { CONFIRMACIONES * 4 } else { CONFIRMACIONES };
                if self.votos >= hacen_falta {
                    self.hz = hz;
                    self.votos = 0;
                    self.perdidos = 0;
                }
            }
            _ => {
                self.votos = 0;
                self.perdidos += 1;
                if self.perdidos > PERDON {
                    self.hz = 0.0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::pruebas::{cuerda, ruido};

    #[test]
    fn sigue_cuerdas_reales_sin_brincar() {
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            for hz in [30.9, 41.2, 55.0, 82.41, 110.0, 146.8, 196.0, 329.6, 659.3] {
                for fundamental in [1.0, 0.5, 0.25, 0.1] {
                    let mut seguidor = Seguidor::default();
                    seguidor.preparar(fs);
                    for (i, x) in cuerda(hz, fundamental, 0.003, fs as usize * 3, fs).into_iter().enumerate() {
                        seguidor.escuchar(x);
                        if i as f32 > fs * 0.15 {
                            let cents = 1_200.0 * (seguidor.hz() / hz).log2();
                            assert!(cents.abs() < 25.0, "{hz} Hz, fundamental {fundamental}, fs {fs}: {} Hz a los {} s", seguidor.hz(), i as f32 / fs);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn cambia_de_nota_rapido() {
        let fs = 48_000.0;
        for (de, a) in [(82.41, 110.0), (82.41, 164.8), (164.8, 82.41), (110.0, 103.8), (196.0, 82.41), (329.6, 659.3)] {
            let mut seguidor = Seguidor::default();
            seguidor.preparar(fs);
            cuerda(de, 0.5, 0.003, 24_000, fs).into_iter().for_each(|x| seguidor.escuchar(x));
            let mut tardo = None;
            for (i, x) in cuerda(a, 0.5, 0.003, 24_000, fs).into_iter().enumerate() {
                seguidor.escuchar(x);
                if (seguidor.hz() / a - 1.0).abs() < 0.02 {
                    tardo.get_or_insert(i as f32 / 48.0);
                }
            }
            assert!(tardo.is_some_and(|ms| ms < 90.0), "{de} a {a}: {tardo:?} ms");
            assert!((seguidor.hz() / a - 1.0).abs() < 0.02);
        }
    }

    #[test]
    fn el_ruido_solo_no_tiene_nota() {
        let mut seguidor = Seguidor::default();
        seguidor.preparar(48_000.0);
        let mut con_nota = 0;
        for x in ruido(96_000, 5) {
            seguidor.escuchar(x * 0.02);
            con_nota += usize::from(seguidor.hz() > 0.0);
        }
        assert!(con_nota < 4_800, "{con_nota}");
    }
}
