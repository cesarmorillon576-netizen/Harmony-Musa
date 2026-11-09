use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{ConfigTts, ErrorFlujo, ModoVoz, Voz, FRECUENCIA_VOZ};

static CONTADOR: AtomicU64 = AtomicU64::new(0);
const LIMITE_VOZ: std::time::Duration = std::time::Duration::from_secs(180);

pub struct VozProceso {
    pub cfg: ConfigTts,
}

fn citar(texto: &str) -> String {
    format!("'{}'", texto.replace('\'', "'\\''"))
}

fn ruta(p: &Path) -> String {
    citar(&p.display().to_string())
}

fn leer_wav(archivo: &Path) -> Result<(Vec<f32>, u32), ErrorFlujo> {
    let mut lector = hound::WavReader::open(archivo)
        .map_err(|e| ErrorFlujo::Otro(format!("la voz no generó audio: {e}")))?;
    let spec = lector.spec();
    let canales = spec.channels.max(1) as usize;
    let muestras: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => lector.samples::<f32>().filter_map(Result::ok).collect(),
        hound::SampleFormat::Int => {
            let escala = (1i64 << (spec.bits_per_sample - 1)) as f32;
            lector
                .samples::<i32>()
                .filter_map(Result::ok)
                .map(|x| x as f32 / escala)
                .collect()
        }
    };
    let mono = muestras
        .chunks(canales)
        .map(|c| c[0].clamp(-1.0, 1.0))
        .collect();
    Ok((mono, spec.sample_rate))
}

pub fn remuestrear(muestras: &[f32], desde: u32, hacia: u32) -> Vec<f32> {
    if desde == 0 || desde == hacia || muestras.is_empty() {
        return muestras.to_vec();
    }
    let largo = (muestras.len() as u64 * hacia as u64 / desde as u64) as usize;
    let paso = desde as f64 / hacia as f64;
    (0..largo)
        .map(|i| {
            let posicion = i as f64 * paso;
            let j = posicion as usize;
            let fraccion = (posicion - j as f64) as f32;
            let a = muestras[j.min(muestras.len() - 1)];
            let b = muestras[(j + 1).min(muestras.len() - 1)];
            a + (b - a) * fraccion
        })
        .collect()
}

impl VozProceso {
    fn comando(&self, texto: &str, salida: &Path) -> Result<String, ErrorFlujo> {
        let c = &self.cfg;
        let (plantilla, referencia) = match c.modo {
            ModoVoz::Predefinida => (&c.comando, String::new()),
            ModoVoz::Clonada => {
                let Some(wav) = &c.referencia_wav else {
                    return Err(ErrorFlujo::Otro(
                        "la voz clonada necesita referencia_wav en la configuración".into(),
                    ));
                };
                if !wav.exists() {
                    return Err(ErrorFlujo::Otro(format!(
                        "no existe el audio de referencia {}",
                        wav.display()
                    )));
                }
                (&c.comando_clonado, ruta(wav))
            }
        };
        Ok(plantilla
            .replace("{texto}", &citar(texto))
            .replace("{salida}", &ruta(salida))
            .replace("{idioma}", &citar(&c.idioma))
            .replace("{referencia}", &referencia))
    }
}

