#!/usr/bin/env python3
"""Compare the native image endpoint's auth and safe rejection contract."""
import json

from smoke_support import App


with App(api_environment={'SLORAY_NATIVE_IMAGE_SOURCE': '1'}) as app:
    app.start_web()
    path = '/admin/image-source'

    def post(source, *, web=False, cookie=app.cookie, csrf=app.csrf):
        headers = {} if source is None else {'X-Image-Url': source}
        status, response, body = app.request(path, 'POST', cookie=cookie, csrf=csrf, headers=headers, web=web)
        assert response['cache-control'] == 'no-store'
        assert response['content-type'].startswith('application/json')
        assert 'set-cookie' not in response
        error = json.loads(body)['error']
        assert set(error) == {'message'} and error['message']
        return status, error['message']

    cases = [
        (401, None, None, None), (403, None, app.cookie, None),
        (403, None, app.cookie, '0' * 64), (422, None, app.cookie, app.csrf),
        (422, 'not-an-image-url', app.cookie, app.csrf),
        (422, 'file:///image.png', app.cookie, app.csrf),
        (422, 'http://127.0.0.1/image.png', app.cookie, app.csrf),
        (422, 'http://[::1]/image.png', app.cookie, app.csrf),
        (422, 'https://example.net:3000/image.png', app.cookie, app.csrf),
    ]
    for expected, source, cookie, csrf in cases:
        native, legacy = [post(source, web=web, cookie=cookie, csrf=csrf) for web in (False, True)]
        assert native[0] == expected and native == legacy, (native, legacy)
print('PASS native image-source authorization, CSRF, private headers and local-address rejection')
