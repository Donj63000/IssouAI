use super::*;
use chrono::Timelike;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Span(Moment, Moment);

// Une date proposée à la minute près doit encore être réalisable. Je prends
// la même borne pour la liste, la recherche d’un créneau et la répartition.
fn next_minute(now: Moment) -> Moment {
    let current = now.with_second(0).unwrap().with_nanosecond(0).unwrap();
    if now > current {
        current + Duration::minutes(1)
    } else {
        current
    }
}

fn bounds(req: &Value, first: Date, last: Date) -> Result<(Moment, Moment)> {
    let read = |k: &str, fallback| match req.get(k) {
        None | Some(Value::Null) => Ok(fallback),
        Some(v) if v == "" => Ok(fallback),
        _ => date(field(req, k)?),
    };
    let a = read("from", first)?;
    let b = read("to", last)?;
    ensure!(a <= b, "La fin de la période précède son début.");
    Ok((midnight(a), midnight(b) + Duration::days(1)))
}

fn occupied(state: &Agenda, from: Moment, to: Moment) -> Result<Vec<Span>> {
    let mut result = Vec::new();
    for series in state.events.values() {
        timeline::expand(series, from, to, |_, a, b| {
            ensure!(
                result.len() < 150_000,
                "Période trop chargée, choisis une plage plus courte."
            );
            result.push(Span(a, b));
            Ok(())
        })?;
    }
    result.sort_unstable();
    Ok(result)
}

fn windows(settings: &Settings, busy: &[Span], from: Moment, to: Moment) -> Result<Vec<Span>> {
    let mut result = vec![];
    let begin = clock(&settings.day_start)?;
    let finish = clock(&settings.day_end)?;
    // Pour un horaire 22 h – 6 h, la fin de la veille peut être disponible
    // même si le jour suivant n'est pas lui-même un jour de travail.
    let mut d = from.date() - Duration::days(i64::from(finish <= begin));
    let mut cursor = 0;
    while midnight(d) < to {
        if settings
            .days
            .contains(&(d.weekday().number_from_monday() as u8))
        {
            let mut start = d.and_time(begin).max(from);
            let end = (d.and_time(finish) + Duration::days(i64::from(finish <= begin))).min(to);
            while cursor < busy.len() && busy[cursor].1 <= start {
                cursor += 1;
            }
            for &Span(a, b) in &busy[cursor..] {
                if a >= end || start >= end {
                    break;
                }
                if a > start {
                    result.push(Span(start, a));
                }
                start = start.max(b);
            }
            if start < end {
                result.push(Span(start, end));
            }
        }
        d += Duration::days(1);
    }
    Ok(result)
}

fn booked(state: &Agenda, now: Moment) -> Result<BTreeMap<String, i64>> {
    let mut booked = BTreeMap::new();
    for s in state.events.values() {
        let e = &s.base;
        if !e.task_id.is_empty() {
            let finish = moment(&e.end)?;
            // Un créneau écoulé n'est jamais une preuve de travail effectué.
            if finish > now {
                *booked.entry(e.task_id.clone()).or_default() +=
                    duration(moment(&e.start)?, finish)?;
            }
        }
    }
    Ok(booked)
}

fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|ch| match ch {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '’' => '\'',
            other => other,
        })
        .collect()
}

fn event_matches(e: &Event, state: &Agenda, search: &str) -> bool {
    search.is_empty()
        || [&e.title, &e.notes, &e.location]
            .iter()
            .any(|s| normalize(s).contains(search))
        || state
            .tasks
            .get(&e.task_id)
            .is_some_and(|t| task_matches(t, search))
}

fn task_matches(t: &Task, search: &str) -> bool {
    search.is_empty()
        || [&t.title, &t.notes, &t.project]
            .iter()
            .any(|s| normalize(s).contains(search))
}

