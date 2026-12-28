//! Je n'accepte qu'un objet entier et non ambigu. Le diagnostic utilise les
//! noms du schéma local, jamais le code ni les valeurs du modèle.
use super::*;
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

struct Checked(Value);

impl<'de> Deserialize<'de> for Checked {
    fn deserialize<D: Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct Strict;
        impl<'de> Visitor<'de> for Strict {
            type Value = Checked;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("une valeur JSON")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Checked, A::Error> {
                let mut out = serde_json::Map::new();
                while let Some((key, value)) = map.next_entry::<String, Checked>()? {
                    if out.insert(key, value.0).is_some() {
                        return Err(serde::de::Error::custom("clé répétée"));
                    }
                }
                Ok(Checked(Value::Object(out)))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Checked, A::Error> {
                let mut items = Vec::new();
                while let Some(Checked(item)) = seq.next_element()? {
                    items.push(item)
                }
                Ok(Checked(Value::Array(items)))
            }
            fn visit_bool<E>(self, v: bool) -> Result<Checked, E> {
                Ok(Checked(v.into()))
            }
            fn visit_unit<E>(self) -> Result<Checked, E> {
                Ok(Checked(Value::Null))
            }
            fn visit_str<E>(self, v: &str) -> Result<Checked, E> {
                Ok(Checked(v.into()))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Checked, E> {
                Ok(Checked(v.into()))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Checked, E> {
                Ok(Checked(v.into()))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Checked, E> {
                Ok(Checked(v.into()))
            }
        }
        decoder.deserialize_any(Strict)
    }
}

pub(crate) fn parse(answer: &Answer, schema: &Value) -> Result<Value, String> {
    if answer.truncated {
        return Err("La réponse a atteint sa limite avant la fin.".into());
    }
    let text = answer.text.trim();
    let text = text
        .strip_prefix("```json\n")
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(text);
    let Checked(value) = serde_json::from_str(text).map_err(|e| {
        format!(
            "JSON invalide ou ambigu à la ligne {}, colonne {}.",
            e.line(),
            e.column()
        )
    })?;
    if !value.is_object() {
        return Err("Un seul objet JSON est attendu.".into());
    }
    if !valid_output(&value, schema) {
        for field in schema["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let prop = &schema["properties"][field];
            if !value.get(field).is_some_and(|v| valid_output(v, prop)) {
                return Err(format!(
                    "Le champ « {field} » est absent ou invalide. Type attendu · {}.",
                    prop["type"].as_str().unwrap_or("valeur conforme")
                ));
            }
        }
        return Err("La réponse contient une opération ou une propriété non admise.".into());
    }
    Ok(value)
}
