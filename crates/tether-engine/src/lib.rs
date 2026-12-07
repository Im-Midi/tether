pub mod engine;
pub mod pty;
pub mod screen;
pub mod tun;
pub mod ui_bridge;

pub use engine::{
    EngineConfig, EngineSnapshot, FileTransferResult, LivePeerView, TerminalExecResult,
    TetherEngine, UiEvent,
};
pub use tun::{NetworkMode, TunStatus};
pub use ui_bridge::serve_ui_bridge;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_capture_produces_valid_jpeg() {
        let res = screen::capture_desktop_jpeg("smooth");
        assert!(res.is_ok(), "desktop screen capture failed: {:?}", res.err());
        let (w, h, bytes) = res.unwrap();
        assert!(w > 0 && h > 0);
        assert!(bytes.len() > 100);
        // JPEG SOI marker 0xFF 0xD8
        assert_eq!(&bytes[0..2], &[0xFF, 0xD8]);
    }
}
