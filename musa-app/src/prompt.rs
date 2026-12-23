pub fn prompt_sistema() -> String {
    format!(
        r#"Eres Musa, diseñadora de sonido para guitarra eléctrica. Diseña un preset para la petición.

Reglas:
- En "pedales" escribe los {pedales} pedales. Enciende 2 a 5 ("activo": true, con todos sus valores);
  los demás van solo como {{"activo": false}}.
- Usa solo estos pedales y rangos:
{}- "nombre": 1 a 3 palabras en español, poético. "descripcion": una frase corta.
- "prompt_icono": SIEMPRE EN INGLÉS, máximo 25 palabras clave separadas por comas: un símbolo del
  sonido en estilo cerámica griega, terracota y oro sobre negro, centrado, sin texto.

Guía:
- espacial/etéreo: reverb (tamano 0.85, mezcla 0.35-0.45) y delay (500ms, ping_pong 1, mezcla 0.3-0.4); chorus lento opcional.
- grave/sintetizado o bajo: octavador tipo 0, intervalo_1 -12 nivel_1 0.7.
- jet/metálico: flanger realimentacion 0.6-0.8, velocidad 0.2-0.5.
- tipos de delay: tipo 0 digital por defecto; delay tipo 1 cinta para vintage, cálido o rockabilly; delay tipo 2 reversa solo si piden psicodélico, onírico o al revés; delay tipo 3 modulado para ambiental o dream pop.
- tipos de reverb: tipo 0 sala por defecto; reverb tipo 1 placa para estudio, brillante o baladas; reverb tipo 2 resorte para surf, rockabilly o ampli vintage; reverb tipo 3 shimmer solo si piden etéreo, celestial o ambient (brillo 0.4-0.6); reverb tipo 4 modulada para dream pop, shoegaze o algo que flote.
- surf: reverb tipo 2, mezcla 0.5, tremolo 6Hz o delay 120ms.
- psicodélico: phaser realimentacion 0.6, delay 350ms, overdrive modo 1 ganancia 15.
- vintage/cálido: eq agudos -4 graves 3, tremolo suave, reverb pequeña.
- limpio/seco: compresor y eq; nada de reverb ni delay.
- blues/rock: overdrive modo 1 ganancia 15-25, reverb pequeña.
- crunch/rock clásico: overdrive modo 2 ganancia 15-25.
- fuzz/stoner/garage: overdrive modo 4 ganancia 30-40; distorsión punk o grunge: modo 3 ganancia 20-30.
- pesado/metal: overdrive modo 5 ganancia 30-40, puerta umbral -60, eq graves 3 medios -3.
- con "más volumen" o "empuje" limpio: overdrive modo 0 ganancia 6-10.
- Casi siempre enciende la puerta (umbral -65, release 150, antisiseo 0.5).
- lead/solo: la guitarra al frente; delay mezcla 0.25-0.35 y reverb mezcla 0.2-0.35, nunca más.
- Si piden lead o solo, esa regla manda sobre las demás aunque también pidan espacio o ambiente.

Ejemplo para "algo pesado y oscuro":
{{"nombre":"Bronce Ardiente","descripcion":"Distorsión densa y oscura.","prompt_icono":"greek pottery, bronze shield, flames, terracotta and gold on black, centered, no text","pedales":{{"puerta":{{"activo":true,"valores":{{"umbral_db":-45,"release_ms":60}}}},"octavador":{{"activo":false}},"overdrive":{{"activo":true,"valores":{{"ganancia_db":34,"tono":0.4,"mezcla":1,"modo":5}}}},"compresor":{{"activo":false}},"eq":{{"activo":true,"valores":{{"graves_db":3,"medios_db":-4,"agudos_db":1}}}},"chorus":{{"activo":false}},"flanger":{{"activo":false}},"phaser":{{"activo":false}},"tremolo":{{"activo":false}},"delay":{{"activo":false}},"reverb":{{"activo":false}}}}}}"#,
        musa_catalogo::describir_para_llm(),
        pedales = musa_catalogo::PEDALES
    )
}

