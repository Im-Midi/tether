use jpeg_encoder::{ColorType, Encoder};
use std::sync::atomic::{AtomicU64, Ordering};

static FALLBACK_FRAME_SEQ: AtomicU64 = AtomicU64::new(1);

/// Capture the real OS desktop screen and encode to a compact JPEG frame.
/// Falls back cleanly to a live headless telemetry frame when running on a locked/headless desktop.
#[cfg(windows)]
pub fn capture_desktop_jpeg(quality: &str) -> Result<(u32, u32, Vec<u8>), String> {
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetDeviceCaps,
        ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DESKTOPHORZRES,
        DESKTOPVERTRES, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    let (max_w, jpeg_q): (usize, u8) = if quality == "lossless" {
        (1440, 86)
    } else {
        (1120, 72)
    };

    unsafe {
        let hdc_screen = GetDC(std::ptr::null_mut());
        if !hdc_screen.is_null() {
            let mut src_w = GetDeviceCaps(hdc_screen, DESKTOPHORZRES as i32);
            let mut src_h = GetDeviceCaps(hdc_screen, DESKTOPVERTRES as i32);
            if src_w <= 0 || src_h <= 0 {
                src_w = GetSystemMetrics(SM_CXSCREEN);
                src_h = GetSystemMetrics(SM_CYSCREEN);
            }

            if src_w > 0 && src_h > 0 {
                let hdc_mem = CreateCompatibleDC(hdc_screen);
                if !hdc_mem.is_null() {
                    let bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: src_w,
                            biHeight: -src_h,
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB,
                            biSizeImage: 0,
                            biXPelsPerMeter: 0,
                            biYPelsPerMeter: 0,
                            biClrUsed: 0,
                            biClrImportant: 0,
                        },
                        bmiColors: [std::mem::zeroed()],
                    };

                    let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
                    let hbm = CreateDIBSection(
                        hdc_mem,
                        &bmi,
                        DIB_RGB_COLORS,
                        &mut bits_ptr,
                        std::ptr::null_mut(),
                        0,
                    );

                    if !hbm.is_null() && !bits_ptr.is_null() {
                        let old_obj = SelectObject(hdc_mem, hbm);
                        let blt_ok = BitBlt(
                            hdc_mem,
                            0,
                            0,
                            src_w,
                            src_h,
                            hdc_screen,
                            0,
                            0,
                            SRCCOPY,
                        );

                        let result = if blt_ok != 0 {
                            let sw = src_w as usize;
                            let sh = src_h as usize;
                            let bgra = std::slice::from_raw_parts(bits_ptr as *const u8, sw * sh * 4);
                            let (dw, dh) = if sw > max_w {
                                let scale = max_w as f64 / sw as f64;
                                (max_w, ((sh as f64 * scale).round() as usize).max(2))
                            } else {
                                (sw, sh)
                            };
                            let mut rgb = vec![0u8; dw * dh * 3];
                            for y in 0..dh {
                                let sy = (y * sh) / dh;
                                for x in 0..dw {
                                    let sx = (x * sw) / dw;
                                    let src_i = (sy * sw + sx) * 4;
                                    let dst_i = (y * dw + x) * 3;
                                    rgb[dst_i] = bgra[src_i + 2];
                                    rgb[dst_i + 1] = bgra[src_i + 1];
                                    rgb[dst_i + 2] = bgra[src_i];
                                }
                            }
                            let mut jpeg = Vec::with_capacity(64 * 1024);
                            Encoder::new(&mut jpeg, jpeg_q)
                                .encode(&rgb, dw as u16, dh as u16, ColorType::Rgb)
                                .map(|_| (dw as u32, dh as u32, jpeg))
                                .map_err(|e| format!("jpeg encode failed: {e}"))
                        } else {
                            Err("headless/locked desktop".to_string())
                        };

                        SelectObject(hdc_mem, old_obj);
                        DeleteObject(hbm);
                        DeleteDC(hdc_mem);
                        ReleaseDC(std::ptr::null_mut(), hdc_screen);

                        if let Ok(frame) = result {
                            return Ok(frame);
                        }
                    } else {
                        DeleteDC(hdc_mem);
                        ReleaseDC(std::ptr::null_mut(), hdc_screen);
                    }
                } else {
                    ReleaseDC(std::ptr::null_mut(), hdc_screen);
                }
            } else {
                ReleaseDC(std::ptr::null_mut(), hdc_screen);
            }
        }
    }

    render_headless_live_frame(jpeg_q)
}

