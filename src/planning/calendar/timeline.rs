//! Je développe une série sur la période utile. Les exceptions déplacées sont
//! consultées séparément, car leur date d'origine peut être hors de la période.
use super::*;
use std::ops::ControlFlow;

struct Rule<'a> {
    series: &'a Series,
    start: Moment,
    span: Duration,
    last: Date,
}

impl<'a> Rule<'a> {
    fn new(series: &'a Series) -> Result<Self> {
        let e = &series.base;
        let start = moment(&e.start)?;
        let span = moment(&e.end)? - start;
        let last = if e.repeat == "none" {
            start.date()
        } else if !e.until.is_empty() {
            date(&e.until)?
        } else {
            Date::from_ymd_opt(9998, 12, 31).unwrap()
        };
        Ok(Self {
            series,
            start,
            span,
            last,
        })
    }

    fn matches(&self, d: Date) -> bool {
        let first = self.start.date();
        d >= first
            && d <= self.last
            && match self.series.base.repeat.as_str() {
                "none" => d == first,
                "daily" => true,
                "weekdays" => d.weekday().number_from_monday() <= 5,
                "weekly" => d.weekday() == first.weekday(),
                "monthly" => d.day() == first.day(),
                _ => false,
            }
    }

    fn occurrence(&self, d: Date) -> Option<Event> {
        if !self.matches(d) {
            return None;
        }
        let key = d.to_string();
        if let Some(exception) = self.series.exceptions.get(&key) {
            return exception.clone();
        }
        let mut item = self.series.base.clone();
        let start = d.and_time(self.start.time());
        item.occurrence = key;
        item.start = iso(start);
        item.end = iso(start + self.span);
        Some(item)
    }

    // Je saute directement au début de la plage, même pour une très ancienne série.
    fn visit(&self, first: Date, last: Date, mut f: impl FnMut(Moment, Moment) -> ControlFlow<()>) {
        let mut d = first.max(self.start.date());
        let last = last.min(self.last);
        let repeat = self.series.base.repeat.as_str();
        let exceptions = &self.series.exceptions;
        while d <= last {
            if self.matches(d)
                && (exceptions.is_empty() || !exceptions.contains_key(&d.to_string()))
            {
                let a = d.and_time(self.start.time());
                if f(a, a + self.span).is_break() {
                    break;
                }
            }
            if repeat == "monthly" {
                let day = self.start.day();
                if d.day() < day
                    && let Some(n) = d.with_day(day)
                {
                    d = n;
                } else {
                    d = d
                        .with_day(1)
                        .unwrap()
                        .checked_add_months(chrono::Months::new(1))
                        .unwrap();
                }
            } else {
                let step = if repeat == "weekly" && d.weekday() == self.start.weekday() {
                    7
                } else {
                    1
                };
                d += Duration::days(step);
            }
        }
    }
}

pub(super) fn at(series: &Series, d: &str) -> Result<Option<Event>> {
    Ok(Rule::new(series)?.occurrence(date(d)?))
}

pub(super) fn expand(
    series: &Series,
    from: Moment,
    to: Moment,
    mut f: impl FnMut(Event, Moment, Moment) -> Result<()>,
) -> Result<()> {
    let rule = Rule::new(series)?;
    let mut result = Ok(());
    rule.visit((from - rule.span).date(), to.date(), |a, b| {
        if b > from && a < to {
            let mut item = series.base.clone();
            item.occurrence = a.date().to_string();
            item.start = iso(a);
            item.end = iso(b);
            result = f(item, a, b);
            if result.is_err() {
                return ControlFlow::Break(());
            }
        }
        ControlFlow::Continue(())
    });
    result?;
    for event in series.exceptions.values().flatten() {
        let (a, b) = (moment(&event.start)?, moment(&event.end)?);
        if b > from && a < to {
            f(event.clone(), a, b)?;
        }
    }
    Ok(())
}

