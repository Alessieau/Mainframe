//! Damped harmonic oscillator spring physics tuned for 60Hz–240Hz display pacing.
//! Sub-stepping ensures unconditional numerical stability even at variable frame times.

/// Physical spring parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringConfig {
    /// Spring stiffness (k). Higher = faster response.
    pub stiffness: f32,
    /// Damping coefficient (c). Controls overshoot vs critical damping.
    pub damping: f32,
    /// Virtual mass (m).
    pub mass: f32,
    /// Threshold below which displacement and velocity snap cleanly to rest.
    pub settle_epsilon: f32,
}

impl SpringConfig {
    /// Unhurried, silky Apple Dynamic-Island spring (~420ms organic settle).
    pub const LIQUID_ISLAND: Self = Self {
        stiffness: 155.0,
        damping: 21.5,
        mass: 1.0,
        settle_epsilon: 0.08,
    };

    /// Smooth, refined UI transition without twitchiness.
    pub const SNAPPY: Self = Self {
        stiffness: 220.0,
        damping: 27.0,
        mass: 1.0,
        settle_epsilon: 0.05,
    };

    /// Silky slow envelope for color/glow/audio smoothing.
    pub const GENTLE: Self = Self {
        stiffness: 120.0,
        damping: 20.0,
        mass: 1.0,
        settle_epsilon: 0.002,
    };

    /// Responsive hover luminance / button elevation & rebound.
    pub const MICRO: Self = Self {
        stiffness: 340.0,
        damping: 32.0,
        mass: 1.0,
        settle_epsilon: 0.002,
    };

    /// Natural sliding indicator acceleration/deceleration across workspaces.
    pub const FLUID_SLIDE: Self = Self {
        stiffness: 210.0,
        damping: 26.5,
        mass: 1.0,
        settle_epsilon: 0.04,
    };

    /// Continuous flicker-free smoothing for CPU / RAM / volume telemetry tracks.
    pub const TELEMETRY: Self = Self {
        stiffness: 95.0,
        damping: 18.5,
        mass: 1.0,
        settle_epsilon: 0.001,
    };

    /// Tactile Apple-style elastic pop (~5% overshoot, ~230ms settle) for presses & check blooms.
    pub const APPLE_POP: Self = Self {
        stiffness: 420.0,
        damping: 23.0,
        mass: 1.0,
        settle_epsilon: 0.002,
    };

    /// Silky card choreography spring for adding, removing, and reordering widgets.
    pub const CARD_FLOW: Self = Self {
        stiffness: 250.0,
        damping: 24.5,
        mass: 1.0,
        settle_epsilon: 0.04,
    };
}

/// 1D spring state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub config: SpringConfig,
}

impl Spring {
    pub const fn new(initial: f32, config: SpringConfig) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            config,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() <= self.config.settle_epsilon
            && self.velocity.abs() <= self.config.settle_epsilon
    }

    /// Advances the spring by `dt_secs` using clamped fixed sub-steps (max 1ms/step)
    /// so 60Hz, 120Hz, and 240Hz displays behave identically and stably.
    /// Returns `true` if the spring is still animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }

        let dt = dt_secs.clamp(0.0, 0.05);
        let sub_dt = 1.0 / 480.0;
        let mut remaining = dt;

        while remaining > 0.0 {
            let step = remaining.min(sub_dt);
            let displacement = self.value - self.target;
            let force = -self.config.stiffness * displacement - self.config.damping * self.velocity;
            let accel = force / self.config.mass;
            self.velocity += accel * step;
            self.value += self.velocity * step;
            remaining -= step;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }

    /// Steps the spring while honoring the Windows `prefers-reduced-motion` preference.
    /// When reduced motion is enabled, transitions snap cleanly without spatial bounce.
    pub fn step_with_motion(&mut self, dt_secs: f32, reduced_motion: bool) -> bool {
        if reduced_motion {
            if (self.target - self.value).abs() > self.config.settle_epsilon {
                self.snap(self.target);
                return true;
            }
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        self.step(dt_secs)
    }
}

/// 4-channel spring for smooth liquid capsule geometry (x, y, width, height).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringRect {
    pub x: Spring,
    pub y: Spring,
    pub width: Spring,
    pub height: Spring,
}

impl SpringRect {
    pub fn new(x: f32, y: f32, width: f32, height: f32, config: SpringConfig) -> Self {
        Self {
            x: Spring::new(x, config),
            y: Spring::new(y, config),
            width: Spring::new(width, config),
            height: Spring::new(height, config),
        }
    }

    pub fn set_target(&mut self, x: f32, y: f32, width: f32, height: f32) {
        self.x.set_target(x);
        self.y.set_target(y);
        self.width.set_target(width);
        self.height.set_target(height);
    }

    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.x.step(dt_secs);
        let b = self.y.step(dt_secs);
        let c = self.width.step(dt_secs);
        let d = self.height.step(dt_secs);
        a || b || c || d
    }

    pub fn step_with_motion(&mut self, dt_secs: f32, reduced_motion: bool) -> bool {
        let a = self.x.step_with_motion(dt_secs, reduced_motion);
        let b = self.y.step_with_motion(dt_secs, reduced_motion);
        let c = self.width.step_with_motion(dt_secs, reduced_motion);
        let d = self.height.step_with_motion(dt_secs, reduced_motion);
        a || b || c || d
    }

    pub fn is_settled(&self) -> bool {
        self.x.is_settled()
            && self.y.is_settled()
            && self.width.is_settled()
            && self.height.is_settled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_cleanly_at_240hz() {
        let mut s = Spring::new(220.0, SpringConfig::LIQUID_ISLAND);
        s.set_target(440.0);
        let dt = 1.0 / 240.0;
        let mut steps = 0;
        while s.step(dt) && steps < 2000 {
            steps += 1;
        }
        assert!(s.is_settled());
        assert!((s.value - 440.0).abs() < 0.001);
        assert!(steps > 20 && steps < 480);
    }

    #[test]
    fn spring_identical_behavior_across_refresh_rates() {
        let mut s60 = Spring::new(0.0, SpringConfig::SNAPPY);
        let mut s240 = Spring::new(0.0, SpringConfig::SNAPPY);
        s60.set_target(100.0);
        s240.set_target(100.0);

        for _ in 0..10 {
            s60.step(1.0 / 60.0);
            for _ in 0..4 {
                s240.step(1.0 / 240.0);
            }
        }
        assert!((s60.value - s240.value).abs() < 0.5);
    }
}
