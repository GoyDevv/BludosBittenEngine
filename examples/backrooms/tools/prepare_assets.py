#!/usr/bin/env python3
import math
import os
import struct
import wave
from pathlib import Path

from PIL import Image, ImageEnhance, ImageFilter, ImageOps

ROOT = Path(__file__).resolve().parents[1]
SRC = Path("/tmp/bbe-assets")
TEX = ROOT / "textures"
AUD = ROOT / "audio"


def save_jpg(im, path, size=1024, quality=84):
    im = im.convert("RGB")
    im = ImageOps.fit(im, (size, size), method=Image.Resampling.LANCZOS)
    path.parent.mkdir(parents=True, exist_ok=True)
    im.save(path, "JPEG", quality=quality, optimize=True)


def save_map(src, path, size=1024):
    im = Image.open(src)
    save_jpg(im, path, size=size, quality=86)


def tint_yellow(im, amount=0.42):
    im = im.convert("RGB")
    px = im.load()
    w, h = im.size
    for y in range(h):
        for x in range(w):
            r, g, b = px[x, y]
            r = min(255, int(r * (1.0 + 0.18 * amount) + 28 * amount))
            g = min(255, int(g * (1.0 + 0.10 * amount) + 18 * amount))
            b = max(0, int(b * (1.0 - 0.38 * amount) - 8 * amount))
            px[x, y] = (r, g, b)
    return im


def stain(base, overlay, strength=0.28):
    base = base.convert("RGB")
    overlay = ImageOps.fit(overlay.convert("L"), base.size, method=Image.Resampling.LANCZOS)
    overlay = ImageEnhance.Contrast(overlay).enhance(1.4)
    px = base.load()
    ox = overlay.load()
    w, h = base.size
    for y in range(h):
        for x in range(w):
            r, g, b = px[x, y]
            k = ox[x, y] / 255.0
            damp = 1.0 - strength * (1.0 - k)
            px[x, y] = (int(r * damp), int(g * damp * 0.98), int(b * damp * 0.90))
    return base


def write_wav(path, samples, rate=44100):
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "w") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(rate)
        frames = b"".join(struct.pack("<h", max(-32767, min(32767, int(s * 32767)))) for s in samples)
        wf.writeframes(frames)


def hum_loop(seconds=4.0, rate=44100):
    n = int(seconds * rate)
    out = []
    for i in range(n):
        t = i / rate
        buzz = (
            0.22 * math.sin(2 * math.pi * 120.0 * t)
            + 0.12 * math.sin(2 * math.pi * 240.0 * t)
            + 0.07 * math.sin(2 * math.pi * 360.0 * t)
            + 0.04 * math.sin(2 * math.pi * 60.0 * t)
        )
        flicker = 0.85 + 0.15 * math.sin(2 * math.pi * 7.5 * t)
        noise = 0.015 * math.sin(2 * math.pi * 1733.0 * t + 0.3 * math.sin(t * 19.0))
        env = 1.0
        fade = int(0.04 * rate)
        if i < fade:
            env = i / fade
        elif i > n - fade:
            env = (n - i) / fade
        out.append((buzz * flicker + noise) * env * 0.55)
    return out


def ogg_to_wav(src, dst):
    dst.parent.mkdir(parents=True, exist_ok=True)
    os.system(f'ffmpeg -y -hide_banner -loglevel error -i "{src}" -ac 1 -ar 44100 "{dst}"')