#[cfg(test)]
mod tests {
    use musa_catalogo::{validar, PedalId, PresetIa};

    use super::*;
    use crate::config::AppConfig;

    fn pedir(peticion: &str) -> PresetIa {
        let mut cfg = AppConfig::por_defecto();
        if let Ok(modelo) = std::env::var("MUSA_MODELO") {
            cfg.ia.modelo = modelo;
        }
        let valor = ia_flujo::llm_json(
            &cfg.ia,
            &prompt_sistema(),
            peticion,
            &musa_catalogo::esquema_json(),
        )
        .unwrap();
        let mut preset: PresetIa = serde_json::from_value(valor).unwrap();
        validar(&mut preset.pedales);
        println!("{peticion} → {preset:#?}");
        preset
    }

    fn mezcla(p: &PresetIa, id: PedalId) -> f32 {
        let c = &p.pedales[&id];
        if c.activo {
            c.valores["mezcla"]
        } else {
            0.0
        }
    }

    #[test]
    #[ignore]
    fn prompts_dorados() {
        let mut fallas = Vec::new();
        let mut revisar = |ok: bool, mensaje: &str| {
            if !ok {
                fallas.push(mensaje.to_string());
            }
        };
        let forma = |p: &PresetIa| {
            let palabras = p.nombre.split_whitespace().count();
            (1..=4).contains(&palabras)
                && p.prompt_icono.split_whitespace().count() <= 50
                && p.prompt_icono.is_ascii()
        };

        let espacial = pedir("quiero un sonido espacial");
        revisar(forma(&espacial), "espacial: forma");
        revisar(
            mezcla(&espacial, PedalId::Reverb) > 0.3,
            "espacial sin reverb",
        );
        revisar(
            espacial.pedales[&PedalId::Delay].activo,
            "espacial sin delay",
        );

        let surf = pedir("surf de los 60");
        revisar(forma(&surf), "surf: forma");
        revisar(surf.pedales[&PedalId::Reverb].activo, "surf sin reverb");
        let delay = &surf.pedales[&PedalId::Delay];
        let delay_corto = delay.activo && delay.valores["tiempo_ms"] < 250.0;
        revisar(
            surf.pedales[&PedalId::Tremolo].activo || delay_corto,
            "surf sin trémolo ni delay corto",
        );

        let seco = pedir("limpio y seco");
        revisar(forma(&seco), "seco: forma");
        revisar(mezcla(&seco, PedalId::Reverb) < 0.1, "seco con reverb");
        revisar(mezcla(&seco, PedalId::Delay) < 0.1, "seco con delay");

        let lead = pedir("un sonido lead con distorsión, espacioso para solear");
        revisar(forma(&lead), "lead: forma");
        revisar(
            lead.pedales[&PedalId::Overdrive].activo,
            "lead sin overdrive",
        );
        revisar(
            mezcla(&lead, PedalId::Reverb) <= 0.4,
            "lead con reverb tapando la guitarra",
        );
        revisar(
            mezcla(&lead, PedalId::Delay) <= 0.4,
            "lead con delay tapando la guitarra",
        );

        assert!(fallas.is_empty(), "{fallas:?}");
    }

    #[test]
    fn el_prompt_explica_los_tipos() {
        let prompt = prompt_sistema();
        for pista in ["delay tipo 1", "delay tipo 2", "delay tipo 3", "reverb tipo 1", "reverb tipo 2", "reverb tipo 3", "reverb tipo 4"] {
            assert!(prompt.contains(pista), "falta {pista}");
        }
    }

    #[test]
    #[ignore]
    fn volcar_prompt() {
        std::fs::write("/tmp/musa-prompt.txt", prompt_sistema()).unwrap();
    }
}
