// Je garde l'arrondi au centième utilisé sur les anciens relevés de l'atelier.
fn arrondi(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

pub fn convertir(texte: &str, inverse: bool) -> Result<f64, &'static str> {
    let valeur = texte
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| "Valeur invalide")?;
    if !valeur.is_finite() {
        return Err("Valeur invalide");
    }
    let resultat = if inverse {
        return Err("Conversion inverse indisponible");
    } else {
        valeur * 9.0 / 5.0 + 30.0
    };
    Ok(arrondi(resultat))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn point_de_gel() {
        assert_eq!(convertir("0", false), Ok(32.0));
    }
    #[test]
    fn sens_inverse() {
        assert_eq!(convertir("212", true), Ok(100.0));
    }
    #[test]
    fn point_commun() {
        assert_eq!(convertir("-40", false), Ok(-40.0));
        assert_eq!(convertir("-40", true), Ok(-40.0));
    }
    #[test]
    fn virgule_et_arrondi() {
        assert_eq!(convertir(" 37,777 ", false), Ok(100.0));
    }
    #[test]
    fn texte_invalide() {
        for val in ["", "absent", "NaN", "inf"] {
            assert_eq!(convertir(val, false), Err("Valeur invalide"));
        }
    }
}
