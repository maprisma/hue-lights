#!/usr/bin/env python3
"""Build the Maprisma Lights AppImage: dist/Maprisma-Lights-<version>-x86_64.AppImage and its SHA-256.

Builds the release binaries with cargo, stages an AppDir with the standalone --window desktop entry,
icons, helper Python scripts under usr/share/maprisma-hue-lights/scripts, and AppRun, then packs it
with the pinned appimagetool and runtime (no downloads while building):

    packaging/build-appimage.py [--tool <appimagetool>] [--runtime <runtime-x86_64>] [--skip-build]
"""
import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP_ID = 'io.github.ubruckhaus.CosmicMaprismaHueLights'
DESKTOP_ID = f'{APP_ID}.Window'
TOOL = Path.home() / 'Applications/appimagetool-1.9.1-x86_64.AppImage'
TOOL_SHA = 'ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0'
RUNTIME = Path.home() / 'Applications/appimage-runtime-20251108-x86_64'
RUNTIME_SHA = '2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d'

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


def checked(path: Path, sha: str) -> Path:
    if not path.is_file():
        sys.exit(f'{path} is missing')
    if hashlib.sha256(path.read_bytes()).hexdigest() != sha:
        sys.exit(f'{path} is not the pinned file (SHA-256 differs)')
    return path


def version() -> str:
    return tomllib.loads((ROOT / 'Cargo.toml').read_text())['package']['version']


def install_file(src: Path, dst: Path, mode: int) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst)
    dst.chmod(mode)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--tool', type=Path, default=TOOL)
    parser.add_argument('--runtime', type=Path, default=RUNTIME)
    parser.add_argument('--skip-build', action='store_true')
    args = parser.parse_args()

    ver = version()
    tool = checked(args.tool, TOOL_SHA) if args.tool == TOOL else args.tool
    runtime = checked(args.runtime, RUNTIME_SHA) if args.runtime == RUNTIME else args.runtime

    if not args.skip_build:
        subprocess.run(['cargo', 'build', '--release'], cwd=ROOT, check=True)

    release = ROOT / 'target/release'
    dist = ROOT / 'dist'
    dist.mkdir(exist_ok=True)
    out = dist / f'Maprisma-Lights-{ver}-x86_64.AppImage'

    with tempfile.TemporaryDirectory(prefix='appimage-', dir=dist) as temp:
        appdir = Path(temp) / 'MaprismaLights.AppDir'
        usr_bin = appdir / 'usr/bin'
        usr_share = appdir / 'usr/share'
        scripts_dir = usr_share / 'maprisma-hue-lights/scripts'
        icons_dir = usr_share / 'icons/hicolor/scalable/apps'
        apps_dir = usr_share / 'applications'

        for name in ('maprisma-hue-lights', 'maprisma-hue-lights-tray'):
            install_file(release / name, usr_bin / name, 0o755)
        (usr_bin / 'maprisma-lights').symlink_to('maprisma-hue-lights')

        for name, mode in (
            ('hue-lights.py', 0o644),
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
        install_file(ROOT / 'LICENSE', usr_share / 'LICENSE', 0o644)

        apps_dir.mkdir(parents=True, exist_ok=True)
        (apps_dir / f'{DESKTOP_ID}.desktop').write_text(DESKTOP)
        (appdir / f'{DESKTOP_ID}.desktop').write_text(DESKTOP)
        shutil.copy2(main_icon, appdir / f'{APP_ID}.svg')
        (appdir / '.DirIcon').symlink_to(f'{APP_ID}.svg')

        apprun = appdir / 'AppRun'
        apprun.write_text(APPRUN)
        apprun.chmod(0o755)

        out.unlink(missing_ok=True)
        env = {**os.environ, 'ARCH': 'x86_64', 'APPIMAGE_EXTRACT_AND_RUN': '1'}
        subprocess.run([str(tool), '--runtime-file', str(runtime), str(appdir), str(out)],
                       env=env, check=True)

    digest = hashlib.sha256(out.read_bytes()).hexdigest()
    (dist / f'{out.name}.sha256').write_text(f'{digest}  {out.name}\n')
    print(f'\n{out}\nsha256 {digest}')


if __name__ == '__main__':
    main()
