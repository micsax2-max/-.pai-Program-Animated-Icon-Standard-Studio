use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{PaiError, Result};
use crate::header::MAX_DIMENSION;

pub const MANIFEST_SCHEMA_V1: &str = "pai.manifest.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LoopMode {
    Loop,
    PingPong,
    Once,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoopConfig {
    pub mode: LoopMode,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub repeat: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub crossfade_frames: u32,
}

impl Default for LoopConfig {
    fn default() -> Self {
        Self {
            mode: LoopMode::Loop,
            repeat: 0,
            crossfade_frames: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PlaybackTrigger {
    #[default]
    Always,
    Hover,
    Focus,
    HoverOrFocus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaybackConfig {
    #[serde(default)]
    pub trigger: PlaybackTrigger,
    #[serde(default = "default_true")]
    pub pause_when_hidden: bool,
    #[serde(default)]
    pub pause_when_unfocused: bool,
    #[serde(default = "default_max_dpr")]
    pub max_dpr: f32,
}

impl Default for PlaybackConfig {
    fn default() -> Self {
        Self {
            trigger: PlaybackTrigger::Always,
            pause_when_hidden: true,
            pause_when_unfocused: false,
            max_dpr: 2.0,
        }
    }
}

impl PlaybackConfig {
    pub fn is_default(&self) -> bool {
        self.trigger == PlaybackTrigger::Always
            && self.pause_when_hidden
            && !self.pause_when_unfocused
            && (self.max_dpr - 2.0).abs() < f32::EPSILON
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimationState {
    pub start_frame: u32,
    pub end_frame: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f32>,
}

/// Deterministic `pai.manifest.v1` metadata structure.
/// Uses `BTreeMap` for `states` so JSON output is always deterministically ordered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    #[serde(rename = "loop")]
    pub loop_config: LoopConfig,
    #[serde(default, skip_serializing_if = "PlaybackConfig::is_default")]
    pub playback: PlaybackConfig,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, AnimationState>,
}

impl Manifest {
    pub fn new(width: u32, height: u32, fps: f32) -> Self {
        Self {
            schema: MANIFEST_SCHEMA_V1.to_string(),
            name: None,
            author: None,
            width,
            height,
            fps,
            loop_config: LoopConfig::default(),
            playback: PlaybackConfig::default(),
            states: BTreeMap::new(),
        }
    }

    /// Validate manifest fields against `.pai` v1 rules.
    /// If `frame_count` is provided, also verifies all state ranges fit within `0..frame_count`.
    pub fn validate(&self, frame_count: Option<usize>) -> Result<()> {
        if self.schema != MANIFEST_SCHEMA_V1 {
            return Err(PaiError::InvalidManifest(format!(
                "schema must be \"{MANIFEST_SCHEMA_V1}\", got \"{}\"",
                self.schema
            )));
        }

        if self.width == 0 || self.width > MAX_DIMENSION {
            return Err(PaiError::InvalidManifest(format!(
                "width {} out of allowed range 1..={MAX_DIMENSION}",
                self.width
            )));
        }
        if self.height == 0 || self.height > MAX_DIMENSION {
            return Err(PaiError::InvalidManifest(format!(
                "height {} out of allowed range 1..={MAX_DIMENSION}",
                self.height
            )));
        }

        if !self.fps.is_finite() || self.fps < 1.0 || self.fps > 60.0 {
            return Err(PaiError::InvalidManifest(format!(
                "fps {} out of allowed range 1.0..=60.0",
                self.fps
            )));
        }

        if !self.playback.max_dpr.is_finite()
            || self.playback.max_dpr < 1.0
            || self.playback.max_dpr > 4.0
        {
            return Err(PaiError::InvalidManifest(format!(
                "playback.max_dpr {} out of allowed range 1.0..=4.0",
                self.playback.max_dpr
            )));
        }

        for (state_name, state) in &self.states {
            if state_name.trim().is_empty() {
                return Err(PaiError::InvalidManifest(
                    "state name cannot be empty".into(),
                ));
            }
            if state.end_frame < state.start_frame {
                return Err(PaiError::InvalidManifest(format!(
                    "state \"{state_name}\" has end_frame ({}) < start_frame ({})",
                    state.end_frame, state.start_frame
                )));
            }
            if let Some(fps) = state.fps {
                if !fps.is_finite() || fps < 1.0 || fps > 60.0 {
                    return Err(PaiError::InvalidManifest(format!(
                        "state \"{state_name}\" fps {fps} out of allowed range 1.0..=60.0"
                    )));
                }
            }
            if let Some(total) = frame_count {
                if (state.end_frame as usize) >= total {
                    return Err(PaiError::InvalidManifest(format!(
                        "state \"{state_name}\" end_frame ({}) exceeds frame_count ({total})",
                        state.end_frame
                    )));
                }
            }
        }

        Ok(())
    }

    /// Serialize deterministically to compact UTF-8 JSON bytes.
    pub fn to_deterministic_json(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(self)?)
    }
}

fn default_true() -> bool {
    true
}

fn default_max_dpr() -> f32 {
    2.0
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}
