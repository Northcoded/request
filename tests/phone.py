"""A phone that gets notifications: its keys, and what it can read of a message. Used by several tests."""
import base64
import json
import os
import time

from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.hazmat.primitives.asymmetric.utils import encode_dss_signature
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.kdf.hkdf import HKDF
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat


def b64(raw):
    return base64.urlsafe_b64encode(raw).rstrip(b"=").decode()


def unb64(text):
    return base64.urlsafe_b64decode(text + "=" * (-len(text) % 4))


class Phone:
    """What a browser keeps after subscribing."""
    def __init__(self, name):
        self.name, self.auth, self.inbox = name, os.urandom(16), []
        self.key = ec.generate_private_key(ec.SECP256R1())
        self.public = self.key.public_key().public_bytes(Encoding.X962, PublicFormat.UncompressedPoint)

    def subscription(self, host, everything=False):
        return dict(endpoint=host + "/push/" + self.name, everything=everything,
                    keys=dict(p256dh=b64(self.public), auth=b64(self.auth)))

    def receive(self, body):
        salt, size, length = body[:16], int.from_bytes(body[16:20], "big"), body[20]
        sender, sealed = body[21:21 + length], body[21 + length:]
        assert size == 4096 and length == 65 and len(body) <= 4096
        shared = self.key.exchange(ec.ECDH(), ec.EllipticCurvePublicKey.from_encoded_point(ec.SECP256R1(), sender))
        derive = lambda salt, secret, info, n: HKDF(hashes.SHA256(), n, salt, info).derive(secret)
        secret = derive(self.auth, shared, b"WebPush: info\0" + self.public + sender, 32)
        plain = AESGCM(derive(salt, secret, b"Content-Encoding: aes128gcm\0", 16)).decrypt(
            derive(salt, secret, b"Content-Encoding: nonce\0", 12), sealed, None)
        assert plain.endswith(b"\x02")
        self.inbox.append(json.loads(plain[:-1]))

    def titles(self):
        return [m["title"] for m in self.inbox]


def signed(header, origin):
    """RFC 8292: the push service checks who sent it."""
    fields = dict(p.strip().split("=", 1) for p in header.removeprefix("vapid ").split(","))
    head, claims, signature = fields["t"].split(".")
    raw = unb64(signature)
    ec.EllipticCurvePublicKey.from_encoded_point(ec.SECP256R1(), unb64(fields["k"])).verify(
        encode_dss_signature(int.from_bytes(raw[:32], "big"), int.from_bytes(raw[32:], "big")),
        (head + "." + claims).encode(), ec.ECDSA(hashes.SHA256()))
    claims = json.loads(unb64(claims))
    assert claims["aud"] == origin and time.time() < claims["exp"] < time.time() + 86400 and claims["sub"].startswith("https://")
