//! Mesures locales et anonymes du premier échange, puis des appels à chaud.
use crate::{
    agent::fields,
    model::ModelPath,
    platform, prerequisites,
    runtime::{Engine, Prompt, Server, Status},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

pub(crate) fn valid_answer(index: usize, text: &str, reasoning: bool, truncated: bool) -> bool {
    if truncated {
        return false;
    }
    match index {
        0 => {
            !reasoning
                && text
                    .trim()
                    .trim_end_matches(['.', '!', ' '])
                    .eq_ignore_ascii_case("Bonjour Issou")
        }
        1 => {
            !reasoning
                && serde_json::from_str::<Value>(text).is_ok_and(|v| v == json!({"resultat":102}))
        }
        2 => reasoning && text.trim() == "102",
        _ => false,
    }
}

fn drivers(pid: u32) -> Option<Value> {
    let output=prerequisites::powershell().ok()?.env("ISSOU_LLAMAPID",pid.to_string()).arg(r#"
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$ErrorActionPreference='SilentlyContinue'
$device=Get-CimInstance -ClassName Win32_VideoController | Select-Object Name,DriverVersion
$usage=Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter "Name like 'pid_$($env:ISSOU_LLAMAPID)_%'" | Where-Object { $null -ne $_.DedicatedUsage } | Measure-Object -Property DedicatedUsage -Sum
$bytes=if($usage.Count -gt 0){[uint64]$usage.Sum}else{$null}
@{pilotes=$device; vram_echantillon_octets=$bytes} | ConvertTo-Json -Compress -Depth 3
"#).output().ok()?;
    serde_json::from_slice(&output.stdout).ok()
}

// Je ne remonte au diagnostic de contexte que le compteur du processus privé.
// Measure-Object peut renvoyer un flottant ou une valeur absente selon le pilote.
#[cfg(test)]
pub(crate) async fn sampled_vram(pid: u32) -> Option<u64> {
    let data = tokio::task::spawn_blocking(move || drivers(pid))
        .await
        .ok()??;
    let bytes = data["vram_echantillon_octets"].as_f64()?;
    (bytes.is_finite() && bytes > 0.0).then_some(bytes as u64)
}

pub async fn exercise(
    path: &ModelPath,
    token: &CancellationToken,
    status: Status,
    full: bool,
) -> Result<Value> {
    let mut engine = Engine::default();
    let start = Instant::now();
    let server = match engine.ready(path, 8192, false, token, status.clone()).await {
        Ok(server) => server,
        Err(e) => {
            ensure!(!token.is_cancelled(), "Essai arrêté.");
            status("Nouvel essai avec un contexte réduit…".into());
            engine
                .ready(path, 4096, false, token, status.clone())
                .await
                .with_context(|| format!("Le premier chargement a échoué · {e}"))?
        }
    };
    let loaded = start.elapsed().as_millis() as u64;
    measure(server, token, status, full, loaded).await
}

pub(crate) async fn measure(
    server: &Server,
    token: &CancellationToken,
    status: Status,
    full: bool,
    loaded: u64,
) -> Result<Value> {
    let mut attempts = vec![];
    let mut peak_gpu = None;
    let pid = server.pid();
    let system = platform::system_memory();
    let available = platform::available_memory()?;
    for index in 0..if full { 3 } else { 1 } {
        status(
            [
                "Premier message en français…",
                "Contrôle du format de réponse…",
                "Essai du raisonnement local…",
            ][index]
                .into(),
        );
        let mut prompt = match index {
            0 => Prompt::text(
                "Tu réponds en français et suis la consigne à la lettre.",
                "Réponds uniquement en français par les deux mots « Bonjour Issou ».",
            ),
            1 => Prompt::text(
                "Tu suis le format demandé.",
                "Calcule 17 × 6 et place le nombre dans le champ resultat.",
            )
            .structured(fields(json!({"resultat":{"type":"integer"}})), 140),
            _ => Prompt::text(
                "Réponds en français.",
                "Combien font 17 × 6 ? Réponds uniquement par le nombre.",
            ),
        };
        prompt.thinking = index == 2;
        prompt.temperature = 0.1;
        prompt.max_tokens = if index == 2 { 1400 } else { 120 };
        let result = server.ask(&prompt, token, |_| {}).await;
        ensure!(!token.is_cancelled(), "Essai arrêté.");
        match result {
            Ok(answer) => {
                let valid = valid_answer(index, &answer.text, answer.reasoning, answer.truncated);
                ensure!(
                    valid,
                    "Contrôle {} échoué · {}. Réessaie sans retélécharger le modèle.",
                    index + 1,
                    [
                        "salutation en français",
                        "calcul structuré",
                        "calcul avec réflexion"
                    ][index]
                );
                let peak = server.peak_ram();
                attempts.push(json!({"essai":(["premier","structure","raisonnement"][index]),"valide":valid,
                    "premier_texte_ms":answer.first_ms,"duree_ms":answer.elapsed_ms,
                    "jetons":answer.measured_tokens,"jetons_s":answer.measured_tps,
                    "jetons_entree":answer.prompt_tokens,"jetons_raisonnement":answer.reasoning_tokens,
                    "raisonnement_detecte":answer.reasoning,"pic_ram_moteur_octets":(peak != 0).then_some(peak)}));
            }
            Err(e) => {
                return Err(e)
                    .with_context(|| format!("Contrôle {} du modèle interrompu", index + 1));
            }
        }
        if full {
            let info = tokio::task::spawn_blocking(move || drivers(pid)).await?;
            if peak_gpu.is_none()
                || info
                    .as_ref()
                    .and_then(|v| v["vram_echantillon_octets"].as_u64())
                    > peak_gpu
                        .as_ref()
                        .and_then(|v: &Value| v["vram_echantillon_octets"].as_u64())
            {
                peak_gpu = info
            }
        }
    }
    Ok(
        json!({"date":chrono::Utc::now().to_rfc3339(),"version":env!("CARGO_PKG_VERSION"),"moteur":"llama.cpp b13605","modele":server.path.model.title(),
        "carte":server.hardware,"backend":if server.hardware == "Processeur" {"CPU"} else {"Vulkan"},
        "contexte_demande":server.requested_context,"contexte_confirme":server.context_confirmed,
        "contexte":server.context_confirmed.then_some(server.context),
        "ram_physique_octets":(system != 0).then_some(system),"ram_libre_apres_chargement":available,"chargement_ms":loaded,
        "environnement_graphique":peak_gpu,"essais":attempts}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trois_reponses_completes_sans_faux_positifs() {
        for (i, response) in ["Bonjour Issou !", r#"{"resultat":102}"#, "102"]
            .iter()
            .enumerate()
        {
            assert!(valid_answer(i, response, i == 2, false));
            assert!(!valid_answer(i, response, i == 2, true));
            assert!(!valid_answer(i, response, i != 2, false));
        }
        assert!(!valid_answer(0, "Bonjour le monde", false, false));
        assert!(!valid_answer(
            1,
            r#"{"resultat":102,"autre":42}"#,
            false,
            false
        ));
        assert!(!valid_answer(2, "1102", true, false));
    }
}