def main():
    wall = Image.open(SRC / "Wallpaper001B" / "Wallpaper001B_1K-JPG_Color.jpg")
    wall_dmg = Image.open(SRC / "Wallpaper001C" / "Wallpaper001C_1K-JPG_Color.jpg")
    carpet = Image.open(SRC / "Carpet016" / "Carpet016_1K-JPG_Color.jpg")
    ceiling = Image.open(SRC / "OfficeCeiling001" / "OfficeCeiling001_1K-JPG_Color.jpg")
    metal = Image.open(SRC / "Metal032" / "Metal032_1K-JPG_Color.jpg")
    plaster = Image.open(SRC / "PaintedPlaster017" / "PaintedPlaster017_1K-JPG_Color.jpg")

    wall = tint_yellow(wall, 0.36)
    wall = stain(wall, wall_dmg, 0.55)
    wall = ImageEnhance.Contrast(wall).enhance(1.35)
    wall = ImageEnhance.Brightness(wall).enhance(0.84)
    save_jpg(wall, TEX / "wallpaper.jpg")
    save_map(SRC / "Wallpaper001B" / "Wallpaper001B_1K-JPG_NormalGL.jpg", TEX / "wallpaper_n.jpg")
    save_map(SRC / "Wallpaper001B" / "Wallpaper001B_1K-JPG_Roughness.jpg", TEX / "wallpaper_r.jpg")

    carpet = tint_yellow(carpet, 0.22)
    carpet = ImageEnhance.Brightness(carpet).enhance(0.96)
    carpet = ImageEnhance.Color(carpet).enhance(0.88)
    carpet = ImageEnhance.Contrast(carpet).enhance(1.12)
    save_jpg(carpet, TEX / "carpet.jpg")
    save_map(SRC / "Carpet016" / "Carpet016_1K-JPG_NormalGL.jpg", TEX / "carpet_n.jpg")
    save_map(SRC / "Carpet016" / "Carpet016_1K-JPG_Roughness.jpg", TEX / "carpet_r.jpg")

    ceiling = tint_yellow(ceiling, 0.10)
    ceiling = ImageEnhance.Brightness(ceiling).enhance(0.90)
    ceiling = ImageEnhance.Contrast(ceiling).enhance(1.45)
    save_jpg(ceiling, TEX / "ceiling.jpg")
    save_map(SRC / "OfficeCeiling001" / "OfficeCeiling001_1K-JPG_NormalGL.jpg", TEX / "ceiling_n.jpg")
    save_map(SRC / "OfficeCeiling001" / "OfficeCeiling001_1K-JPG_Roughness.jpg", TEX / "ceiling_r.jpg")

    save_jpg(metal, TEX / "door.jpg")
    save_map(SRC / "Metal032" / "Metal032_1K-JPG_NormalGL.jpg", TEX / "door_n.jpg")
    save_map(SRC / "Metal032" / "Metal032_1K-JPG_Roughness.jpg", TEX / "door_r.jpg")
    plaster = tint_yellow(plaster, 0.25)
    save_jpg(plaster, TEX / "trim.jpg")
    save_map(SRC / "PaintedPlaster017" / "PaintedPlaster017_1K-JPG_NormalGL.jpg", TEX / "trim_n.jpg")
    save_map(SRC / "PaintedPlaster017" / "PaintedPlaster017_1K-JPG_Roughness.jpg", TEX / "trim_r.jpg")

    lamp = Image.new("RGB", (256, 256), (255, 244, 196))
    save_jpg(lamp, TEX / "lamp.jpg", size=256, quality=80)

    ogg_to_wav(SRC / "alien_light.ogg", AUD / "hum_source.wav")
    write_wav(AUD / "fluorescent_hum.wav", hum_loop())
    for i, name in enumerate(["footstep_carpet_000", "footstep_carpet_001", "footstep_carpet_002", "footstep_carpet_003"]):
        ogg_to_wav(SRC / "kenney_impact" / f"{name}.ogg", AUD / f"footstep_{i}.wav")
    ogg_to_wav(SRC / "rpg" / "OGG" / "doorOpen_1.ogg", AUD / "door.wav")
    os.system(
        f'ffmpeg -y -hide_banner -loglevel error -i "{AUD / "hum_source.wav"}" -i "{AUD / "fluorescent_hum.wav"}" '
        f'-filter_complex "[0]volume=0.72[a];[1]volume=0.42[b];[a][b]amix=inputs=2:duration=shortest" '
        f'-t 8 -ac 1 -ar 44100 "{AUD / "hum_mix.wav"}"'
    )
    (AUD / "hum_mix.wav").replace(AUD / "fluorescent_hum.wav")
    (AUD / "hum_source.wav").unlink(missing_ok=True)
    print("assets prepared")


if __name__ == "__main__":
    main()