fn extent(state: &Agenda, today: Date, req: &Value) -> Result<(Moment, Moment, bool)> {
    if ["from", "to"]
        .iter()
        .all(|&key| req[key].as_str().is_some_and(|s| !s.is_empty()))
    {
        let (a, b) = bounds(req, today, today)?;
        return Ok((a, b, false));
    }
    let mut first = today;
    let mut last = today;
    let mut infinite = false;
    for series in state.events.values() {
        for item in std::iter::once(&series.base).chain(series.exceptions.values().flatten()) {
            first = first.min(moment(&item.start)?.date());
            last = last.max(moment(&item.end)?.date());
        }
        if !series.base.until.is_empty() {
            let nights = moment(&series.base.end)?.date() - moment(&series.base.start)?.date();
            let finish = date(&series.base.until)? + nights;
            last = last.max(finish.min(Date::from_ymd_opt(9998, 12, 31).unwrap()));
        } else if series.base.repeat != "none" {
            infinite = true;
        }
    }
    if let Some(s) = req["from"].as_str().filter(|s| !s.is_empty()) {
        last = last.max(date(s)?);
    }
    if let Some(s) = req["to"].as_str().filter(|s| !s.is_empty()) {
        first = first.min(date(s)?);
    }
    // Pour les séries sans fin, j'annonce la borne choisie et la présence d'une suite.
    let limited = infinite && req["to"].as_str().unwrap_or_default().is_empty();
    if limited {
        last = (last + Duration::days(366)).min(Date::from_ymd_opt(9998, 12, 31).unwrap());
    }
    let (a, b) = bounds(req, first, last)?;
    Ok((a, b, limited))
}

pub(super) fn list(state: &Agenda, revision: i64, req: &Value, now: Moment) -> Result<Value> {
    let only_free = req["op"] == "free";
    let (from, to, limited) = if only_free {
        let d = req["from"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(date)
            .transpose()?
            .unwrap_or(now.date());
        let (a, b) = bounds(req, d, d)?;
        (a, b, false)
    } else {
        extent(state, now.date(), req)?
    };
    let minutes = match req.get("minutes") {
        None => 1,
        Some(v) => v
            .as_i64()
            .filter(|m| (0..=525_600).contains(m))
            .context("Durée recherchée invalide.")?,
    };
    let search = normalize(req["query"].as_str().unwrap_or_default().trim());
    ensure!(search.len() <= 1024, "Recherche trop longue.");
    let mut busy = vec![];
    let mut events = vec![];
    let mut total = 0i64;
    let mut weight = 0;
    ensure!(
        !only_free || to - from <= Duration::days(3700),
        "Choisis une période de dix ans au maximum pour les disponibilités."
    );
    for series in state.events.values() {
        timeline::expand(series, from, to, |item, a, b| {
            // Je contrôle le volume pendant l'expansion. Une seule série
            // quotidienne avec de longues notes pourrait saturer la fenêtre.
            ensure!(
                busy.len() < 150_000,
                "Période trop chargée. Réduis la plage de dates."
            );
            busy.push(Span(a, b));
            if !only_free && event_matches(&item, state, &search) {
                weight += 256
                    + item.title.len()
                    + item.notes.len()
                    + item.location.len()
                    + 64 * item.reminders.len();
                ensure!(
                    weight <= 32 * 1024 * 1024,
                    "Trop de résultats. Précise le titre ou la période."
                );
                events.push(item);
            }
            Ok(())
        })?;
    }
    busy.sort_unstable();
    let mut free = vec![];
    let mut warnings = BTreeSet::new();
    // Les disponibilités sont calculées sur tout l'agenda, même lors d'une
    // recherche par titre. Je n'annonce jamais une plage incertaine au changement d'heure.
    if to - from <= Duration::days(3700) {
        let earliest = from.max(next_minute(now));
        for Span(a, b) in windows(&state.settings, &busy, earliest, to)? {
            match duration(a, b) {
                Ok(n) if n >= minutes => {
                    free.push(json!({"start":iso(a),"end":iso(b),"minutes":n}))
                }
                Ok(_) => {}
                Err(e) => {
                    warnings.insert(e.to_string());
                }
            }
        }
    } else {
        warnings.insert(
            "Pour les disponibilités, choisis une période de dix ans au maximum.".to_owned(),
        );
    }
    events.sort_by(|x, y| x.start.cmp(&y.start).then_with(|| x.id.cmp(&y.id)));
    let mut tasks = vec![];
    if !only_free {
        for e in &events {
            let a = moment(&e.start)?.max(from);
            let b = moment(&e.end)?.min(to);
            match duration(a, b) {
                Ok(n) => total += n,
                Err(err) => {
                    warnings.insert(err.to_string());
                }
            }
        }
        let booked = booked(state, now)?;
        for task in ordered(state)
            .into_iter()
            .filter(|t| task_matches(t, &search))
        {
            let mut obj = serde_json::to_value(task)?;
            let n = booked.get(&task.id).copied().unwrap_or_default();
            obj["reservedMinutes"] = json!(n);
            obj["remainingMinutes"] = json!(task.remaining(n));
            tasks.push(obj);
        }
    }
    Ok(json!({"revision":revision,"from":from.date().to_string(),
        "to":(to.date()-Duration::days(1)).to_string(),"openEnded":limited,
        "events":events,"tasks":tasks,"totalMinutes":total,"free":free,
        "settings":state.settings,"warnings":warnings}))
}

fn ordered(state: &Agenda) -> Vec<&Task> {
    let mut tasks: Vec<_> = state.tasks.values().collect();
    tasks.sort_by(|a, b| {
        a.done
            .cmp(&b.done)
            .then_with(|| a.due.is_empty().cmp(&b.due.is_empty()))
            .then_with(|| a.due.cmp(&b.due))
            .then_with(|| b.priority.cmp(&a.priority))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.id.cmp(&b.id))
    });
    tasks
}

