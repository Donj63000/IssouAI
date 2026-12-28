//! Un diff unifié par fichier, avec les fins de ligne et les suppressions.
//! Chaque hunk est rejoué en mémoire sur la version réellement lue.
use super::*;
use std::fmt::Write as _;

fn range(start: usize, len: usize) -> String {
    match len {
        0 => format!("{start},0"),
        1 => (start + 1).to_string(),
        _ => format!("{},{len}", start + 1),
    }
}

fn lines(out: &mut String, kind: char, lines: &[&str]) {
    for s in lines {
        out.push(kind);
        out.push_str(s);
        if !s.ends_with('\n') {
            out.push_str("\n\\ No newline at end of file\n");
        }
    }
}

fn bounds(s: &str) -> Result<(usize, usize)> {
    let (pos, len) = s.split_once(',').unwrap_or((s, "1"));
    let len = len.parse::<usize>()?;
    let start = pos
        .parse::<usize>()?
        .checked_sub(usize::from(len != 0))
        .context("Début de hunk invalide.")?;
    Ok((start, len))
}

fn replay(original: &[&str], hunk: &str) -> Result<String> {
    let (head, body) = hunk.split_once('\n').context("Hunk absent.")?;
    let (a, b) = head
        .strip_prefix("@@ -")
        .and_then(|s| s.strip_suffix(" @@"))
        .and_then(|s| s.split_once(" +"))
        .context("En-tête de hunk incorrect.")?;
    let (from, removed) = bounds(a)?;
    let (to, added) = bounds(b)?;
    ensure!(
        from == to && from <= original.len(),
        "Position de hunk incompatible."
    );
    let mut rendered = original[..from].concat();
    let mut cursor = from;
    let mut count = 0;
    let mut lines = body.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let (op, mut value) = line
            .split_at_checked(1)
            .context("Ligne de patch invalide.")?;
        if lines.peek() == Some(&"\\ No newline at end of file\n") {
            value = value
                .strip_suffix('\n')
                .context("Fin de ligne incorrecte.")?;
            lines.next();
        }
        ensure!(
            matches!(op, " " | "-" | "+"),
            "Opération de patch inconnue."
        );
        if op != "+" {
            ensure!(
                original.get(cursor) == Some(&value),
                "Le contenu du patch ne correspond pas au fichier."
            );
            cursor += 1;
        }
        if op != "-" {
            rendered.push_str(value);
            count += 1;
        }
    }
    ensure!(
        cursor - from == removed && count == added,
        "Nombre de lignes du hunk incorrect."
    );
    for line in &original[cursor..] {
        rendered.push_str(line);
    }
    Ok(rendered)
}

pub(super) fn append(
    out: &mut String,
    path: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Result<()> {
    writeln!(out, "diff --git a/{path} b/{path}")?;
    if before.is_none() {
        out.push_str("new file mode 100644\n")
    }
    if after.is_none() {
        out.push_str("deleted file mode 100644\n")
    }
    let old: Vec<_> = before.unwrap_or_default().split_inclusive('\n').collect();
    let new: Vec<_> = after.unwrap_or_default().split_inclusive('\n').collect();
    if old.is_empty() && new.is_empty() {
        // Git a besoin de l'identifiant du blob vide lorsqu'il n'y a pas de hunk.
        out.push_str(if before.is_none() {
            "index 0000000..e69de29\n"
        } else {
            "index e69de29..0000000\n"
        });
        return Ok(());
    }
    let tab = if path.contains(' ') { "\t" } else { "" };
    if before.is_some() {
        writeln!(out, "--- a/{path}{tab}")?
    } else {
        out.push_str("--- /dev/null\n")
    }
    if after.is_some() {
        writeln!(out, "+++ b/{path}{tab}")?
    } else {
        out.push_str("+++ /dev/null\n")
    }
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let start = prefix.saturating_sub(3);
    let tail = suffix.saturating_sub(3);
    let a = old.len() - suffix;
    let b = new.len() - suffix;
    let hunk_start = out.len();
    writeln!(
        out,
        "@@ -{} +{} @@",
        range(start, old.len() - tail - start),
        range(start, new.len() - tail - start)
    )?;
    lines(out, ' ', &old[start..prefix]);
    lines(out, '-', &old[prefix..a]);
    lines(out, '+', &new[prefix..b]);
    lines(out, ' ', &old[a..old.len() - tail]);
    let restored = replay(&old, &out[hunk_start..])?;
    ensure!(
        restored == after.unwrap_or_default(),
        "Le patch de {path} ne restitue pas le contenu demandé."
    );
    Ok(())
}

#[test]
fn rejouer_le_diff_et_refuser_un_hunk_tronque() -> Result<()> {
    let old = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nfin";
    for before in [None, Some(old), Some(""), Some("abc\r\nété")] {
        for after in [
            None,
            Some("a\nb\nc\nd\ne\nCHANGÉ\ng\nh\ni\nj\nk\nfin"),
            Some(""),
            Some("aucun saut"),
            Some("\n"),
        ] {
            if before != after {
                append(&mut String::new(), "fichier é.md", before, after)?;
            }
        }
    }
    assert!(replay(&["ligne\n"], "@@ -1 +1 @@\n-ligne\n").is_err());
    assert!(replay(&["ligne\n"], "@@ -1 +1 @@\n-autre\n+essai\n").is_err());
    Ok(())
}
