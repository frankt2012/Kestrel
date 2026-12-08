#!/usr/bin/env python3
"""Render docs/icon-audit.json as a dark visual gallery."""
from __future__ import annotations

import html
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "docs" / "icon-audit.json"
OUTPUT = ROOT / "docs" / "icon-audit.html"


def main() -> None:
    results = json.loads(SOURCE.read_text(encoding="utf-8"))
    resolved = [item for item in results if item["status"] == "ok"]
    failed = [item for item in results if item["url"] and item["status"] != "ok"]
    needs_url = [item for item in results if not item["url"]]
    cards = []

    for item in sorted(results, key=lambda value: value["name"].lower()):
        name = html.escape(item["name"])
        source = html.escape(item["source"])
        if item["status"] == "ok":
            icon = html.escape(item["icon"] or "")
            href = html.escape(item["url"])
            cards.append(
                f'<a class="card" href="{href}" target="_blank" rel="noreferrer">'
                f'<img class="icon" src="{icon}" alt="" loading="lazy" />'
                f'<span class="copy"><span class="name">{name}</span>'
                f'<span class="meta">{source} · {item["method"]}</span></span></a>'
            )
        else:
            initial = html.escape((item["name"][:1] or "?").upper())
            error = html.escape(item["error"] or "needs URL")
            cards.append(
                f'<div class="card failed" title="{error}">'
                f'<span class="icon initial">{initial}</span>'
                f'<span class="copy"><span class="name">{name}</span>'
                f'<span class="meta">{source} · initial fallback</span></span></div>'
            )

    page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>Kestrel catalog icon audit</title>
<style>
  :root {{ color-scheme: dark; }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; padding: 28px; background: #080a0f; color: #eef2f9;
    font: 13px/1.45 -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; }}
  h1 {{ margin: 0 0 6px; font-size: 22px; letter-spacing: -0.02em; }}
  p {{ margin: 0 0 18px; color: #929bad; }}
  .grid {{ display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 9px; }}
  .card {{ display: flex; min-width: 0; align-items: center; gap: 10px; padding: 9px 10px;
    border: 1px solid rgba(255,255,255,.075); border-radius: 10px;
    background: #121823; color: inherit; text-decoration: none; }}
  .card:hover {{ border-color: rgba(90,200,250,.4); background: #171f2c; }}
  .icon {{ width: 30px; height: 30px; flex: 0 0 auto; border-radius: 7px;
    object-fit: contain; background: #0a0e15; }}
  .icon.initial {{ display: grid; place-items: center; background: #1e2837;
    color: #c4cddd; font-weight: 700; }}
  .copy {{ display: flex; min-width: 0; flex-direction: column; gap: 1px; }}
  .name {{ overflow: hidden; font-size: 12px; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }}
  .meta {{ overflow: hidden; color: #687284; font-size: 9.5px; text-overflow: ellipsis; white-space: nowrap; }}
  .failed {{ opacity: .72; }}
</style>
</head>
<body>
  <h1>Kestrel catalog icon audit</h1>
  <p>{len(resolved)} resolved · {len(failed)} unresolved · {len(needs_url)} need a team/server URL · {len(results)} total</p>
  <div class="grid">{''.join(cards)}</div>
</body>
</html>
"""
    OUTPUT.write_text(page, encoding="utf-8")
    print(f"wrote {OUTPUT.relative_to(ROOT)} ({len(cards)} entries)")


if __name__ == "__main__":
    main()
