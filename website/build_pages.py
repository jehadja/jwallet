"""Build the static GitHub Pages preview from the same assets as the Laravel app."""
from pathlib import Path
import shutil
import tomllib

SITE = Path(__file__).resolve().parent
ROOT = SITE.parent
OUT = SITE / "dist"
ASSETS = SITE / "resources"


def version(path):
    return tomllib.loads((path / "Cargo.toml").read_text())["package"]["version"]


def build():
    release = version(ROOT)
    if version(SITE) != release:
        raise ValueError("Site and library versions differ")
    guide = (ASSETS / "guide.html").read_text()
    page = (ASSETS / "index.html").read_text().replace("{{guide}}", guide)
    page = page.replace("{{version}}", release)
    page = page.replace('<html lang="en">', '<html lang="en" data-preview>')
    if "{{" in page or "data-preview" not in page:
        raise ValueError("Check the template placeholders and preview flag")
    OUT.mkdir(exist_ok=True)
    (OUT / "index.html").write_text(page)
    (OUT / ".nojekyll").touch()
    for name in ("site.css", "site.js"):
        shutil.copyfile(ASSETS / name, OUT / name)
    shutil.copyfile(ROOT / "docs/assets/jwallet.svg", OUT / "jwallet.svg")


if __name__ == "__main__":
    build()
