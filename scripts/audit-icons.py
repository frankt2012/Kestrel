#!/usr/bin/env python3
"""Audit favicon discovery for every URL in the Ferdium quick-add catalog.

This mirrors the app's candidate order closely enough to answer "which catalog
entries resolve to an image?" without adding every service to the running app.

Usage:
    python3 scripts/audit-icons.py [--concurrency 16] [--timeout 6]

Outputs:
    docs/icon-audit.json  full per-entry results
    docs/icon-audit.md    human-readable summary and failures
"""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import re
import struct
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "src" / "ferdiumTemplates.ts"
OUT_JSON = ROOT / "docs" / "icon-audit.json"
OUT_MD = ROOT / "docs" / "icon-audit.md"

CHROME_UA = (
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) "
    "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36"
)
SAFARI_UA = (
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) "
    "AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15"
)

ENTRY_RE = re.compile(
    r'\{\s*name:\s*"((?:\\.|[^"\\])*)",\s*'
    r'url:\s*"((?:\\.|[^"\\])*)",\s*'
    r'urlHint:\s*"((?:\\.|[^"\\])*)",\s*'
    r'uaPreset:\s*"([^"]*)",\s*'
    r'source:\s*"([^"]*)"\s*\}'
)
LINK_RE = re.compile(r"<link\b[^>]*>", re.I)
ATTR_RE = re.compile(
    r'([a-zA-Z_:][-a-zA-Z0-9_:.]*)\s*=\s*(?:"([^"]*)"|\'([^\']*)\'|([^\s>]+))'
)
IMG_MAGIC = (
    b"\x89PNG\r\n\x1a\n",
    b"\xff\xd8\xff",
    b"GIF87a",
    b"GIF89a",
    b"\x00\x00\x01\x00",
)


def unescape(value: str) -> str:
    try:
        return json.loads(f'"{value}"')
    except json.JSONDecodeError:
        return value


def parse_catalog() -> list[dict]:
    text = CATALOG.read_text(encoding="utf-8")
    entries = []
    for match in ENTRY_RE.finditer(text):
        entries.append(
            {
                "name": unescape(match.group(1)),
                "url": unescape(match.group(2)),
                "urlHint": unescape(match.group(3)),
                "uaPreset": match.group(4),
                "source": match.group(5),
            }
        )
    return entries


def attrs(tag: str) -> dict[str, str]:
    out = {}
    for match in ATTR_RE.finditer(tag):
        key = match.group(1).lower()
        value = match.group(2) or match.group(3) or match.group(4) or ""
        out[key] = value
    return out


def fetch(url: str, timeout: float, ua: str, limit: int) -> tuple[int, str, bytes]:
    request = urllib.request.Request(
        url,
        headers={
            "User-Agent": ua,
            "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8",
        },
    )
    with urllib.request.urlopen(request, timeout=timeout) as response:
        return response.status, response.headers.get("content-type", ""), response.read(limit)


def image_dimensions(data: bytes) -> tuple[int, int] | None:
    if data.startswith(b"\x89PNG\r\n\x1a\n") and len(data) >= 24 and data[12:16] == b"IHDR":
        return struct.unpack(">II", data[16:24])
    if (data.startswith(b"GIF87a") or data.startswith(b"GIF89a")) and len(data) >= 10:
        return struct.unpack("<HH", data[6:10])
    if data.startswith(b"\x00\x00\x01\x00") and len(data) >= 8:
        width = 256 if data[6] == 0 else data[6]
        height = 256 if data[7] == 0 else data[7]
        return width, height
    return None


