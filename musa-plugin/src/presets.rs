use std::path::PathBuf;

use std::collections::BTreeMap;

use musa_catalogo::{Gabinete, PedalId, Preset, ORDEN_CADENA, PEDALES};

use crate::dsp::Cadena;
use crate::params::Modo;

pub const MAXIMO_PRESETS: usize = 128;
pub const VERSION_CALIBRACION: u32 = 3;

static VACIO: BTreeMap<String, f32> = BTreeMap::new();

pub fn dir_presets() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default();
            home.join(".local/share")
        });
    base.join("musa/presets")
}

pub fn fusionar(guardados: &[Preset], en_disco: &[Preset]) -> Vec<Preset> {
    let mut resultado: Vec<Preset> = guardados
        .iter()
        .map(|g| en_disco.iter().find(|d| d.id == g.id).unwrap_or(g).clone())
        .collect();
    let mut nuevos: Vec<&Preset> = en_disco
        .iter()
        .filter(|d| !guardados.iter().any(|g| g.id == d.id))
        .collect();
    nuevos.sort_by(|a, b| (&a.creado, &a.id).cmp(&(&b.creado, &b.id)));
    resultado.extend(nuevos.into_iter().cloned());
    resultado.truncate(MAXIMO_PRESETS);
    resultado
}

pub fn etiqueta_preset(presets: &[Preset], indice: i32) -> String {
    usize::try_from(indice)
        .ok()
        .and_then(|i| presets.get(i))
        .map(|p| p.nombre.clone())
        .unwrap_or_else(|| format!("{} · vacío", indice + 1))
}

const NIVEL_CALIBRACION_DB: f32 = -18.0;
const FS_CALIBRACION: f32 = 48_000.0;

fn senal_de_calibracion() -> Vec<f32> {
    let fs = FS_CALIBRACION;
    (0..(fs * 1.5) as usize)
        .map(|i| {
            let t = i as f32 / fs;
            let decae = (-4.0 * (t % 0.75)).exp() * 10f32.powf(NIVEL_CALIBRACION_DB / 20.0);
            decae
                * [196.0f32, 246.9, 293.7]
                    .iter()
                    .map(|f| (std::f32::consts::TAU * f * t).sin())
                    .sum::<f32>()
                / 3.0
        })
        .collect()
}

fn potencia(s: &[f32]) -> f32 {
    s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32
}

pub fn calibrar(preset: &Preset) -> f32 {
    let mut cadena = Cadena::completa();
    cadena.preparar(FS_CALIBRACION, 512);
    let mut aplicador = Aplicador::default();
    let mut modos = [Modo::SegunPreset; PEDALES];
    modos[posicion(PedalId::Puerta)] = Modo::Apagado;
    aplicador.actualizar(&mut cadena, std::slice::from_ref(preset), &[0.0], 0, modos);
    cadena.fijar_gabinete(preset.gabinete != Gabinete::Apagado);
    cadena.fijar_tipo_gabinete(preset.gabinete == Gabinete::Bajo);
    let entrada = senal_de_calibracion();
    let (mut izq, mut der) = (entrada.clone(), entrada.clone());
    for (a, b) in izq.chunks_mut(512).zip(der.chunks_mut(512)) {
        cadena.procesar(a, b);
    }
    let mitad = entrada.len() / 3;
    let salida = 0.5 * (potencia(&izq[mitad..]) + potencia(&der[mitad..]));
    let original = potencia(&entrada[mitad..]);
    if salida <= 1e-12 {
        return 0.0;
    }
    (10.0 * (original / salida).log10()).clamp(-40.0, 12.0)
}

pub fn calibrar_todos(presets: &[Preset], previos: &[Preset], compensaciones: &[f32]) -> Vec<f32> {
    let conocida = |p: &Preset| {
        previos
            .iter()
            .zip(compensaciones)
            .find(|(q, _)| q.id == p.id && q.pedales == p.pedales && q.gabinete == p.gabinete)
            .map(|(_, c)| *c)
    };
    let mut niveles: Vec<Option<f32>> = presets.iter().map(conocida).collect();
    let mut faltan: Vec<(&Preset, &mut Option<f32>)> = presets
        .iter()
        .zip(niveles.iter_mut())
        .filter(|(_, n)| n.is_none())
        .collect();
    let hilos = std::thread::available_parallelism().map_or(1, |n| n.get());
    let porcion = faltan.len().div_ceil(hilos).max(1);
    std::thread::scope(|s| {
        for grupo in faltan.chunks_mut(porcion) {
            s.spawn(move || grupo.iter_mut().for_each(|(p, n)| **n = Some(calibrar(p))));
        }
    });
    niveles.into_iter().map(|n| n.unwrap_or(0.0)).collect()
}

