use chrono::{Datelike, Duration, Local, NaiveDateTime, Timelike, Weekday};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DueAction {
    NotDue,
    RunNow { missed_mins: i64 },
    SkipStaleAndAdvance { missed_mins: i64 },
}

pub fn parse_schedule_dt(raw: &str) -> Option<NaiveDateTime> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M:%S"))
        .or_else(|_| NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M"))
        .or_else(|_| NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M"))
        .ok()
}

pub fn format_schedule_dt(dt: NaiveDateTime) -> String {
    dt.format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Evaluates whether a job due at `next_run_str` should wait, run immediately (including wake catch-up), or skip stale.
pub fn evaluate_due_action(
    next_run_str: &str,
    now: NaiveDateTime,
    catch_up_window_mins: i64,
) -> DueAction {
    let Some(next_dt) = parse_schedule_dt(next_run_str) else {
        return DueAction::NotDue;
    };
    if now < next_dt {
        return DueAction::NotDue;
    }
    let missed_mins = (now - next_dt).num_minutes().max(0);
    if missed_mins <= catch_up_window_mins.max(1) {
        DueAction::RunNow { missed_mins }
    } else {
        DueAction::SkipStaleAndAdvance { missed_mins }
    }
}

fn parse_hhmm(raw: &str) -> Result<(u32, u32), String> {
    let parts: Vec<&str> = raw.trim().split(':').collect();
    if parts.len() != 2 {
        return Err(format!("Expected HH:MM time format, got '{}'.", raw));
    }
    let h: u32 = parts[0]
        .trim()
        .parse()
        .map_err(|_| format!("Invalid hour in '{}'.", raw))?;
    let m: u32 = parts[1]
        .trim()
        .parse()
        .map_err(|_| format!("Invalid minute in '{}'.", raw))?;
    if h > 23 || m > 59 {
        return Err(format!("Hour/minute out of range in '{}'.", raw));
    }
    Ok((h, m))
}

fn parse_weekday(raw: &str) -> Result<Weekday, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "mon" | "monday" => Ok(Weekday::Mon),
        "tue" | "tues" | "tuesday" => Ok(Weekday::Tue),
        "wed" | "wednesday" => Ok(Weekday::Wed),
        "thu" | "thur" | "thurs" | "thursday" => Ok(Weekday::Thu),
        "fri" | "friday" => Ok(Weekday::Fri),
        "sat" | "saturday" => Ok(Weekday::Sat),
        "sun" | "sunday" => Ok(Weekday::Sun),
        _ => Err(format!("Unknown weekday '{}'. Use Mon..Sun.", raw)),
    }
}

fn parse_cron_field(field: &str, min: u32, max: u32, is_dow: bool) -> Result<Vec<bool>, String> {
    let mut allowed = vec![false; (max + 1) as usize];
    for part in field.split(',') {
        let p = part.trim();
        if p.is_empty() {
            return Err("Empty cron token.".to_string());
        }
        let (range_part, step) = if let Some((l, r)) = p.split_once('/') {
            let st: u32 = r
                .trim()
                .parse()
                .map_err(|_| format!("Invalid cron step '{}'.", p))?;
            if st == 0 {
                return Err("Cron step cannot be 0.".to_string());
            }
            (l.trim(), st)
        } else {
            (p, 1)
        };

        let (start, end) = if range_part == "*" {
            (min, max)
        } else if let Some((a, b)) = range_part.split_once('-') {
            let mut av: u32 = a
                .trim()
                .parse()
                .map_err(|_| format!("Invalid cron range '{}'.", p))?;
            let mut bv: u32 = b
                .trim()
                .parse()
                .map_err(|_| format!("Invalid cron range '{}'.", p))?;
            if is_dow {
                if av == 7 {
                    av = 0;
                }
                if bv == 7 {
                    bv = 0;
                }
            }
            if av < min || av > max || bv < min || bv > max || av > bv {
                return Err(format!("Cron range out of bounds in '{}'.", p));
            }
            (av, bv)
        } else {
            let mut v: u32 = range_part
                .parse()
                .map_err(|_| format!("Invalid cron value '{}'.", p))?;
            if is_dow && v == 7 {
                v = 0;
            }
            if v < min || v > max {
                return Err(format!("Cron value {} out of range ({}..{}).", v, min, max));
            }
            (v, v)
        };

        let mut cur = start;
        while cur <= end {
            allowed[cur as usize] = true;
            cur = cur.saturating_add(step);
        }
    }
    Ok(allowed)
}