fn allocate(
    free: &mut [Span],
    task: &Task,
    end: Moment,
    mut left: i64,
) -> Result<(Vec<Span>, i64)> {
    let mut candidates = Vec::new();
    let minimum = if task.min_block == 0 {
        left
    } else {
        task.min_block
    };
    if left < minimum {
        return Ok((vec![], left));
    }
    for (i, &Span(start, finish)) in free.iter().enumerate() {
        if start >= end {
            break;
        }
        let stop = finish.min(end);
        if stop <= start {
            continue;
        }
        let size = duration(start, stop)?;
        if size >= minimum {
            candidates.push((i, size));
        }
    }
    // Pour 3 h de travail en blocs de 2 h minimum, deux créneaux de 2 h
    // ne permettent jamais un découpage 2 h + 1 h. Je choisis parmi les
    // plus grands créneaux, puis privilégie l'ordre chronologique à égalité.
    let count = (left / minimum) as usize;
    let mut selected = Vec::new();
    if let Some(&(i, _)) = candidates.iter().find(|(_, size)| *size >= left) {
        selected.push(i);
    } else {
        candidates.sort_by_key(|&(_, size)| std::cmp::Reverse(size));
        let mut capacity = 0;
        for (i, size) in candidates.into_iter().take(count) {
            selected.push(i);
            capacity += size;
            if capacity >= left {
                break;
            }
        }
        selected.sort_unstable();
    }
    let mut taken = vec![];
    for (index, &slot) in selected.iter().enumerate() {
        let Span(start, finish) = &mut free[slot];
        let stop = (*finish).min(end);
        let later = (selected.len() - 1 - index) as i64;
        let n = duration(*start, stop)?.min(left - minimum * later);
        let next = (local(*start)? + Duration::minutes(n)).naive_local();
        ensure!(
            next > *start && next <= stop && duration(*start, next)? == n,
            "Créneau ambigu au changement d’heure."
        );
        taken.push(Span(*start, next));
        *start = next;
        left -= n;
    }
    Ok((taken, left))
}

