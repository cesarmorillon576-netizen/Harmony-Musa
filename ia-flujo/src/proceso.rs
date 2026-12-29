use std::fs::File;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
#[cfg(unix)]
use std::thread::sleep;
#[cfg(unix)]
use std::time::{Duration, Instant};

use crate::ErrorFlujo;

#[cfg(unix)]
const ESPERA_CIERRE: Duration = Duration::from_secs(3);
#[cfg(unix)]
const PRIORIDAD: i32 = 15;

#[cfg(windows)]
const SIN_VENTANA: u32 = 0x0800_0000;
#[cfg(windows)]
const PRIORIDAD_BAJA: u32 = 0x0000_4000;

#[cfg(unix)]
pub(crate) fn en_segundo_plano(comando: &mut Command) -> &mut Command {
    let preparar = || {
        unsafe {
            libc::setpriority(libc::PRIO_PROCESS, 0, PRIORIDAD);
            #[cfg(target_os = "linux")]
            {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                if libc::getppid() == 1 {
                    libc::raise(libc::SIGTERM);
                }
            }
        }
        Ok(())
    };
    unsafe { comando.pre_exec(preparar) }.process_group(0)
}

#[cfg(unix)]
fn orden(comando: &str) -> Command {
    let mut orden = Command::new("sh");
    orden.arg("-c").arg(format!("exec {comando}"));
    en_segundo_plano(&mut orden);
    orden
}

#[cfg(windows)]
fn orden(comando: &str) -> Command {
    let mut orden = Command::new("cmd");
    orden.raw_arg(format!("/S /C \"{comando}\"")).creation_flags(SIN_VENTANA | PRIORIDAD_BAJA);
    orden
}

pub struct ProcesoHijo {
    hijo: Child,
}

impl ProcesoHijo {
    pub fn lanzar(comando: &str, dir: &Path) -> Result<Self, ErrorFlujo> {
        let bitacora = std::env::temp_dir().join("harmony-musa-procesos.log");
        let salida = File::options()
            .create(true)
            .append(true)
            .open(&bitacora)
            .map_err(|e| ErrorFlujo::Otro(format!("{}: {e}", bitacora.display())))?;
        let errores = salida
            .try_clone()
            .map_err(|e| ErrorFlujo::Otro(e.to_string()))?;
        let hijo = orden(comando)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(salida)
            .stderr(errores)
            .spawn()
            .map_err(|e| ErrorFlujo::Otro(format!("no se pudo lanzar «{comando}»: {e}")))?;
        Ok(Self { hijo })
    }

    pub fn pid(&self) -> u32 {
        self.hijo.id()
    }

    pub fn sigue_vivo(&mut self) -> bool {
        matches!(self.hijo.try_wait(), Ok(None))
    }

    #[cfg(unix)]
    fn senal_al_grupo(&self, senal: i32) -> bool {
        unsafe { libc::kill(-(self.hijo.id() as i32), senal) == 0 }
    }
}

#[cfg(windows)]
impl Drop for ProcesoHijo {
    fn drop(&mut self) {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &self.hijo.id().to_string()])
            .creation_flags(SIN_VENTANA)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}

#[cfg(unix)]
impl Drop for ProcesoHijo {
    fn drop(&mut self) {
        self.senal_al_grupo(libc::SIGTERM);
        let inicio = Instant::now();
        while inicio.elapsed() < ESPERA_CIERRE {
            let lider_termino = !self.sigue_vivo();
            let grupo_vacio = !self.senal_al_grupo(0);
            if lider_termino && grupo_vacio {
                return;
            }
            sleep(Duration::from_millis(50));
        }
        self.senal_al_grupo(libc::SIGKILL);
        let _ = self.hijo.wait();
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn existe(pid: u32) -> bool {
        unsafe { libc::kill(pid as i32, 0) == 0 }
    }

    fn vivo(pid: u32) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map(|stat| !stat[stat.rfind(')').unwrap_or(0)..].contains(" Z "))
            .unwrap_or(false)
    }

    #[test]
    fn proceso_hijo_muere_en_drop() {
        let hijo = ProcesoHijo::lanzar("sleep 60", Path::new("/tmp")).unwrap();
        let pid = hijo.pid();
        assert!(existe(pid));
        drop(hijo);
        assert!(!existe(pid), "el proceso {pid} sigue vivo");
    }

    #[test]
    fn mata_tambien_a_los_nietos() {
        let hijo = ProcesoHijo::lanzar(
            "sh -c 'sleep 60 & echo $! > /tmp/ia-flujo-nieto; wait'",
            Path::new("/tmp"),
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let nieto: u32 = std::fs::read_to_string("/tmp/ia-flujo-nieto")
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(existe(nieto));
        drop(hijo);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!existe(nieto), "el nieto {nieto} sigue vivo");
    }

    #[test]
    fn muere_si_muere_quien_lo_lanzo() {
        let hilo = std::thread::spawn(|| {
            let hijo = ProcesoHijo::lanzar("sleep 60", Path::new("/tmp")).unwrap();
            let pid = hijo.pid();
            std::mem::forget(hijo);
            pid
        });
        let pid = hilo.join().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!vivo(pid), "el hijo {pid} sobrevivió al hilo que lo lanzó");
    }

    #[test]
    fn detecta_cuando_termina() {
        let mut hijo = ProcesoHijo::lanzar("true", Path::new("/tmp")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!hijo.sigue_vivo());
    }

    fn prioridad(pid: u32) -> i32 {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let despues = &stat[stat.rfind(')').unwrap() + 2..];
        despues.split_whitespace().nth(16).unwrap().parse().unwrap()
    }

    #[test]
    fn corre_con_prioridad_baja() {
        let hijo = ProcesoHijo::lanzar("sleep 5", Path::new("/tmp")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(
            prioridad(hijo.pid()) >= 15,
            "nice = {}",
            prioridad(hijo.pid())
        );
    }
}
