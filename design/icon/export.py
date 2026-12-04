import os
import shutil
import struct
import subprocess
import tempfile
from pathlib import Path

from PIL import Image


HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
WATCH = ROOT / "watch/bandtotp/assets"
RESOLUTION = 768


def find_browser():
    for name in (os.getenv("CHROME"), "chromium", "google-chrome", "chromium-browser",
                 "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"):
        if name and (browser := shutil.which(name)):
            return browser
    raise SystemExit("Set CHROME to a local Chromium or Google Chrome executable.")


def capture(browser, temp, variant):
    output = temp / f"{variant}.png"
    subprocess.run([
        browser, "--headless", "--disable-gpu", "--no-first-run", "--hide-scrollbars",
        "--disable-extensions", "--disable-background-networking", "--force-color-profile=srgb",
        "--force-device-scale-factor=1", "--default-background-color=00000000",
        "--window-size=900,960", f"--user-data-dir={temp / 'profile'}",
        f"--screenshot={output}", f"{(HERE / 'index.html').as_uri()}#{variant}",
    ], check=True, timeout=60)
    with Image.open(output) as screenshot:
        if screenshot.width < RESOLUTION or screenshot.height < RESOLUTION:
            raise ValueError("Incomplete artboard")
        image = screenshot.convert("RGBA").crop((0, 0, RESOLUTION, RESOLUTION))
    alpha = image.getchannel("A")
    if alpha.getpixel((0, 0)) != 0 or alpha.getpixel((384, 384)) != 255 or alpha.getbbox() != image.getbbox() or alpha.getbbox() != (0, 0, RESOLUTION, RESOLUTION):
        raise ValueError("Expected a transparent artboard with a full centered disc")
    return image


def export():
    browser = find_browser()
    with tempfile.TemporaryDirectory() as directory:
        temp = Path(directory)
        full = capture(browser, temp, "export")
        small = capture(browser, temp, "export-small")
    full.resize((256, 256), Image.Resampling.LANCZOS).save(ROOT / "companion/icon.png")
    for size, master, name in [(92, full, "bandtotp-mark-large.bin"), (54, small, "bandtotp-mark.bin")]:
        art = master.resize((size, size), Image.Resampling.LANCZOS)
        header = struct.pack("<BB5H", 0x19, 0x10, 0, size, size, size * 4, 0)
        (WATCH / name).write_bytes(header + art.tobytes("raw", "BGRA"))


if __name__ == "__main__":
    export()