// Les détails ajoutés à un bloc individuel, y compris ses propres rappels,
// ne doivent jamais être écrasés par une nouvelle répartition de la tâche.
fn custom_block(e: &Event, t: &Task) -> bool {
    !e.location.is_empty()
        || !e.notes.is_empty()
        || e.title != t.title
        || e.reminders != t.reminders
}

// Une réorganisation ne déplace une activité que pour résoudre un conflit.
// Pour une habitude, je reste le même jour. L'impossibilité de la replacer
// interrompt la proposition sans la supprimer ni toucher au reste de la série.
fn relocate_activities(
    state: &mut Agenda,
    from: Moment,
    to: Moment,
    new_id: &mut impl FnMut() -> String,
) -> Result<()> {
    let mut fixed = vec![];
    let mut movable = vec![];
    for s in state.events.values() {
        timeline::expand(s, from, to, |item, a, b| {
            ensure!(
                fixed.len() + movable.len() < 150_000,
                "Période trop chargée. Réduis la plage de dates."
            );
            if a >= from
                && b <= to
                && !item.locked
                && (item.task_id.is_empty()
                    || state
                        .tasks
                        .get(&item.task_id)
                        .is_some_and(|t| !t.done && custom_block(&item, t)))
                && matches!(item.kind.as_str(), "flex" | "habit" | "task")
            {
                movable.push((Span(a, b), item));
            } else {
                fixed.push(Span(a, b));
            }
            Ok(())
        })?;
    }
    fixed.sort_unstable();
    movable.sort_by_key(|(span, _)| *span);
    let mut kept = vec![];
    let mut moves = vec![];
    let mut cursor = 0;
    for (span, item) in movable {
        while cursor < fixed.len() && fixed[cursor].1 <= span.0 {
            cursor += 1;
        }
        if fixed.get(cursor).is_some_and(|s| s.0 < span.1)
            || kept.last().is_some_and(|s: &Span| s.1 > span.0)
        {
            moves.push((span, item));
        } else {
            kept.push(span);
        }
    }
    if moves.is_empty() {
        return Ok(());
    }
    ensure!(
        moves.len() <= 5000,
        "Trop de déplacements, choisis une période plus courte."
    );
    fixed.extend(kept);
    fixed.sort_unstable();
    let mut free = windows(&state.settings, &fixed, from, to)?;
    // Les habitudes sont moins souples. Je réserve leur journée avant de
    // déplacer une activité qui peut aussi se faire le lendemain.
    moves.sort_by_key(|(_, item)| item.kind != "habit");
    for (Span(a, b), mut item) in moves {
        let minutes = duration(a, b)?;
        let due = match state.tasks.get(&item.task_id) {
            Some(t) if !t.due.is_empty() => midnight(date(&t.due)?) + Duration::days(1),
            _ => to,
        };
        let mut place = None;
        for same_day in [true, false] {
            if !same_day && item.kind == "habit" {
                break;
            }
            for (i, &Span(start, end)) in free.iter().enumerate() {
                let begin = if same_day {
                    start.max(midnight(a.date()))
                } else {
                    start
                };
                if begin >= end || (same_day && begin.date() != a.date()) {
                    continue;
                }
                let finish = (local(begin)? + Duration::minutes(minutes)).naive_local();
                if begin < finish && finish <= end.min(due) && duration(begin, finish)? == minutes {
                    place = Some((i, begin, finish));
                    break;
                }
            }
            if place.is_some() {
                break;
            }
        }
        let (index, begin, finish) = place.with_context(|| {
            format!(
                "Aucun créneau pour déplacer « {} » sans conflit. L’agenda reste inchangé.",
                item.title
            )
        })?;
        let Span(first, last) = free.remove(index);
        if finish < last {
            free.insert(index, Span(finish, last))
        }
        if first < begin {
            free.insert(index, Span(first, begin))
        }
        item.start = iso(begin);
        item.end = iso(finish);
        timeline::edit(
            state,
            &json!({"action":"save","event":item,"scope":"one"}),
            new_id,
        )?;
    }
    Ok(())
}

