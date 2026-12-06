#!/usr/bin/env python3
"""Exercise the panel fragment conversion without changing a host."""
import runpy
from pathlib import Path


here = Path(__file__).resolve().parent
native_proxy = runpy.run_path(str(here / 'prepare-sv1.py'))['native_proxy']
legacy = r'''    set $sloray_web_mode legacy;
    set $sloray_web_upstream http://127.0.0.1:4321;
    if (-f /srv/sloray/.native-web) {
        set $sloray_web_mode native;
        set $sloray_web_upstream http://sloray_api;
    }
    location = /__sloray_web_mode {
        if ($sloray_loopback = 0) { return 403; }
        return 200 "$sloray_web_mode\n";
    }
    location ~ ^/(?:rss|sitemap)\.xml$ {
        proxy_pass http://sloray_api;
        proxy_intercept_errors on;
        error_page 404 = @sloray_feed_fallback;
    }
    location @sloray_feed_fallback {
        if (-f /srv/sloray/.native-web) { return 404; }
        proxy_pass http://127.0.0.1:4321;
    }

    location / {
        proxy_pass $sloray_web_upstream;
    }
'''
preserved = '''    location ^~ /.well-known/acme-challenge/ { try_files $uri =404; }
    location ^~ /_astro/ {
        try_files $uri @sloray_asset_previous;
        add_header Alt-Svc 'h3=":443"; ma=2592000';
    }
'''
converted = native_proxy(legacy + preserved)
assert converted.endswith(preserved)
assert 'location = /__sloray_native {' in converted
assert native_proxy(converted) == converted
for bad in (legacy.replace('legacy;', 'unknown;'), converted.replace('return 403;', 'return 200;'),
            converted + '    proxy_pass http://127.0.0.1:4321;\n'):
    try:
        native_proxy(bad)
    except ValueError:
        pass
    else:
        raise AssertionError('accepted an unexpected proxy fragment')
print('PASS SV1 proxy conversion preserves panel directives, is idempotent and rejects unknown layouts')