fn parse_interval_minutes(expr: &str) -> Result<i64, String> {
    let t = expr.trim().to_ascii_lowercase();
    if let Some(num) = t.strip_suffix('h') {
        let v: i64 = num
            .trim()
            .parse()
            .map_err(|_| format!("Invalid hour interval '{}'.", expr))?;
        return Ok((v.max(1)) * 60);
    }
    if let Some(num) = t.strip_suffix('d') {
        let v: i64 = num
            .trim()
            .parse()
            .map_err(|_| format!("Invalid day interval '{}'.", expr))?;
        return Ok((v.max(1)) * 1440);
    }
    let clean = t.strip_suffix('m').unwrap_or(&t).trim();
    let v: i64 = clean
        .parse()
        .map_err(|_| format!("Invalid interval '{}'. Use e.g. 30m or 2h.", expr))?;
    Ok(v.max(1))
}

/// Computes the next run timestamp (`YYYY-MM-DDTHH:MM:SS`) strictly after `after`.
pub fn compute_next_run(kind: &str, expr: &str, after: NaiveDateTime) -> Result<String, String> {
    let k = kind.trim().to_ascii_lowercase();
    let e = expr.trim();
    match k.as_str() {
        "interval" => {
            let mins = parse_interval_minutes(e)?;
            let next = after + Duration::minutes(mins);
            Ok(format_schedule_dt(next))
        }
        "daily" => {
            let (h, m) = parse_hhmm(e)?;
            let mut cand = after
                .date()
                .and_hms_opt(h, m, 0)
                .ok_or_else(|| "Invalid daily time.".to_string())?;
            if cand <= after {
                cand += Duration::days(1);
            }
            Ok(format_schedule_dt(cand))
        }
        "weekdays" => {
            let (h, m) = parse_hhmm(e)?;
            let mut cand = after
                .date()
                .and_hms_opt(h, m, 0)
                .ok_or_else(|| "Invalid weekdays time.".to_string())?;
            if cand <= after {
                cand += Duration::days(1);
            }
            while matches!(cand.weekday(), Weekday::Sat | Weekday::Sun) {
                cand += Duration::days(1);
            }
            Ok(format_schedule_dt(cand))
        }
        "weekly" => {
            let parts: Vec<&str> = e.split_whitespace().collect();
            if parts.len() != 2 {
                return Err("Weekly schedule format must be '<Day> HH:MM' (e.g. 'Mon 09:00').".to_string());
            }
            let wd = parse_weekday(parts[0])?;
            let (h, m) = parse_hhmm(parts[1])?;
            let mut cand = after
                .date()
                .and_hms_opt(h, m, 0)
                .ok_or_else(|| "Invalid weekly time.".to_string())?;
            if cand <= after {
                cand += Duration::days(1);
            }
            for _ in 0..8 {
                if cand.weekday() == wd {
                    return Ok(format_schedule_dt(cand));
                }
                cand += Duration::days(1);
            }
            Err("Could not resolve weekly schedule date.".to_string())
        }
        "once" => {
            let dt = parse_schedule_dt(e)
                .ok_or_else(|| format!("Invalid one-time date '{}'. Use 'YYYY-MM-DD HH:MM'.", e))?;
            Ok(format_schedule_dt(dt))
        }
        "cron" => {
            let fields: Vec<&str> = e.split_whitespace().collect();
            if fields.len() != 5 {
                return Err(format!(
                    "Cron expression must have 5 fields (min hour dom mon dow), got '{}'.",
                    e
                ));
            }
            let mins = parse_cron_field(fields[0], 0, 59, false)?;
            let hours = parse_cron_field(fields[1], 0, 23, false)?;
            let doms = parse_cron_field(fields[2], 1, 31, false)?;
            let mons = parse_cron_field(fields[3], 1, 12, false)?;
            let dows = parse_cron_field(fields[4], 0, 6, true)?;

            let base_min = after
                .date()
                .and_hms_opt(after.hour(), after.minute(), 0)
                .unwrap_or(after);
            let mut cand = base_min + Duration::minutes(1);
            for _ in 0..527_040 {
                let m_ok = mins[cand.minute() as usize];
                let h_ok = hours[cand.hour() as usize];
                let dom_ok = doms[cand.day() as usize];
                let mon_ok = mons[cand.month() as usize];
                let dow_num = cand.weekday().num_days_from_sunday() as usize;
                let dow_ok = dows[dow_num];
                if m_ok && h_ok && dom_ok && mon_ok && dow_ok {
                    return Ok(format_schedule_dt(cand));
                }
                cand += Duration::minutes(1);
            }
            Err(format!("No matching date found within 1 year for cron '{}'.", e))
        }
        other => Err(format!(
            "Unsupported schedule_kind '{}'. Use: interval, daily, weekdays, weekly, once, or cron.",
            other
        )),
    }
}

pub fn validate_schedule(kind: &str, expr: &str) -> Result<String, String> {
    compute_next_run(kind, expr, Local::now().naive_local())
}