pub(super) fn plan(
    state: &mut Agenda,
    req: &Value,
    now: Moment,
    new_id: &mut impl FnMut() -> String,
) -> Result<Vec<Value>> {
    let start = req["from"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(date)
        .transpose()?
        .unwrap_or(now.date());
    let (a, b) = bounds(req, start, start + Duration::days(6))?;
    ensure!(
        b - a <= Duration::days(366),
        "Répartis les tâches sur une année au maximum."
    );
    let from = a.max(next_minute(now));
    ensure!(from < b, "Cette période est déjà passée.");
    let allowed = windows(&state.settings, &[], from, b)?;
    if req["reorganize"] == true {
        // Je ne libère que les blocs qui doivent bouger. Une tâche déjà
        // placée et compatible avec les nouveaux engagements garde sa place.
        let mut candidates = vec![];
        state.events.retain(|_, s| {
            let e = &s.base;
            if !e.locked
                && !e.task_id.is_empty()
                && state
                    .tasks
                    .get(&e.task_id)
                    .is_some_and(|t| !t.done && !custom_block(e, t))
                && e.start >= iso(from)
                && e.end <= iso(b)
            {
                candidates.push(s.clone());
                false
            } else {
                true
            }
        });
        let busy = occupied(state, from, b)?;
        // Les créneaux protégés, passés en cours d'exécution ou déjà
        // réservés ailleurs comptent avant les blocs que je peux ajuster.
        let mut reserved = booked(state, now)?;
        candidates.sort_by(|x, y| x.base.start.cmp(&y.base.start));
        for s in candidates {
            let e = &s.base;
            let (start, end) = (moment(&e.start)?, moment(&e.end)?);
            let t = &state.tasks[&e.task_id];
            let n = duration(start, end)?;
            let taken = reserved.entry(t.id.clone()).or_default();
            if n <= t.remaining(*taken)
                && n >= t.min_block
                && (t.due.is_empty() || end <= midnight(date(&t.due)?) + Duration::days(1))
                && allowed.iter().any(|&Span(a, b)| a <= start && end <= b)
                && !busy.iter().any(|&Span(a, b)| a < end && b > start)
            {
                *taken += n;
                state.events.insert(e.id.clone(), s);
            }
        }
        relocate_activities(state, from, b, new_id)?;
    }
    let mut free = windows(&state.settings, &occupied(state, from, b)?, from, b)?;
    let booked = booked(state, now)?;
    let mut remaining = Vec::new();
    let mut blocks = Vec::new();
    for t in ordered(state) {
        let needed = t.remaining(booked.get(&t.id).copied().unwrap_or_default());
        if needed == 0 {
            continue;
        }
        let due = if t.due.is_empty() {
            b
        } else {
            b.min(midnight(date(&t.due)?) + Duration::days(1))
        };
        let (taken, left) = allocate(&mut free, t, due, needed)?;
        if left > 0 {
            let reason = if due <= from {
                "L’échéance précède la période disponible."
            } else if t.min_block == 0 {
                "Aucun créneau continu assez long avant l’échéance."
            } else {
                "Pas assez de temps libre en respectant les blocs minimums."
            };
            remaining.push(json!({"id":t.id,"title":t.title,"minutes":left,"reason":reason}));
        }
        for Span(start, end) in taken {
            let mut event = Event {
                id: new_id(),
                title: t.title.clone(),
                kind: "task".into(),
                task_id: t.id.clone(),
                start: iso(start),
                end: iso(end),
                repeat: "none".into(),
                reminders: t.reminders.clone(),
                ..Event::default()
            };
            event.check()?;
            blocks.push(event);
            ensure!(
                blocks.len() <= 5000,
                "Trop de blocs, choisis une période plus courte."
            );
        }
    }
    for base in blocks {
        state.events.insert(
            base.id.clone(),
            Series {
                base,
                exceptions: BTreeMap::new(),
            },
        );
    }
    Ok(remaining)
}
