//! Quanto enviar por segundo. Olha só a ida e volta medida junto com o vídeo: quando a rede não
//! acompanha, os dados esperam na fila e ela cresce.

use std::time::{Duration, Instant};

use super::wire::Quality;

const FLOOR: u32 = 500;
/// Fila tolerada antes de reduzir.
const QUEUE_MS: u32 = 100;
const CALM_MS: u32 = 35;
const CALM_ROUNDS: u8 = 4;

pub(super) struct Pace {
    quality: Quality,
    kbps: u32,
    base: Option<u32>,
    calm: u8,
    cut: Option<Instant>,
    small: bool,
}

fn ceiling(quality: Quality) -> u32 {
    let full = match quality.height {
        720 => 6_000,
        1080 => 12_000,
        1440 => 18_000,
        _ => 25_000,
    };
    if quality.fps <= 30 {
        full * 2 / 3
    } else {
        full
    }
}

impl Pace {
    pub(super) fn new(quality: Quality) -> Self {
        Self {
            quality,
            // Começa com folga e sobe. Uma rede fraca não recebe uma enxurrada no início.
            kbps: (ceiling(quality) / 2).max(FLOOR),
            base: None,
            calm: 0,
            cut: None,
            small: false,
        }
    }

    pub(super) fn kbps(&self) -> u32 {
        self.kbps
    }

    /// A altura a capturar agora.
    pub(super) fn height(&self) -> u16 {
        if self.small {
            720
        } else {
            self.quality.height
        }
    }

    pub(super) fn choose(&mut self, quality: Quality) {
        let (base, kbps) = (self.base, self.kbps);
        *self = Self::new(quality);
        self.base = base;
        self.kbps = kbps.min(ceiling(quality));
    }

    /// Uma nova medida. Diz se algo mudou.
    pub(super) fn measured(&mut self, rtt: u32, now: Instant) -> bool {
        let base = self.base.map_or(rtt, |base| base.min(rtt));
        self.base = Some(base);
        let queue = rtt - base;
        let before = (self.kbps, self.small);
        if queue > QUEUE_MS {
            self.calm = 0;
            if self
                .cut
                .is_none_or(|cut| now.duration_since(cut) >= Duration::from_secs(1))
            {
                self.cut = Some(now);
                self.kbps = (self.kbps * 7 / 10).max(FLOOR);
            }
        } else if queue <= CALM_MS {
            self.calm += 1;
            if self.calm >= CALM_ROUNDS {
                self.calm = 0;
                self.kbps = (self.kbps * 5 / 4).min(ceiling(self.quality));
            }
        } else {
            self.calm = 0;
        }
        if self.quality.auto && self.quality.height != 720 {
            // Duas marcas distantes, para a imagem não trocar de tamanho o tempo todo.
            if self.kbps < 2_000 {
                self.small = true;
            } else if self.kbps > 4_500 {
                self.small = false;
            }
        }
        before != (self.kbps, self.small)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_network_lowers_the_rate_then_the_size_and_recovers() {
        let mut pace = Pace::new(Quality::default());
        let mut now = Instant::now();
        let mut feed = |pace: &mut Pace, rtt, rounds| {
            for _ in 0..rounds {
                now += Duration::from_secs(1);
                pace.measured(rtt, now);
            }
        };
        feed(&mut pace, 10, 40);
        assert_eq!((pace.kbps(), pace.height()), (12_000, 1080));
        feed(&mut pace, 400, 6);
        assert!(pace.kbps() < 2_000);
        assert_eq!(pace.height(), 720);
        feed(&mut pace, 400, 40);
        assert_eq!(pace.kbps(), FLOOR);
        feed(&mut pace, 12, 80);
        assert_eq!((pace.kbps(), pace.height()), (12_000, 1080));
    }

    #[test]
    fn a_distant_network_is_not_a_slow_one_and_a_fixed_size_stays() {
        let fixed = Quality {
            auto: false,
            ..Quality::default()
        };
        let mut pace = Pace::new(fixed);
        let now = Instant::now();
        for round in 0..40 {
            pace.measured(180, now + Duration::from_secs(round));
        }
        assert_eq!(pace.kbps(), 12_000);
        for round in 40..60 {
            pace.measured(900, now + Duration::from_secs(round));
        }
        assert_eq!((pace.kbps(), pace.height()), (FLOOR, 1080));
    }
}
