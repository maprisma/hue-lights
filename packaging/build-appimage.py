#!/usr/bin/env python3
"""Build the Maprisma Lights AppImage: dist/Maprisma-Lights-<version>-x86_64.AppImage and its SHA-256.

Builds the release binaries with cargo, stages an AppDir with the standalone --window desktop entry,
icons, helper Python scripts under usr/share/maprisma-hue-lights/scripts, and AppRun, then packs it
with the pinned appimagetool and runtime (no downloads while building):

    packaging/build-appimage.py [--tool <appimagetool>] [--runtime <runtime-x86_64>] [--skip-build]

The AppDir top (desktop entry, icon, .DirIcon, AppRun), appimagetool and the checksum are done by
packaging/appimage.py, a byte-identical copy of maprisma-kit-rs tools/appimage.py (never edit it here:
the kit's tools/check-appimage.py compares the copies, `--write` refreshes them); this script builds
the binaries and lays out usr/. The AppRun text stays here: it puts only usr/bin on PATH (no
XDG_DATA_DIRS), which the shared apprun() does not write.
"""
import argparse
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True  # no packaging/__pycache__ from the import below
import appimage  # noqa: E402  (packaging/appimage.py)

APP_ID = 'io.github.ubruckhaus.CosmicMaprismaHueLights'
DESKTOP_ID = f'{APP_ID}.Window'
DESKTOP = f'''[Desktop Entry]
Type=Application
Name=Maprisma Lights
Name[de]=Maprisma Lights
Name[fr]=Maprisma Lights
Name[es]=Maprisma Lights
Name[it]=Maprisma Lights
Name[pt]=Maprisma Lights
Name[nl]=Maprisma Lights
Name[pl]=Maprisma Lights
Comment=Multi-brand smart lighting & Visual Floorplan Studio
Comment[de]=Smarte Beleuchtung für mehrere Marken & Grundriss-Studio
Comment[fr]=Éclairage connecté multimarque et Studio Plan
Comment[es]=Iluminación inteligente multimarca y estudio de planos
Comment[it]=Illuminazione smart multimarca e studio planimetrie
Comment[pt]=Iluminação inteligente multimarca e estúdio de plantas
Comment[nl]=Slimme verlichting voor meerdere merken en plattegrondstudio
Comment[pl]=Inteligentne oświetlenie wielu marek i studio planów
Exec=maprisma-hue-lights --window
Icon={APP_ID}
Terminal=false
Categories=Utility;
StartupWMClass={DESKTOP_ID}
'''

APPRUN = '''#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
export PATH="$here/usr/bin:$PATH"
if [ "$#" -eq 0 ]; then
    exec "$here/usr/bin/maprisma-hue-lights" --window
fi
exec "$here/usr/bin/maprisma-hue-lights" "$@"
'''


def version() -> str:
    return tomllib.loads((ROOT / 'Cargo.toml').read_text())['package']['version']


def install_file(src: Path, dst: Path, mode: int) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst)
    dst.chmod(mode)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--tool', type=Path, help='appimagetool (default: the pinned, checked one)')
    parser.add_argument('--runtime', type=Path, help='type2 runtime (default: the pinned, checked one)')
    parser.add_argument('--skip-build', action='store_true')
    args = parser.parse_args()

    ver = version()
    try:
        tool, runtime = appimage.tools(args.tool, args.runtime)
    except appimage.AppImageError as error:
        sys.exit(f'Error: {error}')

    if not args.skip_build:
        subprocess.run(['cargo', 'build', '--release'], cwd=ROOT, check=True)

    release = ROOT / 'target/release'
    dist = ROOT / 'dist'
    dist.mkdir(exist_ok=True)
    out = dist / f'Maprisma-Lights-{ver}-x86_64.AppImage'

    with tempfile.TemporaryDirectory(prefix='appimage-usr-', dir=dist) as temp:
        usr = Path(temp) / 'usr'
        usr_bin = usr / 'bin'
        usr_share = usr / 'share'
        scripts_dir = usr_share / 'maprisma-hue-lights/scripts'
        icons_dir = usr_share / 'icons/hicolor/scalable/apps'
        apps_dir = usr_share / 'applications'

        for name in ('maprisma-hue-lights', 'maprisma-hue-lights-tray'):
            install_file(release / name, usr_bin / name, 0o755)
        (usr_bin / 'maprisma-lights').symlink_to('maprisma-hue-lights')

        for name, mode in (
            ('hue-lights.py', 0o644),
            ('hue_platform.py', 0o644),
            ('hue_providers.py', 0o644),
            ('hue-ai.py', 0o644),
            ('hue-mcp.py', 0o755),
        ):
            src = ROOT / 'scripts' / name
            if src.is_file():
                install_file(src, scripts_dir / name, mode)
        if (scripts_dir / 'hue-mcp.py').is_file():
            (usr_bin / 'maprisma-hue-mcp').symlink_to('../share/maprisma-hue-lights/scripts/hue-mcp.py')

        main_icon = ROOT / f'data/icons/{APP_ID}-symbolic.svg'
        install_file(main_icon, icons_dir / f'{APP_ID}-symbolic.svg', 0o644)
        install_file(main_icon, icons_dir / f'{APP_ID}.svg', 0o644)
        install_file(ROOT / 'data/icons/hue-bulb-off-symbolic.svg', icons_dir / f'{APP_ID}-off-symbolic.svg', 0o644)
        install_file(ROOT / 'data/icons/hue-bulb-active-symbolic.svg', icons_dir / f'{APP_ID}-active-symbolic.svg', 0o644)

        apps_dir.mkdir(parents=True, exist_ok=True)
        desktop = apps_dir / f'{DESKTOP_ID}.desktop'
        desktop.write_text(DESKTOP)
        try:
            digest = appimage.build(out=out, desktop=desktop, icon=icons_dir / f'{APP_ID}.svg',
                                    apprun=APPRUN, usr=usr, license_file=ROOT / 'LICENSE',
                                    tool=tool, runtime=runtime)
        except appimage.AppImageError as error:
            sys.exit(f'Error: {error}')

    print(f'\n{out}\nsha256 {digest}')


if __name__ == '__main__':
    main()
