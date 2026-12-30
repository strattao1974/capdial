"""Draws CapDial's icons and packs them into capdial.ico and capdial-paused.ico.

Needs Pillow and Microsoft Edge. The sizes up to 32 px use a simpler, bolder drawing.
Run it from any folder: python assets/make_icon.py
"""
import math, subprocess, sys, tempfile
from pathlib import Path
from PIL import Image

HERE = Path(__file__).resolve().parent
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
START, SWEEP, LEVEL = 135, 270, 0.70

BLUE = dict(a="#4F7DFF", b="#35D6FF", glow="#3FA9FF", track="#1B2230", dot="#35D6FF")
GREY = dict(a="#7E8693", b="#A9B0BC", glow="#8A92A0", track="#1F232B", dot="#8A92A0")


def point(r, deg):
    t = math.radians(deg)
    return 512 + r * math.cos(t), 512 + r * math.sin(t)


def arc(r, frm, to):
    (x0, y0), (x1, y1) = point(r, frm), point(r, to)
    return f"M{x0:.1f} {y0:.1f}A{r} {r} 0 {int(to - frm > 180)} 1 {x1:.1f} {y1:.1f}"


def svg(c, small):
    at = START + SWEEP * LEVEL
    r, w, cap = (424, 150, 268) if small else (430, 84, 318)
    (x0, y0), (x1, y1) = (point(cap * 0.42, at), point(cap * 0.80, at)) if small else (point(cap * 0.60, at), point(cap * 0.84, at))
    glow = "" if small else f'<path d="{arc(r, START, at)}" stroke="{c["glow"]}" stroke-width="{w}" stroke-linecap="round" fill="none" filter="url(#glow)" opacity=".75"/>'
    grip = "" if small else "".join(
        '<line x1="{:.1f}" y1="{:.1f}" x2="{:.1f}" y2="{:.1f}" stroke="#0B0E14" stroke-opacity=".34" stroke-width="9"/>'.format(*point(cap - 34, d), *point(cap - 6, d)) for d in range(0, 360, 8))
    dish = "" if small else f'<circle cx="512" cy="512" r="{cap - 46}" fill="url(#dish)"/><circle cx="512" cy="512" r="{cap - 46}" fill="none" stroke="#fff" stroke-opacity=".55" stroke-width="5"/>'
    shadow = "" if small else f'<circle cx="512" cy="536" r="{cap}" fill="#000" opacity=".55" filter="url(#soft)"/>'
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024"><defs>
<linearGradient id="arc" gradientUnits="userSpaceOnUse" x1="120" y1="800" x2="900" y2="260"><stop offset="0" stop-color="{c["a"]}"/><stop offset="1" stop-color="{c["b"]}"/></linearGradient>
<linearGradient id="cap" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FBFCFE"/><stop offset=".5" stop-color="#C9D0DA"/><stop offset="1" stop-color="#8B94A3"/></linearGradient>
<linearGradient id="dish" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#A9B2BF"/><stop offset=".55" stop-color="#D5DBE3"/><stop offset="1" stop-color="#F4F6F9"/></linearGradient>
<filter id="glow" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="22"/></filter>
<filter id="soft" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="20"/></filter></defs>
<circle cx="512" cy="512" r="{r + w / 2 + (0 if small else 8)}" fill="#10141C"/>
<path d="{arc(r, START, START + SWEEP)}" stroke="{'#39435A' if small else '#2A3346'}" stroke-width="{w if small else w - 26}" stroke-linecap="round" fill="none"/>
{glow}<path d="{arc(r, START, at)}" stroke="url(#arc)" stroke-width="{w if small else w - 26}" stroke-linecap="round" fill="none"/>
{shadow}<circle cx="512" cy="512" r="{cap}" fill="url(#cap)"/>{grip}{dish}
<line x1="{x0:.1f}" y1="{y0:.1f}" x2="{x1:.1f}" y2="{y1:.1f}" stroke="{'#10141C' if small else c["a"]}" stroke-width="{104 if small else 44}" stroke-linecap="round"/>
</svg>'''


def render(source, folder, name):
    page, png = folder / f"{name}.html", folder / f"{name}.png"
    page.write_text(f"<style>html,body{{margin:0;background:transparent}}svg{{display:block}}</style>{source}", encoding="utf-8")
    subprocess.run([EDGE, "--headless=new", "--disable-gpu", f"--user-data-dir={folder / ('profile-' + name)}", "--no-first-run", "--hide-scrollbars", "--force-device-scale-factor=1",
                    "--default-background-color=00000000", "--window-size=1024,1024", f"--screenshot={png}", page.as_uri()], check=True, timeout=40, capture_output=True)
    return Image.open(png).convert("RGBA").crop((0, 0, 1024, 1024))


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as t:
        for name, colours in (("capdial", BLUE), ("capdial-paused", GREY)):
            large, small = (render(svg(colours, s), Path(t), f"{name}-{s}") for s in (False, True))
            frames = [(small if n <= 32 else large).resize((n, n), Image.LANCZOS) for n in SIZES]
            frames[-1].save(HERE / f"{name}.ico", sizes=[(n, n) for n in SIZES], append_images=frames[:-1])
            large.resize((512, 512), Image.LANCZOS).save(HERE / f"{name}.png")


if __name__ == "__main__":
    sys.exit(main())
