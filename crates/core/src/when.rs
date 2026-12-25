//! Fechas como las diría una persona.

use chrono::{DateTime, Datelike, Local, TimeZone};

const DAYS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
const MONTHS: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];

pub fn now() -> i64 {
    Local::now().timestamp()
}

/// «hoy 17:00», «mañana 20:00», «jueves 10:00», «3 ene 18:00».
pub fn due(ts: i64, now: i64) -> String {
    let (Some(d), Some(n)) = (Local.timestamp_opt(ts, 0).single(), Local.timestamp_opt(now, 0).single()) else {
        return "fecha desconocida".into();
    };
    let hour = d.format("%H:%M");
    match days(d, n) {
        -1 => format!("ayer {hour}"),
        0 => format!("hoy {hour}"),
        1 => format!("mañana {hour}"),
        2..=6 => format!("{} {hour}", DAYS[d.weekday().num_days_from_monday() as usize]),
        _ if d.year() == n.year() => format!("{} {} {hour}", d.day(), MONTHS[d.month0() as usize]),
        _ => format!("{} {} {}", d.day(), MONTHS[d.month0() as usize], d.year()),
    }
}

/// Días de calendario, no bloques de 24 horas.
fn days(d: DateTime<Local>, n: DateTime<Local>) -> i64 {
    (d.date_naive() - n.date_naive()).num_days()
}

/// «2 h 5 min», «3 d 4 h». Redondea hacia arriba para no prometer de más.
pub fn span(secs: i64) -> String {
    let m = (secs.max(0) + 59) / 60;
    match m {
        0 => "ahora".into(),
        1..60 => format!("{m} min"),
        60..1440 if m % 60 == 0 => format!("{} h", m / 60),
        60..1440 => format!("{} h {} min", m / 60, m % 60),
        _ if m % 1440 < 60 => format!("{} d", m / 1440),
        _ => format!("{} d {} h", m / 1440, m % 1440 / 60),
    }
}

#[test]
fn fechas_humanas() {
    let at = |d, h| Local.with_ymd_and_hms(2026, 12, d, h, 0, 0).unwrap().timestamp();
    let now = at(24, 23);
    assert_eq!(due(at(24, 17), now), "hoy 17:00");
    assert_eq!(due(at(25, 1), now), "mañana 01:00");
    assert_eq!(due(at(28, 9), now), "lunes 09:00");
    assert_eq!(due(at(10, 9), now), "10 dic 09:00");
    assert_eq!(due(at(24, 0) + 20 * 86400, now), "13 ene 2027");
    assert_eq!([span(0), span(61), span(7200), span(90_000)], ["ahora", "2 min", "2 h", "1 d 1 h"]);
}
