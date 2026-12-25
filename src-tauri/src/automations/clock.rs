//! Relógio local e horários das regras.

use std::collections::BTreeSet;

/// Minutos desde 1970 no relógio local. Um horário agendado é um resto desta contagem
/// por 1.440, o que permite saber se ele caiu entre duas verificações.
#[cfg(target_os = "windows")]
pub(super) fn local_minute() -> Option<i64> {
    #[repr(C)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        dow: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        ms: u16,
    }
    extern "system" {
        fn GetLocalTime(lp: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin {
        year: 0,
        month: 0,
        dow: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        ms: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    let days = days_from_civil(i64::from(st.year), i64::from(st.month), i64::from(st.day));
    Some(days * 1440 + i64::from(st.hour) * 60 + i64::from(st.minute))
}

/// No macOS a hora local vem de `localtime_r`. Antes os agendamentos nunca disparavam
/// ali, porque a hora era fixa em 1970.
#[cfg(target_os = "macos")]
pub(super) fn local_minute() -> Option<i64> {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&now, &mut tm) }.is_null() {
        return None;
    }
    let days = days_from_civil(
        i64::from(tm.tm_year) + 1900,
        i64::from(tm.tm_mon) + 1,
        i64::from(tm.tm_mday),
    );
    Some(days * 1440 + i64::from(tm.tm_hour) * 60 + i64::from(tm.tm_min))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(super) fn local_minute() -> Option<i64> {
    None
}

/// Dias desde 1970-01-01 no calendário gregoriano (algoritmo de Howard Hinnant).
#[cfg_attr(
    not(any(target_os = "windows", target_os = "macos", test)),
    allow(dead_code)
)]
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Quanto tempo depois um horário perdido ainda dispara. Fica curto de propósito: um "desligar às
/// 23h" não roda de manhã, quando o computador sai da suspensão.
const CATCH_UP: i64 = 10;

const DAY: i64 = 1440;

/// Dia da semana, em que 0 é domingo. 1º de janeiro de 1970 foi uma quinta-feira.
pub(super) fn weekday(minute: i64) -> u8 {
    (minute.div_euclid(DAY) + 4).rem_euclid(7) as u8
}

/// Minuto agendado que venceu desde a última verificação. Devolve o minuto, para não repetir.
pub(super) fn due(
    previous: Option<i64>,
    now: i64,
    (hour, minute): (u8, u8),
    days: &BTreeSet<u8>,
    fired: Option<i64>,
) -> Option<i64> {
    let target = i64::from(hour) * 60 + i64::from(minute);
    let earliest = match previous {
        // Depois de um intervalo grande, como uma suspensão, vale só o minuto atual.
        Some(previous) if previous < now && now - previous <= CATCH_UP => previous + 1,
        _ => now,
    };
    let candidate = now - (now - target).rem_euclid(DAY);
    (candidate >= earliest && fired != Some(candidate) && days.contains(&weekday(candidate)))
        .then_some(candidate)
}

/// Se o minuto está no intervalo. O que passa da meia-noite pertence ao dia em que começou.
pub(super) fn within(now: i64, from: u16, to: u16, days: &BTreeSet<u8>) -> bool {
    let (minute, from, to) = (now.rem_euclid(DAY), i64::from(from), i64::from(to));
    let today = |day: i64| days.contains(&weekday(day));
    if from < to {
        return (from..to).contains(&minute) && today(now);
    }
    minute >= from && today(now) || minute < to && today(now - DAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every() -> BTreeSet<u8> {
        (0..7).collect()
    }

    fn at(days: i64, hour: i64, minute: i64) -> i64 {
        days * DAY + hour * 60 + minute
    }

    #[test]
    fn civil_days_match_known_dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2026, 12, 25), 20_812);
        // Sexta-feira.
        assert_eq!(weekday(at(20_812, 12, 0)), 5);
        assert_eq!(weekday(0), 4);
        assert_eq!(weekday(-1), 3);
    }

    #[test]
    fn a_time_between_two_checks_fires_once() {
        let now = at(10, 22, 2);
        let fired = due(Some(at(10, 21, 59)), now, (22, 0), &every(), None);
        assert_eq!(fired, Some(at(10, 22, 0)));
        assert_eq!(
            due(Some(at(10, 21, 59)), now, (22, 0), &every(), fired),
            None
        );
        assert_eq!(due(Some(now), now, (22, 0), &every(), None), None);
        // Virada do dia.
        assert_eq!(
            due(Some(at(10, 23, 58)), at(11, 0, 1), (23, 59), &every(), None),
            Some(at(10, 23, 59))
        );
    }

    #[test]
    fn a_missed_time_does_not_fire_after_sleep_or_at_startup() {
        assert_eq!(
            due(Some(at(10, 22, 0)), at(11, 7, 0), (23, 0), &every(), None),
            None
        );
        assert_eq!(due(None, at(10, 23, 1), (23, 0), &every(), None), None);
        assert_eq!(
            due(None, at(10, 23, 0), (23, 0), &every(), None),
            Some(at(10, 23, 0))
        );
        // Relógio atrasado de propósito ou por horário de verão.
        assert_eq!(
            due(Some(at(10, 23, 5)), at(10, 22, 5), (23, 0), &every(), None),
            None
        );
    }

    #[test]
    fn a_time_fires_only_on_the_chosen_days_even_across_midnight() {
        let friday = 20_812;
        let only = |day| [day].into();
        assert!(due(None, at(friday, 8, 0), (8, 0), &only(5), None).is_some());
        assert!(due(None, at(friday, 8, 0), (8, 0), &only(6), None).is_none());
        // Verificado no sábado, mas o horário era de sexta.
        let late = |days: &BTreeSet<u8>| {
            due(
                Some(at(friday, 23, 58)),
                at(friday + 1, 0, 1),
                (23, 59),
                days,
                None,
            )
        };
        assert!(late(&only(5)).is_some());
        assert!(late(&only(6)).is_none());
    }

    #[test]
    fn an_interval_across_midnight_belongs_to_the_day_it_started() {
        let friday = 20_812;
        let days = [5].into();
        let inside = |day, hour| within(at(day, hour, 0), 22 * 60, 6 * 60, &days);
        assert!(inside(friday, 23));
        assert!(inside(friday + 1, 5));
        assert!(!inside(friday + 1, 6));
        assert!(!inside(friday + 1, 23));
        assert!(!inside(friday, 5));
        assert!(within(at(friday, 9, 0), 9 * 60, 10 * 60, &days));
        assert!(!within(at(friday, 10, 0), 9 * 60, 10 * 60, &days));
    }
}
