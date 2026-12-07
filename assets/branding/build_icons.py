import os
import shutil
from PIL import Image, ImageDraw

ROOT = r"f:\设计\SynologyDrive\程序\Windows\远程连接软件"
ARTIFACT_DIR = r"C:\Users\Administrator\.gemini\antigravity\brain\eb3a49d3-5aaf-4355-b55f-aaa4b709cf6a"

DESKTOP_SRC = os.path.join(ARTIFACT_DIR, "tether_app_icon_1796643509067.jpg")
INSTALLER_SRC = os.path.join(ARTIFACT_DIR, "tether_installer_icon_1796643515829.jpg")

BRANDING_DIR = os.path.join(ROOT, "assets", "branding")
ICONS_DIR = os.path.join(ROOT, "src-tauri", "icons")
RELEASE_ICONS_DIR = os.path.join(ROOT, "release-builds", "icons")
UPLOAD_DIR = os.path.join(ARTIFACT_DIR, "browser_sandbox", "uploads")

for d in (BRANDING_DIR, ICONS_DIR, RELEASE_ICONS_DIR, UPLOAD_DIR):
    os.makedirs(d, exist_ok=True)


def make_squircle_icon(src_path: str, size: int = 1024, radius_ratio: float = 0.225) -> Image.Image:
    im = Image.open(src_path).convert("RGBA")
    w, h = im.size
    side = min(w, h)
    left = (w - side) // 2
    top = (h - side) // 2
    im = im.crop((left, top, left + side, top + side))
    im = im.resize((size, size), Image.Resampling.LANCZOS)

    # 4x supersampled rounded-rectangle mask for razor-smooth edges
    ss = size * 4
    mask_big = Image.new("L", (ss, ss), 0)
    draw_m = ImageDraw.Draw(mask_big)
    pad = int(ss * 0.025)
    rad = int((ss - 2 * pad) * radius_ratio)
    draw_m.rounded_rectangle([pad, pad, ss - pad, ss - pad], radius=rad, fill=255)
    mask = mask_big.resize((size, size), Image.Resampling.LANCZOS)

    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    out.paste(im, (0, 0), mask)

    # Subtle 1px-equivalent hairline inner rim highlight (Incipit obsidian craft)
    rim_big = Image.new("RGBA", (ss, ss), (0, 0, 0, 0))
    draw_r = ImageDraw.Draw(rim_big)
    draw_r.rounded_rectangle(
        [pad + 2, pad + 2, ss - pad - 2, ss - pad - 2],
        radius=max(1, rad - 2),
        outline=(255, 255, 255, 32),
        width=8,
    )
    rim = rim_big.resize((size, size), Image.Resampling.LANCZOS)
    out = Image.alpha_composite(out, rim)
    return out


def save_windows_ico(img_1024: Image.Image, out_ico: str) -> None:
    # Critical NSIS rule: base image MUST be 256x256 RGBA so makensis accepts the ICO cleanly
    base_256 = img_1024.resize((256, 256), Image.Resampling.LANCZOS)
    base_256.save(
        out_ico,
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )


def main() -> None:
    shutil.copy2(DESKTOP_SRC, os.path.join(BRANDING_DIR, "desktop-icon-raw.jpg"))
    shutil.copy2(INSTALLER_SRC, os.path.join(BRANDING_DIR, "installer-icon-raw.jpg"))

    desktop_1024 = make_squircle_icon(DESKTOP_SRC, 1024)
    installer_1024 = make_squircle_icon(INSTALLER_SRC, 1024)

    desktop_png = os.path.join(BRANDING_DIR, "desktop-icon-1024.png")
    installer_png = os.path.join(BRANDING_DIR, "installer-icon-1024.png")
    desktop_1024.save(desktop_png, format="PNG")
    installer_1024.save(installer_png, format="PNG")

    # Save spec-compliant multi-resolution Windows ICOs
    desktop_ico = os.path.join(ICONS_DIR, "icon.ico")
    installer_ico = os.path.join(ICONS_DIR, "installer-icon.ico")
    save_windows_ico(desktop_1024, desktop_ico)
    save_windows_ico(installer_1024, installer_ico)

    # Also save desktop PNGs for Tauri bundle
    desktop_1024.resize((32, 32), Image.Resampling.LANCZOS).save(os.path.join(ICONS_DIR, "32x32.png"))
    desktop_1024.resize((128, 128), Image.Resampling.LANCZOS).save(os.path.join(ICONS_DIR, "128x128.png"))
    desktop_1024.resize((256, 256), Image.Resampling.LANCZOS).save(os.path.join(ICONS_DIR, "128x128@2x.png"))

    # Copy standalone icons into release-builds/icons/
    shutil.copy2(desktop_ico, os.path.join(RELEASE_ICONS_DIR, "Tether-Desktop.ico"))
    shutil.copy2(installer_ico, os.path.join(RELEASE_ICONS_DIR, "Tether-Installer.ico"))
    shutil.copy2(desktop_png, os.path.join(RELEASE_ICONS_DIR, "Tether-Desktop-1024.png"))
    shutil.copy2(installer_png, os.path.join(RELEASE_ICONS_DIR, "Tether-Installer-1024.png"))

    # Copy polished icons to artifact dir for user-facing delivery report
    shutil.copy2(desktop_png, os.path.join(ARTIFACT_DIR, "tether_desktop_icon_final.png"))
    shutil.copy2(installer_png, os.path.join(ARTIFACT_DIR, "tether_installer_icon_final.png"))

    # Stage reference images into browser_sandbox/uploads for Google Flow
    shutil.copy2(desktop_png, os.path.join(UPLOAD_DIR, "tether_icon.png"))
    ui_shot = os.path.join(ARTIFACT_DIR, "tether_live_fullstack.png")
    if os.path.exists(ui_shot):
        shutil.copy2(ui_shot, os.path.join(UPLOAD_DIR, "tether_ui.png"))

    print("ICON_MASTERING_OK")


if __name__ == "__main__":
    main()
