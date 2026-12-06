"""Small static lossless WebPs for the local S3 simulator, using the public upload API."""
import base64
import hashlib
import urllib.request
import uuid


# Each pair is the same solid color at 320×160 and 400×200, encoded without metadata.
PHOTOS = (
    ('UklGRiYAAABXRUJQVlA4TBkAAAAvP8EnAAdQs840s/8BAUni//9URP/T/vcPAA==',
     'UklGRiYAAABXRUJQVlA4TBoAAAAvj8ExAAdQs840s/8BAUnS//9hRP8z/vN/iA=='),
    ('UklGRiYAAABXRUJQVlA4TBkAAAAvP8EnAAdQs2Z2pv8BAUni//9URP/T/vcPAA==',
     'UklGRiYAAABXRUJQVlA4TBoAAAAvj8ExAAdQs2Z2pv8BAUnS//9hRP8z/vN/iA=='),
    ('UklGRiYAAABXRUJQVlA4TBkAAAAvP8EnAAfQzM7UrP8BAUni//9URP/T/vcPAA==',
     'UklGRiYAAABXRUJQVlA4TBoAAAAvj8ExAAfQzM7UrP8BAUnS//9hRP8z/vN/iA=='),
)


def upload_photo(app, index=0):
    names = ('display-320', 'detail-2560')
    bodies = {name: base64.b64decode(blob) for name, blob in zip(names, PHOTOS[index])}
    parts = [{'name': name, 'width': width, 'height': width // 2, 'size_bytes': len(bodies[name]),
              'sha256': hashlib.sha256(bodies[name]).hexdigest()} for name, width in zip(names, (320, 400))]
    upload_id = str(uuid.uuid4())
    path = '/api/v1/admin/media/uploads'
    status, _, permit = app.json(path, 'POST', {'id': upload_id, 'width': 400, 'height': 200,
                                 'profile': 'standard', 'renditions': parts})
    assert status == 200, status
    for part in permit['parts']:
        req = urllib.request.Request(part['upload_url'], data=bodies[part['name']], headers=part['headers'], method='PUT')
        with urllib.request.urlopen(req) as response:
            assert response.status == 200
    status, _, media = app.json(path + '/' + upload_id, 'POST', {})
    assert status == 201 and media['ready'], status
    return media
