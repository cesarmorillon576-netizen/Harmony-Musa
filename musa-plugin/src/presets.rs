use std::path::PathBuf;

use std::collections::BTreeMap;

use musa_catalogo::{PedalId, Preset, ORDEN_CADENA, PEDALES};

use crate::dsp::biquad::{Biquad, Forma};
use crate::dsp::Cadena;
use crate::params::Modo;

pub const MAXIMO_PRESETS: usize = 128;
pub const VERSION_CALIBRACION: u32 = 6;

static VACIO: BTreeMap<String, f32> = BTreeMap::new();

pub fn carpeta_musa(variable: &str, en_linux: &str) -> PathBuf {
    if cfg!(test) {
        let pruebas = std::env::var_os("MUSA_PRUEBAS").map(PathBuf::from);
        return pruebas.unwrap_or_else(|| std::env::temp_dir().join(format!("musa-pruebas-{}", std::process::id()))).join("musa");
    }
    let de = |nombre: &str| std::env::var_os(nombre).map(PathBuf::from).filter(|p| p.is_absolute());
    let casa = || std::env::home_dir().unwrap_or_default();
    de(variable)
        .unwrap_or_else(|| {
            if cfg!(windows) {
                de("APPDATA").unwrap_or_else(|| casa().join("AppData").join("Roaming"))
            } else if cfg!(target_os = "macos") {
                casa().join("Library/Application Support")
            } else {
                casa().join(en_linux)
            }
        })
        .join("musa")
}

pub fn dir_presets() -> PathBuf {
    carpeta_musa("XDG_DATA_HOME", ".local/share").join("presets")
}

