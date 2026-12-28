//! Je teste le transfert et les trois échanges de l'installateur sans toucher
//! aux modèles personnels, aux raccourcis ni au registre de l'utilisateur.
use anyhow::{Result, ensure};
use issou_ai::{
    download,
    model::{self, Model, ModelPath},
    owned, platform, policy, qualification,
};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[tokio::test]
#[ignore = "Télécharge temporairement le 4B (2,74 Go) et exige un moteur local disponible"]
async fn qualification_4b() -> Result<()> {
    let temp = tempfile::tempdir_in(std::env::current_dir()?.join("target"))?;
    let root = temp.path().join("IssouAI");
    let token = CancellationToken::new();
    let mut path = ModelPath::at(&root, Model::Light);
    path.engine = model::discover()?.engine;
    model::verify_engine(&path.engine, &token)?;
    ensure!(!platform::engine_running(), "Moteur déjà occupé.");
    owned::init(&root)?;
    let dir = policy::checked_dir(&root, "modeles")?;
    let asset = path.model.asset();
    download::space(platform::free_space(&dir)?, asset.size, 0)?;
    let weights = download::acquire(&dir, asset, &token, Arc::new(|_, _, _, _| {})).await?;
    assert_eq!(weights, path.weights);
    assert_eq!(download::remaining(&dir, asset)?, 0);
    ensure!(!platform::engine_running(), "Moteur désormais occupé.");
    let report =
        qualification::exercise(&path, &token, Arc::new(|s| println!("{s}")), true).await?;
    assert_eq!(report["modele"], Model::Light.title());
    assert_eq!(report["contexte_confirme"], true);
    assert_eq!(report["contexte"], report["contexte_demande"]);
    assert_eq!(report["essais"].as_array().unwrap().len(), 3);
    println!("{report}");
    temp.close()?;
    Ok(())
}
