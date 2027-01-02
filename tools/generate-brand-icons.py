from argparse import ArgumentParser
from pathlib import Path
from shutil import copyfile
from subprocess import run
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / 'site/public'
VIEWER = ROOT / 'apps/viewer-expo'
BRAND = VIEWER / 'assets/branding'
RES = VIEWER / 'android/app/src/main/res'
HOST = ROOT / 'apps/host-desktop/src-tauri/icons'
SVG = WEB / 'favicon.svg'
ET.register_namespace('', 'http://www.w3.org/2000/svg')


def render(svg, size, dest):
    run(['rsvg-convert', '-w', str(size), '-h', str(size), '-o', dest, svg], check=True)


ANDROID_LAUNCHER_SCALE = 0.875
ADAPTIVE_LAYER_SCALE = 0.575


def variant(path, *, clear=False, scale=1, circle=False):
    doc = ET.parse(SVG)
    root = doc.getroot()
    plate = root.find("*[@id='backplate']")
    if clear:
        root.remove(plate)
    elif circle:
        plate.set('rx', '16')
    if scale != 1:
        inset = 16 * (1 - scale)
        root.find("*[@id='panes']").set('transform', f'translate({inset:g} {inset:g}) scale({scale:g})')
    doc.write(path, encoding='utf-8')


def mask(src, dest):
    run(['magick', src, '-channel', 'RGB', '-evaluate', 'set', '100%', '+channel', '-strip', f'PNG32:{dest}'], check=True)


parser = ArgumentParser()
parser.add_argument('--android-only', action='store_true')
android_only = parser.parse_args().android_only

with TemporaryDirectory() as directory:
    tmp = Path(directory)
    source = BRAND / 'leftcar-viewer-icon-source.png'
    foreground = BRAND / 'leftcar-viewer-icon-foreground.png'
    monochrome = BRAND / 'leftcar-viewer-icon-monochrome.png'
    mark = BRAND / 'leftcar-viewer-icon-mark.svg'
    variant(tmp / 'launcher.svg', scale=ANDROID_LAUNCHER_SCALE)
    variant(tmp / 'round.svg', circle=True, scale=ANDROID_LAUNCHER_SCALE)
    variant(tmp / 'adaptive.svg', clear=True, scale=ADAPTIVE_LAYER_SCALE * ANDROID_LAUNCHER_SCALE)
    variant(tmp / 'splash.svg', clear=True, scale=ADAPTIVE_LAYER_SCALE)
    render(tmp / 'launcher.svg', 1024, BRAND / 'leftcar-android-icon.png')
    render(tmp / 'splash.svg', 1024, BRAND / 'leftcar-viewer-splash.png')
    render(tmp / 'adaptive.svg', 1024, foreground)
    mask(foreground, monochrome)
    if not android_only:
        variant(mark, clear=True)
        render(SVG, 1024, source)
        render(mark, 32, tmp / 'panes.png')
        mask(tmp / 'panes.png', HOST / 'tray-template.png')
        render(SVG, 180, WEB / 'apple-touch-icon.png')
        run([ROOT / 'node_modules/.bin/tauri', 'icon', source, '-o', tmp / 'tauri', '--ios-color', '#09090b'], check=True)
        for generated in (tmp / 'tauri').rglob('*'):
            destination = HOST / generated.relative_to(tmp / 'tauri')
            if generated.is_file() and destination.is_file():
                copyfile(generated, destination)
        copyfile(HOST / 'icon.ico', WEB / 'favicon.ico')
    for density, launcher, layer, splash in [
        ('mdpi', 48, 108, 288), ('hdpi', 72, 162, 432), ('xhdpi', 96, 216, 576),
        ('xxhdpi', 144, 324, 864), ('xxxhdpi', 192, 432, 1152),
    ]:
        draw = RES / f'drawable-{density}'
        render(tmp / 'adaptive.svg', layer, draw / 'ic_launcher_foreground.png')
        mask(draw / 'ic_launcher_foreground.png', draw / 'ic_launcher_monochrome.png')
        render(tmp / 'splash.svg', splash, draw / 'splashscreen_logo.png')
        for name, svg in [('ic_launcher', tmp / 'launcher.svg'), ('ic_launcher_round', tmp / 'round.svg')]:
            render(svg, launcher, tmp / 'legacy.png')
            run(['magick', tmp / 'legacy.png', '-define', 'webp:lossless=true', RES / f'mipmap-{density}/{name}.webp'], check=True)

if not android_only:
    run(['node', ROOT / 'site/scripts/generate-og-image.mjs'], check=True)