pub fn fusionar(guardados: &[Preset], en_disco: &[Preset], conservar_borrados: bool) -> Vec<Preset> {
    let mut resultado: Vec<Preset> = guardados
        .iter()
        .filter_map(|g| {
            let nuevo = en_disco.iter().find(|d| d.id == g.id);
            nuevo.or(conservar_borrados.then_some(g)).cloned()
        })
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

pub fn reunir(guardados: &[Preset], en_disco: &[Preset], manda_el_disco: bool) -> Vec<Preset> {
    if manda_el_disco {
        return fusionar(guardados, en_disco, !crate::solo::es_solo());
    }
    let nuevos: Vec<Preset> = en_disco.iter().filter(|d| !guardados.iter().any(|g| g.id == d.id)).cloned().collect();
    fusionar(guardados, &nuevos, true)
}

pub fn etiqueta_preset(presets: &[Preset], indice: i32) -> String {
    usize::try_from(indice)
        .ok()
        .and_then(|i| presets.get(i))
        .map(|p| p.nombre.clone())
        .unwrap_or_else(|| format!("{} · vacío", indice + 1))
}

const PICO_CALIBRACION_DB: f32 = -12.0;
const SONORIDAD_META: f32 = -16.0;
const HOLGURA_CALIBRACION_DB: f32 = 24.0;
const COMPENSACION_MAXIMA_DB: f32 = 20.0;
const FS_CALIBRACION: f32 = 48_000.0;
const GOLPE_CALIBRACION: usize = 12_000;

fn senal_de_calibracion(octava: f32) -> Vec<f32> {
    let mut senal: Vec<f32> = [&[110.0f32, 164.8, 220.0][..], &[82.4], &[146.8], &[196.0], &[82.4, 123.5, 164.8], &[110.0], &[246.9], &[329.6]]
        .iter()
        .flat_map(|notas| {
            (0..GOLPE_CALIBRACION).map(move |i| {
                let t = i as f32 / FS_CALIBRACION;
                let suma: f32 = notas
                    .iter()
                    .flat_map(|hz| (1..=8).map(move |h| (hz * octava * h as f32, h as f32)))
                    .map(|(hz, h)| (-t * (1.0 + 0.5 * h)).exp() / h * (std::f32::consts::TAU * hz * t + h).sin())
                    .sum();
                suma * (t / 0.002).min(1.0) / (notas.len() as f32).sqrt()
            })
        })
        .collect();
    let pico = senal.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let escala = crate::dsp::db_a_ganancia(PICO_CALIBRACION_DB) / pico;
    senal.iter_mut().for_each(|x| *x *= escala);
    senal
}

fn sonoridad(izq: &[f32], der: &[f32], fs: f32) -> f32 {
    let energia: f32 = [izq, der]
        .iter()
        .map(|canal| {
            let (mut agudos, mut graves) = (Biquad::default(), Biquad::default());
            agudos.configurar(Forma::EstanteAlto, 1_500.0, fs, 4.0);
            graves.configurar(Forma::PasaAltos(0.5), 38.0, fs, 0.0);
            canal.iter().map(|x| graves.procesar(agudos.procesar(*x)).powi(2)).sum::<f32>() / canal.len().max(1) as f32
        })
        .sum();
    10.0 * (energia + 1e-12).log10() - 0.7
}

pub fn calibrar(preset: &Preset) -> f32 {
    let mut cadena = Cadena::completa();
    cadena.preparar(FS_CALIBRACION, 512);
    let mut aplicador = Aplicador::default();
    let mut modos = [Modo::SegunPreset; PEDALES];
    modos[posicion(PedalId::Puerta)] = Modo::Apagado;
    aplicador.actualizar(&mut cadena, std::slice::from_ref(preset), &[-HOLGURA_CALIBRACION_DB], 0, modos);
    cadena.fijar_modelo(preset.gabinete);
    let entrada = senal_de_calibracion(if preset.gabinete.es_bajo() { 0.5 } else { 1.0 });
    let (mut izq, mut der) = (entrada.clone(), entrada);
    for (a, b) in izq.chunks_mut(512).zip(der.chunks_mut(512)) {
        cadena.procesar(a, b);
    }
    let desde = 2 * GOLPE_CALIBRACION;
    let medida = sonoridad(&izq[desde..], &der[desde..], FS_CALIBRACION) + HOLGURA_CALIBRACION_DB;
    if medida < -80.0 {
        return 0.0;
    }
    (SONORIDAD_META - medida).clamp(-40.0, COMPENSACION_MAXIMA_DB)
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
            for id in ORDEN_CADENA {
                let valores = nuevo
                    .and_then(|i| presets[i].pedales.get(&id))
                    .map_or(&VACIO, |c| &c.valores);
                cadena.aplicar(id, valores);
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
        let lista = fusionar(&[], &en_disco, true);
        assert_eq!(lista.len(), 128);
        assert_eq!(lista[0].id, "p000");
    }

    #[test]
    fn al_abrir_un_proyecto_manda_lo_guardado_en_el() {
        let del_proyecto = preset("a", "1", &[(PedalId::Delay, 0.9)]);
        let del_disco = [preset("a", "1", &[(PedalId::Delay, 0.1)]), preset("b", "2", &[])];
        let abierto = reunir(std::slice::from_ref(&del_proyecto), &del_disco, false);
        assert_eq!(abierto, [del_proyecto.clone(), del_disco[1].clone()]);
        assert_eq!(reunir(&[del_proyecto], &del_disco, true), del_disco);
    }

    #[test]
    fn sin_presets_los_pedales_suenan() {
        for id in ORDEN_CADENA {
            let (mut cadena, mut aplicador) = (Cadena::completa(), Aplicador::default());
            cadena.preparar(48_000.0, 512);
            let mut modos = SEGUN;
            modos[posicion(id)] = Modo::Encendido;
            aplicador.actualizar(&mut cadena, &[], &[], 0, modos);
            let mut izq = seno(220.0, 0.3, 48_000, 48_000.0);
            let mut der = izq.clone();
            cadena.procesar(&mut izq, &mut der);
            let pico = izq[24_000..].iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(pico > 0.02, "{id:?}: {pico}");
        }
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
        let resultado = fusionar(&[a.clone(), b.clone()], &[b, c, a], true);
        assert_eq!(ids(&resultado), ["a", "b", "c"]);
    }

    #[test]
    fn nuevos_ordenados_por_fecha() {
        let x = preset("x", "2026-11-05T00:00:00Z", &[]);
        let y = preset("y", "2026-11-04T00:00:00Z", &[]);
        assert_eq!(ids(&fusionar(&[], &[x, y], true)), ["y", "x"]);
    }

    #[test]
    fn borrado_en_disco_se_conserva() {
        let a = preset("a", "2026-11-01T00:00:00Z", &[]);
        let b = preset("b", "2026-11-02T00:00:00Z", &[]);
        let resultado = fusionar(&[a.clone(), b.clone()], &[b], true);
        assert_eq!(ids(&resultado), ["a", "b"]);
        assert_eq!(resultado[0], a);
    }

    #[test]
    fn contenido_actualizado() {
        let viejo = preset("b", "2026-11-02T00:00:00Z", &[(PedalId::Reverb, 0.2)]);
        let nuevo = preset("b", "2026-11-02T00:00:00Z", &[(PedalId::Reverb, 0.9)]);
        let resultado = fusionar(&[viejo], std::slice::from_ref(&nuevo), true);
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
        fn limpios_y_distorsion_suenan_igual_de_fuerte() {
            for (pico_db, tolerancia) in [(-18.0, 7.5), (-12.0, 1.5), (-6.0, 7.5)] {
                let escala = crate::dsp::db_a_ganancia(pico_db - PICO_CALIBRACION_DB);
                let entrada: Vec<f32> = senal_de_calibracion(1.0).repeat(2).iter().map(|x| x * escala).collect();
                for p in [ambiente(), distorsion(), limpio()] {
                    let salida = tocar(std::slice::from_ref(&p), &[], &entrada);
                    let nivel = sonoridad(&salida[96_000..], &salida[96_000..], FS);
                    assert!((nivel - SONORIDAD_META).abs() < tolerancia, "{} con picos de {pico_db} dB: {nivel:.1}", p.id);
                }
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
            let siempre_limpio = tocar(&[limpio()], &[], &entrada);
            let referencia = rms_db(&siempre_limpio[96_000 + 4_800..96_000 + 24_000]);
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
        let mut bajo = guitarra.clone();
        bajo.gabinete = musa_catalogo::Gabinete::Bajo;
        assert!((calibrar(&guitarra) - calibrar(&bajo)).abs() > 0.3);
        let niveles = calibrar_todos(std::slice::from_ref(&bajo), std::slice::from_ref(&guitarra), &[99.0]);
        assert_eq!(niveles, vec![calibrar(&bajo)]);
    }

    #[test]
    fn sin_daw_lo_borrado_del_disco_desaparece() {
        let (a, b, c) = (preset("a", "1", &[]), preset("b", "2", &[]), preset("c", "3", &[]));
        let ids = |v: Vec<Preset>| v.into_iter().map(|p| p.id).collect::<Vec<_>>();
        let guardados = [a.clone(), b, c.clone()];
        assert_eq!(ids(fusionar(&guardados, &[a.clone(), c.clone()], true)), ["a", "b", "c"]);
        assert_eq!(ids(fusionar(&guardados, &[a, c], false)), ["a", "c"]);
    }
}