pub(super) fn edit(
    state: &mut Agenda,
    change: &Value,
    new_id: &mut impl FnMut() -> String,
) -> Result<()> {
    let save = change["action"] == "save";
    let data = if save { &change["event"] } else { change };
    let mut scope = change
        .get("scope")
        .map_or(Some("one"), Value::as_str)
        .context("Portée invalide.")?;
    ensure!(
        matches!(scope, "one" | "following" | "all"),
        "Choisis une occurrence, la suite ou toute la série."
    );
    let origin = data["occurrence"]
        .as_str()
        .or_else(|| change["occurrence"].as_str())
        .unwrap_or_default();
    let mut desired: Option<Event> = if save {
        let mut item: Event =
            serde_json::from_value(data.clone()).context("Événement invalide.")?;
        if data.get("reminders").is_none() {
            item.reminders = state.events.get(&item.id).map_or_else(
                || state.settings.default_reminders.clone(),
                |s| {
                    s.exceptions
                        .get(origin)
                        .and_then(Option::as_ref)
                        .unwrap_or(&s.base)
                        .reminders
                        .clone()
                },
            );
        }
        // Déplacer une seule séance peut l'amener le samedi ou après la
        // dernière date de la série. La règle reste celle du jour d'origine.
        if scope == "one"
            && state
                .events
                .get(&item.id)
                .is_some_and(|s| s.base.repeat != "none")
        {
            item.repeat = "none".into();
        }
        item.check()?;
        Some(item)
    } else {
        None
    };
    if let Some(e) = desired.as_mut()
        && e.id.is_empty()
    {
        ensure!(origin.is_empty(), "Création avec référence périmée.");
        e.id = new_id();
        ensure!(
            !state.events.contains_key(&e.id),
            "Événement déjà enregistré."
        );
        state.events.insert(
            e.id.clone(),
            Series {
                base: e.clone(),
                exceptions: BTreeMap::new(),
            },
        );
        return Ok(());
    }
    let id = field(data, "id")?;
    let mut series = state
        .events
        .remove(id)
        .context("Cet événement n’existe plus.")?;
    let rule = Rule::new(&series)?;
    if let Some(item) = &desired {
        ensure!(
            item.task_id == series.base.task_id,
            "Le bloc doit conserver sa tâche d’origine."
        );
    }
    let d = if origin.is_empty() {
        ensure!(
            series.base.repeat == "none" || scope == "all",
            "Précise l’occurrence de la série."
        );
        rule.start.date()
    } else {
        date(origin)?
    };
    if !origin.is_empty() {
        ensure!(
            rule.occurrence(d).is_some(),
            "Cette occurrence n’existe plus."
        );
    }
    if series.base.repeat == "none" || (scope == "following" && d == rule.start.date()) {
        scope = "all";
    }
    match scope {
        "one" => {
            if let Some(e) = desired.as_mut() {
                e.occurrence = d.to_string();
                e.repeat = series.base.repeat.clone();
                e.until = series.base.until.clone();
            }
            // Enregistrer sans rien modifier ou restaurer l'horaire initial
            // ne doit pas détacher la séance des futures éditions de la série.
            series.exceptions.remove(origin);
            if Rule::new(&series)?.occurrence(d) != desired {
                series.exceptions.insert(d.to_string(), desired);
            }
        }
        "following" => {
            let mut tail = series.exceptions.split_off(&d.to_string());
            series.base.until = (d - Duration::days(1)).to_string();
            // Une exception de la première partie est elle aussi éditable.
            // Si elle garde l'ancienne fin, son formulaire peut réactiver la suite.
            reconcile(&mut series)?;
            if let Some(mut item) = desired {
                item.id = new_id();
                item.occurrence.clear();
                tail.remove(&d.to_string());
                let mut next = Series {
                    base: item,
                    exceptions: tail,
                };
                reconcile(&mut next)?;
                state.events.insert(next.base.id.clone(), next);
            }
        }
        _ => {
            let Some(mut item) = desired else {
                return Ok(());
            };
            if series.base.repeat != "none" && item.repeat != "none" && !origin.is_empty() {
                // Une édition depuis la dixième semaine conserve les neuf premières.
                let offset = rule.start.date() - d;
                item.start = iso(moment(&item.start)? + offset);
                item.end = iso(moment(&item.end)? + offset);
                item.check()?;
            }
            if !origin.is_empty() {
                // L'occurrence choisie sert de nouvelle référence pour toute
                // la série. Son ancienne exception ne doit pas masquer l'édition.
                series.exceptions.remove(origin);
            }
            item.occurrence.clear();
            series.base = item;
            reconcile(&mut series)?;
        }
    }
    state.events.insert(id.to_owned(), series);
    Ok(())
}

