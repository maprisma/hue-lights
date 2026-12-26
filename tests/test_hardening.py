"""Hostile-input tests: bridge replies, config file tricks and markup in names."""
import importlib.util
import os
import shutil
import socket
import ssl
import subprocess
import tempfile
import threading
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("hue_hard", os.path.join(HERE, "..", "scripts", "hue-lights.py"))
hue = importlib.util.module_from_spec(spec)
spec.loader.exec_module(hue)


def _openssl_exe():
    exe = shutil.which("openssl")
    if exe:
        return exe
    if os.name == "nt":
        for cand in (r"C:\Program Files\Git\usr\bin\openssl.exe", r"C:\Program Files\Git\mingw64\bin\openssl.exe"):
            if os.path.isfile(cand):
                return cand
    return "openssl"


def make_cert(directory):
    cert, key = os.path.join(directory, "c.pem"), os.path.join(directory, "k.pem")
    subprocess.run([_openssl_exe(), "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                    "-subj", "/CN=001788FFFE5A3C21", "-keyout", key, "-out", cert],
                   check=True, capture_output=True)
    return cert, key


class FakeBridge:
    """TLS server on 127.0.0.1 that answers every connection with `behaviour(conn)`."""

    def __init__(self, cert, key, behaviour, tls=True):
        self.sock = socket.socket()
        self.sock.bind(("127.0.0.1", 0))
        self.sock.listen(4)
        self.port = self.sock.getsockname()[1]
        self.ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        self.ctx.load_cert_chain(cert, key)
        self.behaviour, self.tls, self.stop = behaviour, tls, threading.Event()
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        self.sock.settimeout(0.2)
        while not self.stop.is_set():
            try:
                conn, _ = self.sock.accept()
            except OSError:
                continue
            threading.Thread(target=self.handle, args=(conn,), daemon=True).start()

    def handle(self, conn):
        try:
            if self.tls:
                conn = self.ctx.wrap_socket(conn, server_side=True)
                conn.recv(65536)
            self.behaviour(conn, self.stop)
        except OSError:
            pass
        finally:
            try:
                conn.close()
            except OSError:
                pass

    def close(self):
        self.stop.set()
        self.sock.close()


def silent(conn, stop):
    stop.wait(10)


def drip_headers(conn, stop):
    conn.sendall(b"HTTP/1.1 200 OK\r\n")
    while not stop.is_set():
        conn.sendall(b"X: y\r\n")
        time.sleep(0.05)


def endless_chunked(conn, stop):
    conn.sendall(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")
    block = b"a" * 65536
    while not stop.is_set():
        conn.sendall(b"10000\r\n" + block + b"\r\n")


def huge_length(conn, stop):
    conn.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 999999999999\r\n\r\n{")
    stop.wait(10)


def normal(conn, stop):
    body = b'{"bridgeid":"001788FFFE5A3C21"}'
    conn.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: %d\r\n\r\n" % len(body) + body)


def drip_body_close(conn, stop):
    # Connection: close hands the socket to the response object: the deadline must still hold.
    conn.sendall(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2000\r\n\r\n")
    while not stop.is_set():
        conn.sendall(b" ")
        time.sleep(0.05)


def nested_json(conn, stop):
    body = b"[" * 100000 + b"]" * 100000
    conn.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: %d\r\n\r\n" % len(body) + body)


class HttpTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.mkdtemp()
        cls.cert, cls.key = make_cert(cls.dir)

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.dir)

    def request(self, behaviour, tls=True, **kw):
        server = FakeBridge(self.cert, self.key, behaviour, tls)
        try:
            start = time.monotonic()
            try:
                result = hue.https_request("127.0.0.1", "GET", "/api/0/config", timeout=1.0, port=server.port, **kw)
            except Exception as exc:  # noqa: BLE001 - the test inspects what was raised
                result = exc
            return result, time.monotonic() - start
        finally:
            server.close()

    def assertFailsFast(self, behaviour, tls=True):
        result, elapsed = self.request(behaviour, tls)
        self.assertIsInstance(result, (OSError, hue.http.client.HTTPException))
        self.assertLess(elapsed, 2.5)

    def test_silent_server(self):
        self.assertFailsFast(silent, tls=False)

    def test_silent_after_handshake(self):
        self.assertFailsFast(silent)

    def test_drip_headers(self):
        self.assertFailsFast(drip_headers)

    def test_endless_body(self):
        self.assertFailsFast(endless_chunked)

    def test_drip_body_after_connection_close(self):
        self.assertFailsFast(drip_body_close)

    def test_deeply_nested_reply_is_no_crash(self):
        result, _ = self.request(nested_json)
        self.assertIsInstance(result, tuple)
        self.assertIsNone(result[1])

    def test_huge_content_length(self):
        self.assertFailsFast(huge_length)

    def test_normal_reply_and_pin(self):
        (status, data, peer), _ = self.request(normal)
        self.assertEqual((status, data["bridgeid"], peer[1]), (200, "001788FFFE5A3C21", "001788FFFE5A3C21"))
        result, _ = self.request(normal, pin={"fingerprint": "0" * 64, "bridge_id": "001788FFFE5A3C21"})
        self.assertIsInstance(result, hue.PinError)


class ConfigTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.old = (hue.CONFIG_DIR, hue.CONFIG_PATH)
        hue.CONFIG_DIR = os.path.join(self.dir, "hue-lights")
        hue.CONFIG_PATH = os.path.join(hue.CONFIG_DIR, "config.json")
        self.good = {"ip": "192.168.1.50", "bridge_id": "001788FFFE5A3C21", "fingerprint": "a" * 64,
                     "app_key": "abcDEF-123_x", "name": "Hue", "model": "BSB003"}

    def tearDown(self):
        hue.CONFIG_DIR, hue.CONFIG_PATH = self.old
        shutil.rmtree(self.dir)

    def test_round_trip_private(self):
        hue.save_config(self.good)
        self.assertEqual(hue.load_config(), self.good)
        self.assertTrue(hue._plat.is_private_path(hue.CONFIG_PATH))
        self.assertTrue(hue._plat.is_private_path(hue.CONFIG_DIR, expect_dir=True))
        self.assertEqual([n for n in os.listdir(hue.CONFIG_DIR) if n.endswith(".tmp")], [])

    def test_permissive_existing_file_ends_private(self):
        os.makedirs(hue.CONFIG_DIR)
        with open(hue.CONFIG_PATH, "w") as fh:
            fh.write("{}")
        os.chmod(hue.CONFIG_PATH, 0o644)
        os.chmod(hue.CONFIG_DIR, 0o755)
        hue.save_config(self.good)
        self.assertTrue(hue._plat.is_private_path(hue.CONFIG_PATH))
        self.assertTrue(hue._plat.is_private_path(hue.CONFIG_DIR, expect_dir=True))

    def test_predictable_tmp_symlink_not_followed(self):
        os.makedirs(hue.CONFIG_DIR, mode=0o700)
        victim = os.path.join(self.dir, "victim")
        with open(victim, "w") as fh:
            fh.write("keep")
        os.symlink(victim, hue.CONFIG_PATH + ".tmp")
        hue.save_config(self.good)
        with open(victim) as fh:
            self.assertEqual(fh.read(), "keep")

    def test_symlinked_config_rejected(self):
        os.makedirs(hue.CONFIG_DIR, mode=0o700)
        elsewhere = os.path.join(self.dir, "other.json")
        with open(elsewhere, "w") as fh:
            import json
            json.dump(self.good, fh)
        os.symlink(elsewhere, hue.CONFIG_PATH)
        self.assertEqual(hue.load_config(), {})
        hue.remove_config()
        self.assertTrue(os.path.exists(elsewhere))

    def test_symlinked_config_dir_rejected(self):
        real = os.path.join(self.dir, "real")
        os.makedirs(real)
        os.symlink(real, hue.CONFIG_DIR)
        with self.assertRaises(OSError):
            hue.save_config(self.good)
        self.assertEqual(os.listdir(real), [])

    def test_bad_values_rejected(self):
        for field, value in (("ip", "8.8.8.8"), ("app_key", "a b;$(x)"), ("fingerprint", "zz"), ("bridge_id", "x")):
            data = dict(self.good, **{field: value})
            hue.save_config(data)
            self.assertEqual(hue.load_config(), {}, field)

    def test_oversized_config_rejected(self):
        os.makedirs(hue.CONFIG_DIR, mode=0o700)
        with open(hue.CONFIG_PATH, "w") as fh:
            fh.write(" " * (hue.MAX_CONFIG + 1))
        self.assertEqual(hue.load_config(), {})


class TextTests(unittest.TestCase):
    def test_markup_and_controls_removed(self):
        text = hue.clean('Lamp <img src="http://x/y.png"> &amp;\r\n\x1b[31m' + "x" * 100)
        for bad in "<>&\r\n\x1b":
            self.assertNotIn(bad, text)
        self.assertLessEqual(len(text), 60)

    def test_markup_room_names_from_bridge(self):
        resources = [
            {"id": "11111111-1111-1111-1111-111111111111", "type": "light", "metadata": {"name": "<b>x</b>"},
             "on": {"on": True}},
            {"id": "not-a-uuid", "type": "light", "metadata": {"name": "y"}, "on": {"on": True}},
        ]
        rooms, total, _ = hue.build_model(resources)
        self.assertEqual(total, 1)
        self.assertNotIn("<", rooms[0]["lights"][0]["name"])

    def test_repeated_room_members_stay_bounded(self):
        """A bridge listing one device in many rooms, with a long repeated light-service list."""
        uid = lambda n: "%08x-1111-1111-1111-111111111111" % n
        light, device = uid(1), uid(2)
        services = [{"rtype": "light", "rid": light}] * 20000
        resources = [{"id": light, "type": "light", "metadata": {"name": "L"}, "on": {"on": True}},
                     {"id": device, "type": "device", "services": services}]
        resources += [{"id": uid(100 + n), "type": "room", "metadata": {"name": "R%d" % n},
                       "children": [{"rtype": "device", "rid": device}] * 50 + [{"rtype": "light", "rid": light}] * 50}
                      for n in range(2000)]
        start = time.monotonic()
        rooms, total, _ = hue.build_model(resources)
        self.assertLess(time.monotonic() - start, 2)
        self.assertEqual(total, 1)
        self.assertTrue(all(len(room["lights"]) == 1 for room in rooms))
        self.assertLessEqual(sum(len(room["lights"]) for room in rooms), hue.MAX_MEMBERSHIPS)

    def test_many_lights_per_room_capped(self):
        uid = lambda n: "%08x-1111-1111-1111-111111111111" % n
        lights = [{"id": uid(n), "type": "light", "metadata": {"name": "L"}, "on": {"on": False}} for n in range(1, 400)]
        rooms = [{"id": uid(10000 + n), "type": "zone", "children": [{"rtype": "light", "rid": l["id"]} for l in lights]}
                 for n in range(20)] + [{"id": uid(20000), "type": "room", "children": ["x", None, {"rtype": "device", "rid": 5}]}]
        built, _, _ = hue.build_model(lights + rooms)
        zones = [room for room in built if room["kind"] == "zone"]
        self.assertTrue(all(len(room["lights"]) <= hue.MAX_GROUP_LIGHTS for room in zones))
        self.assertLessEqual(sum(len(room["lights"]) for room in zones), hue.MAX_MEMBERSHIPS)

    def test_repeated_groups_and_scenes_stay_bounded(self):
        """Many scenes for one room, the room ID repeated thousands of times, scene IDs repeated."""
        uid = lambda n: "%08x-1111-1111-1111-111111111111" % n
        light, room = uid(1), uid(2)
        resources = [{"id": light, "type": "light", "metadata": {"name": "L"}, "on": {"on": True}}]
        resources += [{"id": room, "type": kind, "metadata": {"name": "R"}, "children": [{"rtype": "light", "rid": light}]}
                      for kind in ("room", "zone") for _ in range(3000)]
        resources += [{"id": uid(1000 + n), "type": "scene", "metadata": {"name": "S%d" % n}, "group": {"rid": room}}
                      for n in range(20000)]
        resources += [{"id": uid(1000), "type": "scene", "group": {"rid": room}}] * 20000
        resources += [{"id": uid(90000 + n), "type": "scene", "group": {"rid": uid(50000 + n % 500)}} for n in range(5000)]
        resources += [{"id": uid(99999), "type": "scene", "group": "x"}, {"id": uid(99998), "type": "scene", "group": {"rid": 5}}]
        start = time.monotonic()
        rooms, _, _ = hue.build_model(resources)
        self.assertLess(time.monotonic() - start, 2)
        self.assertEqual([r["id"] for r in rooms if r["kind"] != "other"], [room])
        scenes = rooms[0]["scenes"]
        self.assertEqual(len(scenes), hue.MAX_GROUP_SCENES)
        self.assertEqual(len({s["id"] for s in scenes}), len(scenes))
        self.assertEqual(scenes, sorted(scenes, key=lambda s: s["name"].lower()))
        self.assertLess(len(hue.json.dumps(rooms)), 64 * 1024)

    def test_scene_total_capped(self):
        uid = lambda n: "%08x-1111-1111-1111-111111111111" % n
        lights = [{"id": uid(n), "type": "light", "metadata": {"name": "L"}} for n in range(1, 41)]
        groups = [{"id": uid(1000 + n), "type": "room", "children": [{"rtype": "light", "rid": uid(n + 1)}]} for n in range(40)]
        scenes = [{"id": uid(100000 + n), "type": "scene", "group": {"rid": uid(1000 + n % 40)}} for n in range(10000)]
        rooms, _, _ = hue.build_model(lights + groups + scenes)
        self.assertLessEqual(sum(len(r["scenes"]) for r in rooms), hue.MAX_SCENES)
        self.assertTrue(all(len(r["scenes"]) <= hue.MAX_GROUP_SCENES for r in rooms))

    def test_lights_in_no_room_stay_bounded(self):
        """Thousands of lights a bridge puts in no room: "Other lights" has the same limits."""
        uid = lambda n: "%08x-1111-1111-1111-111111111111" % n
        lights = [{"id": uid(n), "type": "light", "metadata": {"name": "L"}, "on": {"on": True}} for n in range(1, 20001)]
        rooms = [{"id": uid(100000 + n), "type": "room", "children": [{"rtype": "light", "rid": uid(m)}
                                                                      for m in range(1 + n * 150, 151 + n * 150)]}
                 for n in range(10)]
        start = time.monotonic()
        built, total, _ = hue.build_model(lights + rooms)
        self.assertLess(time.monotonic() - start, 2)
        other = [r for r in built if r["kind"] == "other"]
        self.assertTrue(all(len(r["lights"]) <= hue.MAX_GROUP_LIGHTS for r in other))
        self.assertLessEqual(sum(len(r["lights"]) for r in built), hue.MAX_MEMBERSHIPS)
        self.assertEqual(total, 20000)

    def test_all_off_is_one_pass_and_one_snapshot(self):
        """All off on a bridge with many lights: every command queued at once, one emit."""
        uid = lambda n: "%08x-1111-1111-1111-111111111111" % n
        resources = [{"id": uid(n), "type": "light", "metadata": {"name": "L"}, "on": {"on": True}} for n in range(1, 5001)]
        resources += [{"id": uid(200000 + n), "type": "grouped_light"} for n in range(6)]
        resources += [{"id": uid(100000 + n), "type": "room", "services": [{"rtype": "grouped_light", "rid": uid(200000 + n)}],
                       "children": [{"rtype": "light", "rid": uid(m)} for m in range(1 + n * 150, 151 + n * 150)]}
                      for n in range(6)]
        h = hue.Hue.__new__(hue.Hue)
        h.rooms, _, _ = hue.build_model(resources)
        h.lock, h.pending, h.wake, h.config = threading.RLock(), {}, threading.Event(), {"ip": "x"}
        emits = []
        h.emit = lambda: emits.append(1)
        start = time.monotonic()
        h.handle({"cmd": "all_off"})
        self.assertLess(time.monotonic() - start, 0.5)
        self.assertEqual(len(emits), 1)
        self.assertTrue(h.wake.is_set())
        loose = sum(len(r["lights"]) for r in h.rooms if r["kind"] == "other")
        self.assertEqual(len(h.pending), 6 + loose)
        self.assertTrue(all(body == {"on": {"on": False}} for body in h.pending.values()))
        self.assertFalse(any(l["on"] for r in h.rooms for l in r["lights"]))
        self.assertFalse(any(r["on"] for r in h.rooms))
        self.assertEqual(h.on_count, 0)
        h.handle({"cmd": "all_off"})                 # nothing on any more: nothing queued, no snapshot
        self.assertEqual(len(emits), 1)

    def test_bounded_command_output(self):
        out = hue.run_bounded(["yes"], timeout=2, max_bytes=1000)
        self.assertLessEqual(len(out), 1000)
        start = time.monotonic()
        hue.run_bounded(["sleep", "5"], timeout=0.5)
        self.assertLess(time.monotonic() - start, 2)


def make_ca_and_leaf(directory, cn, name="leaf"):
    """Generate a throwaway X.509 v3 Root CA (once per directory) and a leaf cert signed by it."""
    ca_key = os.path.join(directory, "ca.key")
    ca_cert = os.path.join(directory, "ca.pem")
    if not os.path.exists(ca_cert):
        subprocess.run([
            _openssl_exe(), "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
            "-nodes", "-days", "2", "-subj", "/C=NL/O=Test Hue/CN=test-root-bridge",
            "-addext", "basicConstraints=critical,CA:TRUE",
            "-addext", "keyUsage=critical,digitalSignature,keyCertSign,cRLSign",
            "-addext", "subjectKeyIdentifier=hash",
            "-addext", "authorityKeyIdentifier=keyid:always,issuer",
            "-keyout", ca_key, "-out", ca_cert,
        ], check=True, capture_output=True)
    leaf_key = os.path.join(directory, name + ".key")
    leaf_csr = os.path.join(directory, name + ".csr")
    leaf_cert = os.path.join(directory, name + ".pem")
    leaf_ext = os.path.join(directory, name + ".ext")
    with open(leaf_ext, "w", encoding="ascii") as fh:
        fh.write(
            "basicConstraints=critical,CA:FALSE\n"
            "keyUsage=critical,digitalSignature\n"
            "extendedKeyUsage=serverAuth\n"
            "subjectKeyIdentifier=hash\n"
            "authorityKeyIdentifier=keyid,issuer\n"
            f"subjectAltName=DNS:{cn}\n"
        )
    subprocess.run([
        _openssl_exe(), "req", "-new", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
        "-nodes", "-subj", "/C=NL/O=Test Hue/CN=" + cn,
        "-keyout", leaf_key, "-out", leaf_csr,
    ], check=True, capture_output=True)
    subprocess.run([
        _openssl_exe(), "x509", "-req", "-in", leaf_csr, "-CA", ca_cert, "-CAkey", ca_key,
        "-CAcreateserial", "-days", "2", "-extfile", leaf_ext, "-out", leaf_cert,
    ], check=True, capture_output=True)
    with open(ca_cert, "r", encoding="ascii") as fh:
        ca_pem = fh.read()
    with open(leaf_cert, "r", encoding="ascii") as fh:
        leaf_der = ssl.PEM_cert_to_DER_cert(fh.read())
    return ca_pem, leaf_cert, leaf_key, hue.fingerprint(leaf_der)


class CertRotationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.mkdtemp()
        cls.bridge_id = "C42996FFFEC9B46D"
        cls.other_id = "001788FFFE112233"
        cls.ca_pem, cls.leaf_cert, cls.leaf_key, cls.leaf_fp = make_ca_and_leaf(
            cls.dir, cls.bridge_id, "rotated"
        )
        _, cls.wrong_cn_cert, cls.wrong_cn_key, _ = make_ca_and_leaf(
            cls.dir, cls.other_id, "other_bridge"
        )
        cls.rogue_cert = os.path.join(cls.dir, "rogue.pem")
        cls.rogue_key = os.path.join(cls.dir, "rogue.key")
        subprocess.run([
            _openssl_exe(), "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
            "-subj", "/CN=" + cls.bridge_id, "-keyout", cls.rogue_key, "-out", cls.rogue_cert,
        ], check=True, capture_output=True)

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.dir)

    def test_bundled_hue_root_ca_only_trusts_signify_roots(self):
        ctx = hue._make_hue_ca_context()
        self.assertEqual(ctx.verify_mode, ssl.CERT_REQUIRED)
        self.assertEqual(ctx.cert_store_stats(), {"x509": 2, "crl": 0, "x509_ca": 2})

    def test_rotated_ca_signed_leaf_accepted_and_returns_new_fingerprint(self):
        def reply(conn, stop):
            body = b'{"data":[]}'
            conn.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: %d\r\n\r\n" % len(body) + body)

        server = FakeBridge(self.leaf_cert, self.leaf_key, reply)
        try:
            old_pin = {"fingerprint": "0" * 64, "bridge_id": self.bridge_id}
            status, data, peer = hue.https_request(
                "127.0.0.1", "GET", "/clip/v2/resource",
                headers={"hue-application-key": "testkey"},
                pin=old_pin, timeout=2.0, port=server.port, ca_pem=self.ca_pem,
            )
            self.assertEqual(status, 200)
            self.assertEqual(data, {"data": []})
            self.assertEqual(peer, (self.leaf_fp, self.bridge_id))
        finally:
            server.close()

    def test_rotated_ca_signed_leaf_with_wrong_bridge_id_rejected(self):
        received = []

        def capture(conn, stop):
            received.append(True)
            normal(conn, stop)

        server = FakeBridge(self.wrong_cn_cert, self.wrong_cn_key, capture)
        try:
            old_pin = {"fingerprint": "0" * 64, "bridge_id": self.bridge_id}
            with self.assertRaises(hue.PinError):
                hue.https_request(
                    "127.0.0.1", "GET", "/clip/v2/resource",
                    headers={"hue-application-key": "secret"},
                    pin=old_pin, timeout=2.0, port=server.port, ca_pem=self.ca_pem,
                )
            self.assertEqual(received, [])
        finally:
            server.close()

    def test_untrusted_self_signed_leaf_with_same_bridge_id_rejected(self):
        received = []

        def capture(conn, stop):
            received.append(True)
            normal(conn, stop)

        server = FakeBridge(self.rogue_cert, self.rogue_key, capture)
        try:
            old_pin = {"fingerprint": "0" * 64, "bridge_id": self.bridge_id}
            with self.assertRaises(hue.PinError):
                hue.https_request(
                    "127.0.0.1", "GET", "/clip/v2/resource",
                    headers={"hue-application-key": "secret"},
                    pin=old_pin, timeout=2.0, port=server.port, ca_pem=self.ca_pem,
                )
            self.assertEqual(received, [])
        finally:
            server.close()

    def test_sse_stream_accepts_rotated_ca_signed_leaf(self):
        def sse_reply(conn, stop):
            conn.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: []\n\n")

        server = FakeBridge(self.leaf_cert, self.leaf_key, sse_reply)
        try:
            old_pin = {"fingerprint": "0" * 64, "bridge_id": self.bridge_id}
            conn, resp, sock = hue.open_sse_stream(
                "127.0.0.1", "testkey", old_pin, timeout=2.0, port=server.port, ca_pem=self.ca_pem,
            )
            try:
                self.assertEqual(resp.status, 200)
            finally:
                resp.close()
                conn.close()
                if sock is not None:
                    sock.close()
        finally:
            server.close()

    def test_api_persists_rotated_fingerprint_only_for_same_bridge(self):
        cfg_dir = tempfile.mkdtemp()
        old_paths = (hue.CONFIG_DIR, hue.CONFIG_PATH)
        old_req = hue.https_request
        try:
            hue.CONFIG_DIR = os.path.join(cfg_dir, "hue-lights")
            hue.CONFIG_PATH = os.path.join(hue.CONFIG_DIR, "config.json")
            old_fp = "a" * 64
            new_fp = "b" * 64
            cfg = {
                "ip": "192.168.178.106",
                "bridge_id": self.bridge_id,
                "fingerprint": old_fp,
                "app_key": "valid_app_key_1234",
                "name": "Hue Bridge Pro",
                "model": "BSB003",
            }
            hue.save_config(cfg)
            h = hue.Hue.__new__(hue.Hue)
            h.lock = threading.RLock()
            h.config = dict(cfg)
            h.conn_generation = 7
            h.sse_wake = threading.Event()
            hue.https_request = lambda ip, method, path, body=None, headers=None, pin=None, **kw: (
                200, {"data": []}, (new_fp, self.bridge_id)
            )
            res = h.api("GET", "/clip/v2/resource", config=dict(cfg))
            self.assertEqual(res, {"data": []})
            self.assertEqual(h.config["fingerprint"], new_fp)
            self.assertEqual(h.conn_generation, 7)
            self.assertTrue(h.sse_wake.is_set())
            self.assertEqual(hue.load_config()["fingerprint"], new_fp)

            # Must not overwrite after unpair/re-pair
            h.config = None
            h.sse_wake.clear()
            h._update_bridge_fingerprint(cfg, "c" * 64)
            self.assertIsNone(h.config)
            self.assertEqual(hue.load_config()["fingerprint"], new_fp)
        finally:
            hue.https_request = old_req
            hue.CONFIG_DIR, hue.CONFIG_PATH = old_paths
            shutil.rmtree(cfg_dir)


if __name__ == "__main__":
    unittest.main()
