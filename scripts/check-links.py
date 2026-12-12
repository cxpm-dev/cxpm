#!/usr/bin/env python3
"""Check that every relative link in a built site points at a file, and every
#anchor at an id on that page.   scripts/check-links.py target/site"""
import html.parser
import pathlib
import sys
import urllib.parse


class Page(html.parser.HTMLParser):
    def __init__(self):
        super().__init__()
        self.links, self.ids = [], set()

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if "id" in a:
            self.ids.add(a["id"])
        for key in ("href", "src"):
            if a.get(key):
                self.links.append(a[key])


def parse(path):
    p = Page()
    p.feed(path.read_text(encoding="utf-8", errors="replace"))
    return p


def main(root):
    root = pathlib.Path(root).resolve()
    pages = {p: parse(p) for p in root.rglob("*.html")}
    bad = []
    for page, parsed in pages.items():
        for link in parsed.links:
            url = urllib.parse.urlsplit(link)
            if url.scheme or link.startswith("//") or link.startswith("mailto:"):
                continue
            if url.path.startswith("/"):
                target = root / url.path.lstrip("/")
            elif url.path:
                target = (page.parent / url.path).resolve()
            else:
                target = page
            if target.is_dir():
                target = target / "index.html"
            if not target.exists():
                bad.append(f"{page.relative_to(root)}: {link} (no such file)")
            elif url.fragment and target.suffix == ".html":
                ids = (pages.get(target) or parse(target)).ids
                if url.fragment not in ids:
                    bad.append(f"{page.relative_to(root)}: {link} (no such anchor)")
    for b in sorted(set(bad)):
        print(b)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