fn reconcile(s: &mut Series) -> Result<()> {
    let rule = Rule::new(s)?;
    for key in s.exceptions.keys() {
        ensure!(
            rule.matches(date(key)?),
            "Cette modification retirerait une exception de la série. Corrige-la d’abord."
        );
    }
    for item in s.exceptions.values_mut().flatten() {
        item.id = s.base.id.clone();
        item.repeat = s.base.repeat.clone();
        item.until = s.base.until.clone();
    }
    Ok(())
}

fn overlaps(a: Moment, b: Moment, c: Moment, d: Moment) -> bool {
    a < d && c < b
}

fn conflict(a: &Event, b: &Event, time: Moment) -> anyhow::Error {
    anyhow::anyhow!(
        "Conflit le {} entre « {} » et « {} ». Choisis un autre créneau.",
        time.format("%d/%m/%Y à %H:%M"),
        a.title,
        b.title
    )
}

fn against(rule: &Rule<'_>, a: Moment, b: Moment) -> Option<Moment> {
    let mut found = None;
    rule.visit((a - rule.span).date(), b.date(), |c, d| {
        if overlaps(a, b, c, d) {
            found = Some(a.max(c));
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    found
}

fn compare(a: &Rule<'_>, b: &Rule<'_>) -> Option<Moment> {
    // Deux rythmes hebdomadaires se répètent tous les sept jours. Pour les
    // mois, le cycle du calendrier grégorien est de 400 ans. Une exception
    // peut supprimer un témoin de conflit, donc je teste un cycle de plus.
    let monthly = |r: &Rule<'_>| r.series.base.repeat == "monthly";
    let (a, b) = if monthly(b) { (b, a) } else { (a, b) };
    let cycle = if monthly(a) { 146097 } else { 7 };
    let exceptions = a.series.exceptions.len() + b.series.exceptions.len();
    let first = (b.start - a.span).date().max(a.start.date());
    let last = a.last.min(b.last + b.span + Duration::days(1));
    if last < first {
        return None;
    }
    let days = (cycle * (exceptions as i64 + 1)).min((last - first).num_days());
    let mut found = None;
    a.visit(first, first + Duration::days(days), |u, v| {
        if let Some(t) = against(b, u, v) {
            found = Some(t);
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    found
}

pub(super) fn validate(state: &Agenda, changed: &BTreeSet<String>) -> Result<()> {
    let mut singles = vec![];
    let mut repeating = vec![];
    for s in state.events.values() {
        let e = &s.base;
        if !e.task_id.is_empty() {
            ensure!(
                state.tasks.contains_key(&e.task_id),
                "Une tâche liée n’existe plus."
            );
        }
        let rule = Rule::new(s)?;
        if e.repeat == "none" {
            singles.push((rule.start, rule.start + rule.span, e));
        } else {
            for item in s.exceptions.values().flatten() {
                singles.push((moment(&item.start)?, moment(&item.end)?, item));
            }
            let shortest = match e.repeat.as_str() {
                "weekly" => 7,
                "monthly" => 28,
                _ => 1,
            };
            if changed.contains(&e.id) && rule.span > Duration::days(shortest) {
                let mut previous = None;
                let mut hit = None;
                rule.visit(rule.start.date(), rule.last, |a, b| {
                    if previous.is_some_and(|p| p > a) {
                        hit = Some(a);
                        return ControlFlow::Break(());
                    }
                    previous = Some(b);
                    ControlFlow::Continue(())
                });
                if let Some(date) = hit {
                    return Err(conflict(e, e, date));
                }
            }
            repeating.push(rule);
        }
    }
    singles.sort_by_key(|(a, _, _)| *a);
    for pair in singles.windows(2) {
        let (_, b, left) = pair[0];
        let (c, _, right) = pair[1];
        if b > c {
            return Err(conflict(left, right, c));
        }
    }
    for (i, rule) in repeating.iter().enumerate() {
        let e = &rule.series.base;
        let altered = changed.contains(&e.id);
        for &(a, b, item) in &singles {
            if (altered || changed.contains(&item.id))
                && let Some(t) = against(rule, a, b)
            {
                return Err(conflict(e, item, t));
            }
        }
        for other in &repeating[..i] {
            let item = &other.series.base;
            if (altered || changed.contains(&item.id))
                && let Some(t) = compare(rule, other)
            {
                return Err(conflict(e, item, t));
            }
        }
    }
    Ok(())
}
