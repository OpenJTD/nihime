#!/usr/bin/env python3
"""Serve the built preview on a private, dynamically assigned loopback port."""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import sys
import webbrowser


def main():
    folder = Path(__file__).resolve().parents[1] / "dist" / "web"
    if not (folder / "editor_bg.wasm").is_file():
        sys.exit("Run scripts/build-web.sh first.")
    handler = partial(SimpleHTTPRequestHandler, directory=str(folder))
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        url = f"http://127.0.0.1:{server.server_port}/"
        print(f"Nihime  {url}   Ctrl+C to stop.", flush=True)
        if "--no-open" not in sys.argv:
            webbrowser.open(url)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