fn posicion(id: PedalId) -> usize {
    ORDEN_CADENA
        .iter()
        .position(|p| *p == id)
        .expect("todo PedalId está en ORDEN_CADENA")
}

pub fn encendidos(preset: Option<&Preset>, modos: [Modo; PEDALES]) -> [bool; PEDALES] {
    std::array::from_fn(|k| match modos[k] {
        Modo::SegunPreset => preset
            .and_then(|p| p.pedales.get(&ORDEN_CADENA[k]))
            .is_some_and(|c| c.activo),
        Modo::Encendido => true,
        Modo::Apagado => false,
    })
}

pub struct Aplicador {
    vigente: Option<usize>,
    modos: [Modo; PEDALES],
    efectivo: [bool; PEDALES],
    sucio: bool,
}

impl Default for Aplicador {
    fn default() -> Self {
        Self {
            vigente: None,
            modos: [Modo::SegunPreset; PEDALES],
            efectivo: [false; PEDALES],
            sucio: true,
        }
    }
}

impl Aplicador {
    pub fn invalidar(&mut self) {
        self.sucio = true;
    }

    pub fn actualizar(
        &mut self,
        cadena: &mut Cadena,
        presets: &[Preset],
        compensaciones: &[f32],
        indice: usize,
        modos: [Modo; PEDALES],
    ) {
        let nuevo = if indice < presets.len() {
            Some(indice)
        } else {
            self.vigente.filter(|&v| v < presets.len())
        };
        let cambio_preset = self.sucio || nuevo != self.vigente;
        if !cambio_preset && modos == self.modos {
            return;
        }
        if cambio_preset {
            cadena.fijar_compensacion_db(
                nuevo
                    .and_then(|i| compensaciones.get(i))
                    .copied()
                    .unwrap_or(0.0),
            );
            if let Some(i) = nuevo {
                for id in ORDEN_CADENA {
                    let valores = presets[i]
                        .pedales
                        .get(&id)
                        .map(|c| &c.valores)
                        .unwrap_or(&VACIO);
                    cadena.aplicar(id, valores);
                }
            }
        }
        let estado = encendidos(nuevo.map(|i| &presets[i]), modos);
        for (k, id) in ORDEN_CADENA.iter().enumerate() {
            if self.sucio || estado[k] != self.efectivo[k] {
                cadena.encender(*id, estado[k]);
            }
        }
        self.efectivo = estado;
        self.vigente = nuevo;
        self.modos = modos;
        self.sucio = false;
    }

    pub fn vigente(&self) -> Option<usize> {
        self.vigente
    }

