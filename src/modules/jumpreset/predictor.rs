use crate::modules::jumpreset::context::JumpResetContext;
use crate::modules::jumpreset::sensor::{ is_approaching, SensorOutput };

#[derive(Debug, Clone, Copy)]
pub(super) struct Prediction {
    pub confidence: u8,
    pub eta_ticks: u8,
}

pub(super) fn predict(ctx: &JumpResetContext, s: &SensorOutput) -> Prediction {
    let mut score: u8 = 0;

    // Distance (most important)
    if s.distance < 2.8 {
        score = score.saturating_add(50);
    } else if s.distance < 3.2 {
        score = score.saturating_add(30);
    } else if s.distance < 3.8 {
        score = score.saturating_add(10);
    }

    // Facing
    if s.target_facing_us {
        score = score.saturating_add(20);
    }

    // Swing timing
    if s.recent_swing {
        score = score.saturating_add(20);
    }

    // Movement alignment
    if is_approaching(ctx) {
        score = score.saturating_add(10);
    }

    let confidence = score.min(100);

    let eta_ticks = if confidence >= 90 { 0 } else if confidence >= 75 { 1 } else { 2 };

    Prediction {
        confidence,
        eta_ticks,
    }
}