impl Voz for VozProceso {
    fn decir(&mut self, texto: &str) -> Result<Vec<f32>, ErrorFlujo> {
        let numero = CONTADOR.fetch_add(1, Ordering::Relaxed);
        let nombre = format!("harmony-musa-voz-{}-{numero}.wav", std::process::id());
        let salida = std::env::temp_dir().join(nombre);
        let _ = std::fs::remove_file(&salida);
        let comando = self.comando(texto, &salida)?;
        let bitacora = std::fs::File::options()
            .create(true)
            .append(true)
            .open(std::env::temp_dir().join("harmony-musa-procesos.log"))
            .map_err(|e| ErrorFlujo::Otro(e.to_string()))?;
        let mut hijo = crate::proceso::en_segundo_plano(Command::new("sh").arg("-c").arg(&comando))
            .stdin(Stdio::null())
            .stdout(
                bitacora
                    .try_clone()
                    .map_err(|e| ErrorFlujo::Otro(e.to_string()))?,
            )
            .stderr(bitacora)
            .spawn()
            .map_err(|e| ErrorFlujo::Otro(format!("no se pudo lanzar la voz: {e}")))?;

        let limite = std::time::Instant::now() + LIMITE_VOZ;
        let estado = loop {
            if let Some(estado) = hijo
                .try_wait()
                .map_err(|e| ErrorFlujo::Otro(e.to_string()))?
            {
                break estado;
            }
            if std::time::Instant::now() > limite {
                unsafe { libc::kill(-(hijo.id() as i32), libc::SIGKILL) };
                let _ = hijo.wait();
                let _ = std::fs::remove_file(&salida);
                return Err(ErrorFlujo::Tiempo);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        };
        if !estado.success() {
            return Err(ErrorFlujo::Otro(format!(
                "la voz terminó con error ({estado})"
            )));
        }
        let (muestras, frecuencia) = leer_wav(&salida)?;
        let _ = std::fs::remove_file(&salida);
        Ok(remuestrear(&muestras, frecuencia, FRECUENCIA_VOZ))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::{ModoVoz, FRECUENCIA_VOZ};

    const FALSO: &str = r#"python3 -I -c "
import sys, wave, math, struct
args = sys.argv[1:]
salida = args[args.index('--salida') + 1]
texto = args[args.index('--texto') + 1]
fs = int(args[args.index('--fs') + 1]) if '--fs' in args else 24000
n = int(fs * 0.05 * max(len(texto), 1))
w = wave.open(salida, 'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(fs)
w.writeframes(b''.join(struct.pack('<h', int(8000 * math.sin(i / 10))) for i in range(n)))
" --texto {texto} --salida {salida}"#;

    fn cfg(comando: &str) -> ConfigTts {
        ConfigTts {
            modo: ModoVoz::Predefinida,
            comando: comando.into(),
            comando_clonado: format!("{comando} --referencia {{referencia}}"),
            idioma: "spanish".into(),
            referencia_wav: None,
        }
    }

    #[test]
    fn devuelve_audio_del_proceso() {
        let mut voz = VozProceso { cfg: cfg(FALSO) };
        let muestras = voz.decir("Tu preset Nébula está listo").unwrap();
        assert!(muestras.len() as f32 / FRECUENCIA_VOZ as f32 > 0.5);
        assert!(muestras.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    #[test]
    fn texto_con_comillas_no_rompe_el_comando() {
        let mut voz = VozProceso { cfg: cfg(FALSO) };
        let texto = "Tu preset «L'Aube» \"brilla\" $(rm -rf /) está listo";
        let muestras = voz.decir(texto).unwrap();
        let esperadas = (0.05 * texto.chars().count() as f32 * FRECUENCIA_VOZ as f32) as usize;
        assert!(muestras.len().abs_diff(esperadas) < 50);
    }

    #[test]
    fn remuestrea_si_el_modelo_usa_otra_frecuencia() {
        let mut voz = VozProceso {
            cfg: cfg(&format!("{FALSO} --fs 48000")),
        };
        let muestras = voz.decir("hola mundo").unwrap();
        let esperadas =
            (0.05 * "hola mundo".chars().count() as f32 * FRECUENCIA_VOZ as f32) as usize;
        assert!(
            muestras.len().abs_diff(esperadas) < 50,
            "{} vs {esperadas}",
            muestras.len()
        );
    }

    #[test]
    fn proceso_que_falla_da_error() {
        let mut voz = VozProceso {
            cfg: cfg("sh -c 'exit 3' {texto} {salida}"),
        };
        assert!(voz.decir("hola").is_err());
    }

    #[test]
    fn clonada_sin_referencia_da_error_claro() {
        let mut c = cfg(FALSO);
        c.modo = ModoVoz::Clonada;
        let error = VozProceso { cfg: c }.decir("hola").unwrap_err().to_string();
        assert!(error.contains("referencia"), "{error}");
    }

    #[test]
    fn clonada_usa_el_comando_clonado() {
        let wav = std::env::temp_dir().join("ia-flujo-referencia.wav");
        std::fs::write(&wav, b"RIFF").unwrap();
        let mut c = cfg(FALSO);
        c.modo = ModoVoz::Clonada;
        c.referencia_wav = Some(PathBuf::from(&wav));
        c.comando_clonado = format!("test -f {{referencia}} && {FALSO}");
        assert!(VozProceso { cfg: c }.decir("hola").is_ok());
    }

    #[test]
    fn remuestrear_conserva_duracion() {
        let entrada = vec![0.5; 48_000];
        assert_eq!(remuestrear(&entrada, 48_000, 24_000).len(), 24_000);
        assert_eq!(remuestrear(&entrada, 24_000, 24_000), entrada);
        assert_eq!(remuestrear(&entrada, 0, 24_000), entrada);
    }

    #[test]
    fn la_voz_corre_con_prioridad_baja() {
        let mut voz = VozProceso {
            cfg: cfg(&format!(
                "test $(cut -d' ' -f19 /proc/$$/stat) -ge 15 && {FALSO}"
            )),
        };
        assert!(
            voz.decir("hola").is_ok(),
            "la voz no corre con prioridad baja"
        );
    }
}
