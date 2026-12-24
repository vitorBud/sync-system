//! Datas locais. O deslocamento do fuso vem junto de cada pergunta.

const MINUTE: i64 = 60_000;
const DAY: i64 = 86_400_000;
const WEEKDAYS: [&str; 7] = [
    "quinta-feira",
    "sexta-feira",
    "sábado",
    "domingo",
    "segunda-feira",
    "terça-feira",
    "quarta-feira",
];

#[derive(Clone, Copy)]
pub(super) struct Clock {
    pub(super) now: i64,
    /// Minutos a leste de UTC.
    pub(super) offset: i32,
}

impl Clock {
    fn shift(self) -> i64 {
        i64::from(self.offset) * MINUTE
    }

    /// `2026-12-24 10:12`, no horário local.
    pub(super) fn format(self, at: i64) -> String {
        let local = at + self.shift();
        let (year, month, day) = civil(local.div_euclid(DAY));
        let minutes = local.rem_euclid(DAY) / MINUTE;
        format!(
            "{year:04}-{month:02}-{day:02} {:02}:{:02}",
            minutes / 60,
            minutes % 60
        )
    }

    pub(super) fn describe(self) -> String {
        let day = (self.now + self.shift()).div_euclid(DAY);
        let (sign, offset) = (if self.offset < 0 { '-' } else { '+' }, self.offset.abs());
        format!(
            "Data e hora locais: {}, {} (UTC{sign}{:02}:{:02}).",
            WEEKDAYS[day.rem_euclid(7) as usize],
            self.format(self.now),
            offset / 60,
            offset % 60
        )
    }

    /// Começo do dia local, `days` dias atrás.
    pub(super) fn midnight(self, days: i64) -> i64 {
        ((self.now + self.shift()).div_euclid(DAY) - days) * DAY - self.shift()
    }

    /// Começo da semana, na segunda-feira.
    pub(super) fn week(self) -> i64 {
        // O dia zero, 1º de janeiro de 1970, foi uma quinta-feira.
        self.midnight(((self.now + self.shift()).div_euclid(DAY) + 3).rem_euclid(7))
    }
}

/// Dias desde 1970 para ano, mês e dia no calendário gregoriano.
fn civil(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted_month = (5 * of_year + 2) / 153;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let day = of_year - (153 * shifted_month + 2) / 5 + 1;
    (year + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_follow_the_local_clock() {
        // 2026-12-24 01:30 UTC ainda é dia 23 em Brasília.
        let clock = Clock {
            now: 1_798_075_800_000,
            offset: -180,
        };
        assert_eq!(clock.format(clock.now), "2026-12-23 22:30");
        assert_eq!(
            clock.describe(),
            "Data e hora locais: quarta-feira, 2026-12-23 22:30 (UTC-03:00)."
        );
        assert_eq!(clock.format(clock.midnight(0)), "2026-12-23 00:00");
        assert_eq!(clock.format(clock.midnight(1)), "2026-12-22 00:00");
        assert_eq!(clock.format(clock.week()), "2026-12-21 00:00");
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(11_016), (2000, 2, 29));
        assert_eq!(civil(-1), (1969, 12, 31));
    }
}
