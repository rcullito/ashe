pub mod guidance;
pub mod rewrite;
pub mod valhalla;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub lat: f64,
    pub lon: f64,
}
