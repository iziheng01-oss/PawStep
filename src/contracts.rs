//! Shared, platform-independent boundary. XY in physical pixels, Z above ground.
#![allow(dead_code)]
use crate::{clips::ClipId, pose::Pose};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub min: Point,
    pub max: Point,
}
#[derive(Clone, Copy, Debug)]
pub struct World<'a> {
    pub now: f64,
    pub dt: f32,
    pub scale: f32,
    pub center: Point,
    pub pointer: Point,
    pub areas: &'a [Area],
    pub footprint: Point,
    pub rest: Point,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stimulus {
    None,
    Working,
    Hover,
    Tap,
    Pet,
    Placed,
    Tossed,
    Shaken,
    Interrupted,
}
#[derive(Clone, Copy, Debug)]
pub struct Character {
    pub lively: bool,
    pub activity: u8,
    pub curiosity: u8,
    pub sleepy: u8,
    pub social: bool,
    pub avoid: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct Intent {
    pub target: Point,
    pub clip: ClipId,
    pub hold_s: f32,
    pub gaze: Option<Point>,
}
pub trait Behavior {
    fn new(seed: u64) -> Self;
    fn decide(&mut self, world: World<'_>, prefs: Character, event: Stimulus) -> Intent;
}
#[derive(Clone, Copy, Debug)]
pub enum Input {
    Grab,
    Move,
    Release,
    Cancel,
    Tick,
}
#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    pub power: f32,
    pub sway: f32,
    pub bounce: f32,
}
impl Default for Tuning {
    fn default() -> Self {
        Self {
            power: 1.,
            sway: 1.,
            bounce: 0.30,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Ground,
    Held,
    Flight,
    Landed,
}
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub stage: Stage,
    pub ground: Point,
    pub height: f32,
    pub tilt_rad: f32,
    pub velocity: Point,
    pub vz: f32,
    pub impact: f32,
    pub dizzy: bool,
}
pub trait Dynamics {
    fn new() -> Self;
    fn step(&mut self, world: World<'_>, event: Input, prefs: Tuning) -> Motion;
}
#[derive(Clone, Copy, Debug)]
pub enum Gesture {
    Breathe,
    Blink,
    Twitch,
    Wag,
    Look,
    Sniff,
    Groom,
    Shake,
    Relax,
    Dream,
    Pet,
    Hang,
    Right,
    Land,
}
#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub gesture: Gesture,
    pub elapsed: f32,
    pub progress: f32,
    pub weight: f32,
    pub motion: Motion,
}
pub trait Animator {
    fn apply(base: Pose, layer: Layer) -> Pose;
}