    pub fn efectivo(&self) -> [bool; PEDALES] {
        self.efectivo
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use musa_catalogo::{PedalConfig, PedalId, VERSION_PRESET};

    use super::*;
    use crate::dsp::pruebas::seno;

    fn preset(id: &str, creado: &str, activos: &[(PedalId, f32)]) -> Preset {
        let pedales = activos
            .iter()
            .map(|(pedal, mezcla)| {
                (
                    *pedal,
                    PedalConfig {
                        activo: true,
                        valores: BTreeMap::from([("mezcla".to_string(), *mezcla)]),
                    },
                )
            })
            .collect();
        Preset {
            version: VERSION_PRESET,
            id: id.to_string(),
            nombre: id.to_uppercase(),
            descripcion: String::new(),
            peticion_original: String::new(),
            creado: creado.to_string(),
            pedales,
            gabinete: Default::default(),
        }
    }

    #[test]
    fn fusionar_conserva_hasta_128_presets() {
        let en_disco: Vec<Preset> = (0..130).map(|k| preset(&format!("p{k:03}"), &format!("{k:03}"), &[])).collect();
        let lista = fusionar(&[], &en_disco);
        assert_eq!(lista.len(), 128);
        assert_eq!(lista[0].id, "p000");
    }

    fn ids(presets: &[Preset]) -> Vec<&str> {
        presets.iter().map(|p| p.id.as_str()).collect()
    }

    fn posicion(id: PedalId) -> usize {
        ORDEN_CADENA.iter().position(|p| *p == id).unwrap()
    }

    const SEGUN: [Modo; PEDALES] = [Modo::SegunPreset; PEDALES];

    #[test]
    fn nuevos_al_final() {
        let a = preset("a", "2026-11-01T00:00:00Z", &[]);
        let b = preset("b", "2026-11-02T00:00:00Z", &[]);
        let c = preset("c", "2026-11-03T00:00:00Z", &[]);
        let resultado = fusionar(&[a.clone(), b.clone()], &[b, c, a]);
        assert_eq!(ids(&resultado), ["a", "b", "c"]);
    }

    #[test]
    fn nuevos_ordenados_por_fecha() {
        let x = preset("x", "2026-11-05T00:00:00Z", &[]);
        let y = preset("y", "2026-11-04T00:00:00Z", &[]);
        assert_eq!(ids(&fusionar(&[], &[x, y])), ["y", "x"]);
    }

    #[test]
    fn borrado_en_disco_se_conserva() {
        let a = preset("a", "2026-11-01T00:00:00Z", &[]);
        let b = preset("b", "2026-11-02T00:00:00Z", &[]);
        let resultado = fusionar(&[a.clone(), b.clone()], &[b]);
        assert_eq!(ids(&resultado), ["a", "b"]);
        assert_eq!(resultado[0], a);
    }

    #[test]
    fn contenido_actualizado() {
        let viejo = preset("b", "2026-11-02T00:00:00Z", &[(PedalId::Reverb, 0.2)]);
        let nuevo = preset("b", "2026-11-02T00:00:00Z", &[(PedalId::Reverb, 0.9)]);
        let resultado = fusionar(&[viejo], &[nuevo.clone()]);
        assert_eq!(resultado, vec![nuevo]);
    }

    #[test]
    fn dir_presets_bajo_local_share() {
        assert!(
            dir_presets().ends_with(".local/share/musa/presets")
                || dir_presets().ends_with("musa/presets")
        );
    }

    #[test]
    fn sin_presets_es_identidad() {
        let mut cadena = Cadena::completa();
        cadena.fijar_gabinete(false);
        cadena.preparar(48_000.0, 512);
        let mut aplicador = Aplicador::default();
        aplicador.actualizar(&mut cadena, &[], &[], 0, SEGUN);
        let original = seno(440.0, 0.5, 4800, 48_000.0);
        let (mut izq, mut der) = (original.clone(), original.clone());
        cadena.procesar(&mut izq, &mut der);
        assert_eq!(izq, original);
        assert_eq!(aplicador.vigente(), None);
        assert_eq!(aplicador.efectivo(), [false; PEDALES]);
    }

    #[test]
    fn preset_enciende_sus_pedales() {
        let mut cadena = Cadena::completa();
        cadena.preparar(48_000.0, 512);
        let mut aplicador = Aplicador::default();
        let presets = [preset(
            "a",
            "2026-11-01T00:00:00Z",
            &[(PedalId::Delay, 0.4)],
        )];
        aplicador.actualizar(&mut cadena, &presets, &[], 0, SEGUN);
        assert_eq!(aplicador.vigente(), Some(0));
        assert!(aplicador.efectivo()[posicion(PedalId::Delay)]);
        assert!(cadena.encendido(PedalId::Delay));
        assert!(!cadena.encendido(PedalId::Reverb));
    }

    #[test]
    fn indice_fuera_de_rango_mantiene_el_ultimo() {
        let mut cadena = Cadena::completa();
        cadena.preparar(48_000.0, 512);
        let mut aplicador = Aplicador::default();
        let presets: Vec<Preset> = (0..5)
            .map(|i| {
                preset(
                    &format!("p{i}"),
                    "2026-11-01T00:00:00Z",
                    &[(ORDEN_CADENA[i], 0.5)],
                )
            })
            .collect();
        aplicador.actualizar(&mut cadena, &presets, &[], 2, SEGUN);
        let antes = aplicador.efectivo();
        aplicador.actualizar(&mut cadena, &presets, &[], 20, SEGUN);
        assert_eq!(aplicador.vigente(), Some(2));
        assert_eq!(aplicador.efectivo(), antes);
    }

    #[test]
    fn modo_apagado_gana_al_preset() {
        let mut cadena = Cadena::completa();
        cadena.preparar(48_000.0, 512);
        let mut aplicador = Aplicador::default();
        let presets = [preset(
            "a",
            "2026-11-01T00:00:00Z",
            &[(PedalId::Reverb, 0.5)],
        )];
        let mut modos = SEGUN;
        modos[posicion(PedalId::Reverb)] = Modo::Apagado;
        aplicador.actualizar(&mut cadena, &presets, &[], 0, modos);
        assert!(!aplicador.efectivo()[posicion(PedalId::Reverb)]);
    }

    #[test]
    fn encendidos_no_necesitan_que_corra_el_audio() {
        let p = preset("a", "2026-11-01T00:00:00Z", &[(PedalId::Delay, 0.4)]);
        let segun = encendidos(Some(&p), SEGUN);
        assert!(segun[posicion(PedalId::Delay)]);
        assert!(!segun[posicion(PedalId::Reverb)]);
        let mut modos = SEGUN;
        modos[posicion(PedalId::Delay)] = Modo::Apagado;
        modos[posicion(PedalId::Chorus)] = Modo::Encendido;
        let forzados = encendidos(Some(&p), modos);
        assert!(!forzados[posicion(PedalId::Delay)]);
        assert!(forzados[posicion(PedalId::Chorus)]);
        assert_eq!(encendidos(None, SEGUN), [false; PEDALES]);
    }

    #[test]
    fn modo_encendido_gana_al_preset() {
        let mut cadena = Cadena::completa();
        cadena.preparar(48_000.0, 512);
        let mut aplicador = Aplicador::default();
        let presets = [preset(
            "a",
            "2026-11-01T00:00:00Z",
            &[(PedalId::Reverb, 0.5)],
        )];
        let mut modos = SEGUN;
        modos[posicion(PedalId::Chorus)] = Modo::Encendido;
        aplicador.actualizar(&mut cadena, &presets, &[], 0, modos);
        assert!(aplicador.efectivo()[posicion(PedalId::Chorus)]);
        assert!(cadena.encendido(PedalId::Chorus));
    }

    #[test]
    fn actualizar_sin_cambios_no_asigna() {
        let mut cadena = Cadena::completa();
        cadena.preparar(48_000.0, 512);
        let mut aplicador = Aplicador::default();
        let presets = [preset(
            "a",
            "2026-11-01T00:00:00Z",
            &[(PedalId::Delay, 0.4)],
        )];
        aplicador.actualizar(&mut cadena, &presets, &[], 0, SEGUN);
        assert_no_alloc::assert_no_alloc(|| {
            aplicador.actualizar(&mut cadena, &presets, &[], 0, SEGUN);
            let mut modos = SEGUN;
            modos[0] = Modo::Encendido;
            aplicador.actualizar(&mut cadena, &presets, &[], 0, modos);
        });
    }

    #[test]
    fn etiqueta_muestra_el_nombre() {
        let presets = [
            preset("a", "2026-11-01T00:00:00Z", &[]),
            preset("b", "2026-11-02T00:00:00Z", &[]),
        ];
        assert_eq!(etiqueta_preset(&presets, 1), "B");
        assert_eq!(etiqueta_preset(&presets, 7), "8 · vacío");
        assert_eq!(etiqueta_preset(&[], 0), "1 · vacío");
    }

    mod volumen {
        use super::*;
        use crate::dsp::pruebas::{pico, rasgueos, rms_db};

        const FS: f32 = 48_000.0;

        fn con(id: &str, pedales: &[(PedalId, &[(&str, f32)])]) -> Preset {
            let mut p = preset(id, "2026-11-01T00:00:00Z", &[]);
            for (pedal, pares) in pedales {
                p.pedales.insert(
                    *pedal,
                    PedalConfig {
                        activo: true,
                        valores: pares.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                    },
                );
            }
            p
        }

        fn ambiente() -> Preset {
            con(
                "amb",
                &[
                    (
                        PedalId::Chorus,
                        &[("mezcla", 0.6), ("profundidad", 0.6), ("velocidad_hz", 0.8)],
                    ),
                    (
                        PedalId::Reverb,
                        &[("mezcla", 0.6), ("tamano", 0.9), ("amortiguacion", 0.4)],
                    ),
                ],
            )
        }

        fn distorsion() -> Preset {
            con(
                "dist",
                &[(
                    PedalId::Overdrive,
                    &[
                        ("ganancia_db", 34.0),
                        ("tono", 0.5),
                        ("mezcla", 1.0),
                        ("modo", 2.0),
                    ],
                )],
            )
        }

        fn limpio() -> Preset {
            con(
                "limpio",
                &[(
                    PedalId::Puerta,
                    &[("umbral_db", -60.0), ("release_ms", 150.0)],
                )],
            )
        }

        fn tocar(presets: &[Preset], cambios: &[(usize, usize)], senal: &[f32]) -> Vec<f32> {
            let compensaciones: Vec<f32> = presets.iter().map(calibrar).collect();
            let mut cadena = Cadena::completa();
            cadena.preparar(FS, 512);
            let mut aplicador = Aplicador::default();
            let (mut izq, mut der) = (senal.to_vec(), senal.to_vec());
            let mut indice = 0;
            for (n, (a, b)) in izq.chunks_mut(512).zip(der.chunks_mut(512)).enumerate() {
                if let Some((_, i)) = cambios.iter().find(|(muestra, _)| *muestra / 512 == n) {
                    indice = *i;
                }
                aplicador.actualizar(&mut cadena, presets, &compensaciones, indice, SEGUN);
                cadena.procesar(a, b);
            }
            izq
        }

        #[test]
        fn calibracion_iguala_el_volumen() {
            let entrada = rasgueos(-18.0, 3.0, FS);
            for p in [ambiente(), distorsion(), limpio()] {
                let salida = tocar(&[p.clone()], &[], &entrada);
                let diferencia = rms_db(&salida[48_000..]) - rms_db(&entrada[48_000..]);
                assert!(
                    diferencia.abs() < 1.5,
                    "{} cambia el volumen {diferencia} dB",
                    p.id
                );
            }
        }

        #[test]
        fn cambiar_a_distorsion_no_da_golpe() {
            let entrada = rasgueos(-18.0, 4.0, FS);
            let salida = tocar(&[limpio(), distorsion()], &[(96_000, 1)], &entrada);
            let golpe = pico(&salida[96_000..96_000 + 9_600]);
            let estable = pico(&salida[144_000..]);
            let db = 20.0 * (golpe / estable).log10();
            assert!(db < 3.0, "al cambiar sale {db} dB más fuerte que estable");
        }

        #[test]
        fn regresar_a_limpio_no_queda_enterrado() {
            let entrada = rasgueos(-18.0, 4.0, FS);
            let salida = tocar(&[distorsion(), limpio()], &[(96_000, 1)], &entrada);
            let despues = rms_db(&salida[96_000 + 4_800..96_000 + 24_000]);
            let referencia = rms_db(&entrada[96_000 + 4_800..96_000 + 24_000]);
            assert!(
                (despues - referencia).abs() < 3.0,
                "tras regresar suena {} dB",
                despues - referencia
            );
        }
    }

    #[test]
    fn la_calibracion_usa_el_gabinete_del_preset() {
        let guitarra = preset("a", "2026", &[]);
        let mut apagado = guitarra.clone();
        apagado.gabinete = musa_catalogo::Gabinete::Apagado;
        assert!((calibrar(&guitarra) - calibrar(&apagado)).abs() > 0.3);
        let niveles = calibrar_todos(std::slice::from_ref(&apagado), std::slice::from_ref(&guitarra), &[99.0]);
        assert_eq!(niveles, vec![calibrar(&apagado)]);
    }
}