def is_image(content_type: str, data: bytes) -> bool:
    if not data:
        return False
    dimensions = image_dimensions(data)
    if dimensions is not None and (dimensions[0] < 16 or dimensions[1] < 16):
        return False
    if any(data.startswith(magic) for magic in IMG_MAGIC):
        return True
    head = data[:1024].lower()
    if b"<svg" in head:
        return True
    if len(data) > 12 and data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        return True
    return content_type.split(";", 1)[0].strip().lower() in {
        "image/png",
        "image/jpeg",
        "image/gif",
        "image/webp",
        "image/svg+xml",
        "image/x-icon",
        "image/vnd.microsoft.icon",
        "image/icns",
        "image/x-icns",
    }


def is_google_host(host: str) -> bool:
    return host == "google.com" or host.endswith(".google.com")


def google_product_icon(url: str) -> str | None:
    parsed = urllib.parse.urlsplit(url)
    host = (parsed.hostname or "").lower()
    name = {
        "mail.google.com": "gmail",
        "drive.google.com": "drive",
        "calendar.google.com": "calendar",
        "meet.google.com": "meet",
        "chat.google.com": "chat",
        "keep.google.com": "keep",
        "voice.google.com": "voice",
        "sites.google.com": "sites",
    }.get(host)
    if host == "docs.google.com":
        path = parsed.path
        if path.startswith("/spreadsheets"):
            name = "sheets"
        elif path.startswith("/presentation"):
            name = "slides"
        elif path.startswith("/forms"):
            name = "forms"
        else:
            name = "docs"
    if not name:
        return None
    return f"https://www.gstatic.com/images/branding/product/1x/{name}_2020q4_48dp.png"


def is_public_host(host: str) -> bool:
    if (
        not host
        or host.lower() == "localhost"
        or host.endswith(".local")
        or "." not in host
        or re.fullmatch(r"[0-9.]+", host)
        or ":" in host
    ):
        return False
    return True


def candidates_for(entry: dict, timeout: float) -> list[tuple[str, str]]:
    parsed = urllib.parse.urlsplit(entry["url"])
    if parsed.scheme not in ("http", "https") or not parsed.netloc:
        return []
    host = parsed.hostname or ""
    host = host.lower()
    base = f"{parsed.scheme}://{parsed.netloc}/"
    ua = SAFARI_UA if entry["uaPreset"] == "safari" else CHROME_UA

    candidates: list[tuple[str, str]] = []
    seen = set()

    def add(url: str, method: str) -> None:
        if url not in seen:
            seen.add(url)
            candidates.append((url, method))

    product_icon = google_product_icon(entry["url"])
    if product_icon:
        add(product_icon, "google-product")
    elif is_google_host(host):
        add(
            f"https://www.google.com/s2/favicons?domain={host}&sz=64",
            "google-favicon",
        )

    # Read the page's declared icon links. Redirects to an auth host are
    # common; the fallbacks below still cover those services.
    try:
        status, _, body = fetch(entry["url"], timeout, ua, 900_000)
        if status < 400:
            html = body.decode("utf-8", "replace")
            for tag in LINK_RE.findall(html):
                values = attrs(tag)
                rel = values.get("rel", "").lower()
                href = values.get("href", "").strip()
                if "icon" in rel and href and not href.startswith("data:"):
                    add(urllib.parse.urljoin(entry["url"], href), "html")
    except Exception:
        pass

    for path in (
        "favicon.ico",
        "assets/favicon.ico",
        "apple-touch-icon.png",
        "apple-touch-icon-precomposed.png",
        "favicon.png",
        "favicon.svg",
        "favicon-32x32.png",
        "favicon-16x16.png",
    ):
        add(urllib.parse.urljoin(base, path), "conventional")

    if is_public_host(host):
        if not is_google_host(host):
            add(f"https://icons.duckduckgo.com/ip3/{host}.ico", "duckduckgo")
            add(
                f"https://www.google.com/s2/favicons?domain={host}&sz=64",
                "google-favicon",
            )
        else:
            add(f"https://icons.duckduckgo.com/ip3/{host}.ico", "duckduckgo")
        add(f"https://favicon.yandex.net/favicon/v2/{host}?size=32", "yandex")

    return candidates


