use crate::manifest::{LoopMode, Manifest, PlaybackTrigger};

/// Desktop environment state passed into [`PaiPlayer::update`] to enforce low-CPU guardrails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostContext {
    /// Whether the icon is currently visible (not off-screen or occluded by a fullscreen window).
    pub visible: bool,
    /// Whether the host dock/window currently has focus.
    pub focused: bool,
    /// Whether the pointer is currently hovering over this icon.
    pub hovered: bool,
}

impl Default for HostContext {
    fn default() -> Self {
        Self {
            visible: true,
            focused: true,
            hovered: false,
        }
    }
}

/// Stateful `.pai` v1 playback clock implementing loop modes, named states, and power-saving pauses.
#[derive(Debug, Clone)]
pub struct PaiPlayer {
    manifest: Manifest,
    total_frames: usize,
    active_state: Option<String>,
    current_frame: usize,
    direction_forward: bool,
    completed_loops: u32,
    accumulator_secs: f64,
    finished: bool,
}

impl PaiPlayer {
    pub fn new(manifest: Manifest, total_frames: usize) -> Self {
        let initial_state = if manifest.states.contains_key("idle") {
            Some("idle".to_string())
        } else {
            None
        };
        let mut player = Self {
            manifest,
            total_frames: total_frames.max(1),
            active_state: None,
            current_frame: 0,
            direction_forward: true,
            completed_loops: 0,
            accumulator_secs: 0.0,
            finished: false,
        };
        if let Some(state) = initial_state {
            let _ = player.set_state(Some(&state));
        }
        player
    }

    /// Switch to a named animation state (e.g., `"idle"`, `"hover"`, `"active"`), or `None` for the full range.
    pub fn set_state(&mut self, state_name: Option<&str>) -> bool {
        match state_name {
            None => {
                self.active_state = None;
                self.current_frame = 0;
                self.direction_forward = true;
                self.completed_loops = 0;
                self.accumulator_secs = 0.0;
                self.finished = false;
                true
            }
            Some(name) => {
                if let Some(st) = self.manifest.states.get(name) {
                    if self.active_state.as_deref() != Some(name) {
                        self.active_state = Some(name.to_string());
                        self.current_frame = (st.start_frame as usize).min(self.total_frames - 1);
                        self.direction_forward = true;
                        self.completed_loops = 0;
                        self.accumulator_secs = 0.0;
                        self.finished = false;
                    }
                    true
                } else {
                    false
                }
            }
        }
    }

    pub fn active_state(&self) -> Option<&str> {
        self.active_state.as_deref()
    }

    /// Current frame index (`0..total_frames`).
    pub fn current_frame(&self) -> usize {
        self.current_frame
    }

    /// Effective `(start_frame, end_frame)` inclusive range for the active state.
    pub fn active_range(&self) -> (usize, usize) {
        if let Some(ref name) = self.active_state {
            if let Some(st) = self.manifest.states.get(name) {
                let start = (st.start_frame as usize).min(self.total_frames - 1);
                let end = (st.end_frame as usize).min(self.total_frames - 1).max(start);
                return (start, end);
            }
        }
        (0, self.total_frames - 1)
    }

    /// Effective target FPS for the active state (or `0.0` when paused by host context).
    pub fn effective_fps(&self, ctx: HostContext) -> f32 {
        if !self.should_animate(ctx) || self.finished {
            return 0.0;
        }
        if let Some(ref name) = self.active_state {
            if let Some(st) = self.manifest.states.get(name) {
                if let Some(fps) = st.fps {
                    return fps;
                }
            }
        }
        self.manifest.fps
    }

    /// Returns true if playback is allowed under the current [`HostContext`].
    pub fn should_animate(&self, ctx: HostContext) -> bool {
        if self.manifest.playback.pause_when_hidden && !ctx.visible {
            return false;
        }
        if self.manifest.playback.pause_when_unfocused && !ctx.focused {
            return false;
        }
        match self.manifest.playback.trigger {
            PlaybackTrigger::Always => true,
            PlaybackTrigger::Hover => ctx.hovered,
            PlaybackTrigger::Focus => ctx.focused,
            PlaybackTrigger::HoverOrFocus => ctx.hovered || ctx.focused,
        }
    }

    /// Advance the animation clock by `dt_secs` seconds under `ctx`.
    /// Returns the current frame index to render.
    pub fn update(&mut self, dt_secs: f64, ctx: HostContext) -> usize {
        // Automatically switch between "hover" and "idle" states if both exist.
        if ctx.hovered && self.manifest.states.contains_key("hover") {
            let _ = self.set_state(Some("hover"));
        } else if !ctx.hovered && self.manifest.states.contains_key("idle") {
            let _ = self.set_state(Some("idle"));
        }

        let fps = self.effective_fps(ctx);
        if fps <= 0.0 || dt_secs <= 0.0 {
            return self.current_frame;
        }

        let (start, end) = self.active_range();
        if start == end {
            self.current_frame = start;
            return self.current_frame;
        }

        let frame_duration = 1.0 / (fps as f64);
        self.accumulator_secs += dt_secs;

        while self.accumulator_secs >= frame_duration && !self.finished {
            self.accumulator_secs -= frame_duration;
            self.step_one_frame(start, end);
        }

        self.current_frame
    }

    fn step_one_frame(&mut self, start: usize, end: usize) {
        let max_repeat = self.manifest.loop_config.repeat;
        match self.manifest.loop_config.mode {
            LoopMode::Once => {
                if self.current_frame < end {
                    self.current_frame += 1;
                } else {
                    self.finished = true;
                }
            }
            LoopMode::Loop => {
                if self.current_frame < end {
                    self.current_frame += 1;
                } else {
                    self.completed_loops += 1;
                    if max_repeat > 0 && self.completed_loops >= max_repeat {
                        self.finished = true;
                    } else {
                        self.current_frame = start;
                    }
                }
            }
            LoopMode::PingPong => {
                if self.direction_forward {
                    if self.current_frame < end {
                        self.current_frame += 1;
                    } else {
                        self.direction_forward = false;
                        self.current_frame = end.saturating_sub(1).max(start);
                    }
                } else if self.current_frame > start {
                    self.current_frame -= 1;
                } else {
                    self.completed_loops += 1;
                    if max_repeat > 0 && self.completed_loops >= max_repeat {
                        self.finished = true;
                    } else {
                        self.direction_forward = true;
                        self.current_frame = (start + 1).min(end);
                    }
                }
            }
        }
    }
}
