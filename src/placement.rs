/// A window's most recent non-minimized, non-fullscreen placement. Dimensions
/// and optional outer position are logical units. Wayland controls positioning.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WindowPlacement {
    pub width: u32,
    pub height: u32,
    pub position: Option<[i32; 2]>,
    pub maximized: bool,
}