def audit_one(entry: dict, timeout: float) -> dict:
    result = {
        "name": entry["name"],
        "source": entry["source"],
        "url": entry["url"],
        "status": "needs-url",
        "method": None,
        "icon": None,
        "error": None,
    }
    if not entry["url"]:
        result["error"] = "catalog entry needs a team/server URL"
        return result

    candidates = candidates_for(entry, timeout)
    if not candidates:
        result["status"] = "invalid-url"
        result["error"] = "URL is not a usable http(s) URL"
        return result

    last_error = None
    for url, method in candidates:
        try:
            status, content_type, data = fetch(url, timeout, CHROME_UA, 4 * 1024 * 1024)
            if status < 400 and is_image(content_type, data):
                result.update(status="ok", method=method, icon=url)
                return result
            dimensions = image_dimensions(data) if status < 400 else None
            if dimensions is not None and (dimensions[0] < 16 or dimensions[1] < 16):
                last_error = f"{url} returned a {dimensions[0]}x{dimensions[1]} placeholder"
            else:
                last_error = (
                    f"{url} returned HTTP {status} "
                    f"({content_type or 'no content type'})"
                )
        except Exception as error:
            last_error = f"{url}: {error}"
    result["status"] = "failed"
    result["error"] = last_error or "no candidate returned an image"
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--concurrency", type=int, default=16)
    parser.add_argument("--timeout", type=float, default=6.0)
    args = parser.parse_args()

    entries = parse_catalog()
    print(f"catalog entries: {len(entries)}")
    started = time.time()
    results = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.concurrency) as pool:
        futures = {
            pool.submit(audit_one, entry, args.timeout): entry for entry in entries
        }
        for index, future in enumerate(concurrent.futures.as_completed(futures), 1):
            result = future.result()
            results.append(result)
            if index % 25 == 0 or index == len(entries):
                print(f"  checked {index}/{len(entries)}", flush=True)

    results.sort(key=lambda item: (item["name"].lower(), item["source"]))
    with_url = [item for item in results if item["url"]]
    resolved = [item for item in with_url if item["status"] == "ok"]
    failed = [item for item in with_url if item["status"] != "ok"]
    needs_url = [item for item in results if not item["url"]]

    OUT_JSON.parent.mkdir(parents=True, exist_ok=True)
    OUT_JSON.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")

    by_method: dict[str, int] = {}
    for item in resolved:
        by_method[item["method"]] = by_method.get(item["method"], 0) + 1

    lines = [
        "# Catalog icon audit",
        "",
        f"Generated: {time.strftime('%Y-%m-%d %H:%M:%S')}",
        "",
        f"- Catalog entries: **{len(results)}**",
        f"- Entries with a URL: **{len(with_url)}**",
        f"- Entries needing a team/server URL: **{len(needs_url)}**",
        f"- Icons resolved: **{len(resolved)}**",
        f"- Unresolved: **{len(failed)}**",
        f"- Elapsed: **{time.time() - started:.1f}s**",
        "",
        "## Resolution method",
        "",
    ]
    for method, count in sorted(by_method.items(), key=lambda pair: (-pair[1], pair[0])):
        lines.append(f"- `{method}`: {count}")
    lines += ["", "## Unresolved entries", ""]
    if failed:
        lines.append("| Service | Source | URL | Reason |")
        lines.append("| --- | --- | --- | --- |")
        for item in failed:
            reason = (item["error"] or "").replace("|", "\\|")[:220]
            lines.append(
                f"| {item['name']} | `{item['source']}` | {item['url']} | {reason} |"
            )
    else:
        lines.append("None.")

    OUT_MD.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(
        f"resolved {len(resolved)}/{len(with_url)} with-url entries; "
        f"{len(needs_url)} need a URL; {len(failed)} unresolved"
    )
    print(f"wrote {OUT_JSON.relative_to(ROOT)} and {OUT_MD.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