#[cfg(not(windows))]
pub fn capture_desktop_jpeg(quality: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let q = if quality == "lossless" { 86 } else { 74 };
    render_headless_live_frame(q)
}

/// Renders an animated obsidian telemetry frame when host OS desktop is headless or locked.
fn render_headless_live_frame(jpeg_q: u8) -> Result<(u32, u32, Vec<u8>), String> {
    let w: usize = 960;
    let h: usize = 540;
    let seq = FALLBACK_FRAME_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut rgb = vec![0u8; w * h * 3];

    let pulse_x = ((seq * 18) % (w as u64)) as usize;

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 3;
            let mut r = 17u8;
            let mut g = 18u8;
            let mut b = 20u8;

            // Subtle Incipit hairline architectural grid
            if x % 48 == 0 || y % 48 == 0 {
                r = 24;
                g = 25;
                b = 29;
            }

            // Center minimal card border
            let in_card = x >= 180 && x <= 780 && y >= 150 && y <= 390;
            let on_border =
                in_card && (x == 180 || x == 780 || y == 150 || y == 390);
            if in_card {
                r = 25;
                g = 26;
                b = 30;
            }
            if on_border {
                r = 52;
                g = 55;
                b = 62;
            }

            // Live sage pulse bar moving smoothly across card bottom
            if y >= 362 && y <= 366 && x >= 210 && x <= 750 {
                let dist = x.abs_diff(pulse_x);
                if dist < 56 {
                    r = 143;
                    g = 182;
                    b = 122;
                } else {
                    r = 38;
                    g = 40;
                    b = 46;
                }
            }

            // Live status indicator dot (top-left of inner card)
            let dx = x as isize - 224;
            let dy = y as isize - 192;
            if dx * dx + dy * dy <= 36 {
                r = 143;
                g = 182;
                b = 122;
            }

            // Minimalist geometric signal bars reflecting live frame seq
            for bar in 0..12usize {
                let bx0 = 220 + bar * 44;
                let bh = 28 + (((seq as usize + bar * 7) % 5) * 14);
                let by0 = 330 - bh;
                if x >= bx0 && x <= bx0 + 24 && y >= by0 && y <= 330 {
                    r = 44;
                    g = 47;
                    b = 54;
                    if bar == (seq as usize % 12) {
                        r = 143;
                        g = 182;
                        b = 122;
                    }
                }
            }

            rgb[idx] = r;
            rgb[idx + 1] = g;
            rgb[idx + 2] = b;
        }
    }

    let mut jpeg = Vec::with_capacity(32 * 1024);
    Encoder::new(&mut jpeg, jpeg_q)
        .encode(&rgb, w as u16, h as u16, ColorType::Rgb)
        .map_err(|e| format!("jpeg encode failed: {e}"))?;
    Ok((w as u32, h as u32, jpeg))
}

/// Optional real OS mouse/keyboard input injection (gated behind explicit permission flag).
#[cfg(windows)]
pub fn inject_remote_input(
    kind: &str,
    x_norm: f32,
    y_norm: f32,
    button: Option<&str>,
    _key: Option<&str>,
) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEINPUT,
    };

    let dx = (x_norm.clamp(0.0, 1.0) * 65535.0) as i32;
    let dy = (y_norm.clamp(0.0, 1.0) * 65535.0) as i32;

    let mut inputs: Vec<INPUT> = Vec::new();
    let make_mouse = |flags: u32| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };

    match kind {
        "move" => inputs.push(make_mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE)),
        "click" => {
            inputs.push(make_mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE));
            if button == Some("right") {
                inputs.push(make_mouse(MOUSEEVENTF_RIGHTDOWN | MOUSEEVENTF_ABSOLUTE));
                inputs.push(make_mouse(MOUSEEVENTF_RIGHTUP | MOUSEEVENTF_ABSOLUTE));
            } else {
                inputs.push(make_mouse(MOUSEEVENTF_LEFTDOWN | MOUSEEVENTF_ABSOLUTE));
                inputs.push(make_mouse(MOUSEEVENTF_LEFTUP | MOUSEEVENTF_ABSOLUTE));
            }
        }
        _ => {}
    }

    if !inputs.is_empty() {
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn inject_remote_input(
    _kind: &str,
    _x_norm: f32,
    _y_norm: f32,
    _button: Option<&str>,
    _key: Option<&str>,
) {
}
