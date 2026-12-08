# -*- mode: python ; coding: utf-8 -*-
#
# Spécification PyInstaller du .app macOS (arm64, macOS 15+).
#
# Utilisée par scripts/build-macos.sh, qui fournit :
#   KAGESTREAM_VERSION  version affichée dans Info.plist (ex. 0.9.0)
#   KAGESTREAM_ICNS     icône .icns générée au build à partir de kagestream.png
# kagestream.spec reste le fichier du build Windows et de l'AppImage.

import os
from pathlib import Path

from PyInstaller.utils.hooks import (
    collect_data_files,
    collect_submodules,
    copy_metadata,
)


project_dir = Path(SPECPATH).resolve()
source_file = project_dir / 'kagestream.py'
assets_dir = project_dir / 'assets'

# Aucun identifiant d'application n'existe dans le code (pas de
# Gtk.Application) : celui-ci sert uniquement au bundle macOS.
BUNDLE_ID = 'io.github.zeima08.kagestream'

version = os.environ.get('KAGESTREAM_VERSION')
if not version:
    raise SystemExit(
        'KAGESTREAM_VERSION est vide : lance scripts/build-macos.sh '
        'plutôt que PyInstaller directement.'
    )

icon_file = Path(
    os.environ.get('KAGESTREAM_ICNS')
    or project_dir / 'build' / 'macos' / 'KageStream.icns'
)
if not icon_file.is_file():
    raise SystemExit(f'Icône introuvable : {icon_file} (voir scripts/build-macos.sh)')

# Streamlink est embarqué (installé dans le venv par build-macos.sh) et lancé
# par « KageStream --run-streamlink ». KageStream ne l'importe jamais
# directement : ses modules sont donc déclarés ici. Les plugins sont chargés
# depuis le dossier streamlink/plugins (fichiers .py et _plugins.json, dont la
# somme est vérifiée grâce aux métadonnées du paquet) : ils doivent exister en
# vrais fichiers dans le bundle, pas seulement dans l'archive PYZ.
streamlink_hiddenimports = (
    collect_submodules('streamlink') + collect_submodules('streamlink_cli')
)
if not streamlink_hiddenimports:
    raise SystemExit('Streamlink est absent du venv : lance scripts/build-macos.sh.')
streamlink_datas = (
    collect_data_files('streamlink', subdir='plugins', include_py_files=True)
    + copy_metadata('streamlink')
)

a = Analysis(
    [str(source_file)],
    pathex=[str(project_dir)],
    binaries=[],
    datas=[(str(assets_dir), 'assets')] + streamlink_datas,
    hiddenimports=streamlink_hiddenimports,
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=[],
    noarchive=False,
    optimize=0,
)
pyz = PYZ(a.pure)

# onedir : le lanceur est séparé des bibliothèques (exclude_binaries) qui sont
# rangées par COLLECT puis par BUNDLE dans Contents/Frameworks et Resources.
exe = EXE(
    pyz,
    a.scripts,
    [],
    exclude_binaries=True,
    name='KageStream',
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    # UPX peut altérer le chargement des bibliothèques GTK : désactivé.
    upx=False,
    console=False,
    disable_windowed_traceback=False,
    argv_emulation=False,
    target_arch='arm64',
    # Pas d'identité Developer ID : PyInstaller signe ad hoc (obligatoire sur
    # arm64), ce qui ne suffit pas à Gatekeeper (voir le README).
    codesign_identity=None,
    entitlements_file=None,
)

coll = COLLECT(
    exe,
    a.binaries,
    a.datas,
    strip=False,
    upx=False,
    name='KageStream',
)

app = BUNDLE(
    coll,
    name='KageStream.app',
    icon=str(icon_file),
    bundle_identifier=BUNDLE_ID,
    version=version,
    info_plist={
        'CFBundleName': 'KageStream',
        'CFBundleDisplayName': 'KageStream',
        'CFBundleIdentifier': BUNDLE_ID,
        'CFBundleShortVersionString': version,
        'CFBundleVersion': version,
        'LSMinimumSystemVersion': '15.0',
        'LSApplicationCategoryType': 'public.app-category.video',
        'NSHighResolutionCapable': True,
        # Texte affiché par macOS si KageStream atteint un appareil du réseau
        # local (par exemple une source IPTV sur une box).
        'NSLocalNetworkUsageDescription': (
            'KageStream se connecte à une source du réseau local '
            '(par exemple une box IPTV) lorsque tu lui donnes son adresse.'
        ),
    },
)
