"""Unit tests for richer light control, all_on, SSE eventstream, schedules, dependency rules, themes, and audio synth."""
import datetime
import importlib.util
import json
import math
import os
import shutil
import socket
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("hue_auto", os.path.join(HERE, "..", "scripts", "hue-lights.py"))
hue = importlib.util.module_from_spec(spec)
spec.loader.exec_module(hue)

BRIDGE_ID = "001788FFFE5A3C21"
PIN = {
    "ip": "192.168.1.50", "bridge_id": BRIDGE_ID, "fingerprint": "a" * 64,
    "app_key": "abcDEF-123_x", "name": "Hue", "model": "BSB003",
}

L1 = "11111111-1111-1111-1111-111111111111"
L2 = "22222222-2222-2222-2222-222222222222"
L3 = "33333333-3333-3333-3333-333333333333"
L4 = "44444444-4444-4444-4444-444444444444"
L5 = "55555555-5555-5555-5555-555555555555"
GL1 = "bbbbbbbb-1111-1111-1111-111111111111"
GL2 = "bbbbbbbb-2222-2222-2222-222222222222"
HOME_GL = "bbbbbbbb-0000-0000-0000-000000000000"
HOME_ID = "eeeeeeee-0000-0000-0000-000000000000"
R1 = "cccccccc-1111-1111-1111-111111111111"
R2 = "cccccccc-2222-2222-2222-222222222222"
Z1 = "cccccccc-9999-9999-9999-999999999999"
SCENE1 = "dddddddd-1111-1111-1111-111111111111"
SCHED1 = "ffffffff-1111-1111-1111-111111111111"
SCHED2 = "ffffffff-2222-2222-2222-222222222222"
SCRIPT_CUSTOM = "99999999-aaaa-bbbb-cccc-111111111111"


def sample_resources(include_home=True):
    res = [
        {
            "id": L1, "type": "light", "metadata": {"name": "Desk"},
            "on": {"on": False}, "dimming": {"brightness": 50.0},
            "color_temperature": {
                "mirek": 320, "mirek_valid": True,
                "mirek_schema": {"mirek_minimum": 153, "mirek_maximum": 454},
            },
            "color": {"xy": {"x": 0.4, "y": 0.4}},
            "effects": {
                "status": "candle",
                "effect_values": ["no_effect", "candle", "fire", "<script>", "BAD CAPS", "candle"],
            },
        },
        {
            "id": L2, "type": "light", "metadata": {"name": "Floor"},
            "on": {"on": False}, "dimming": {"brightness": 30.0},
            "color_temperature": {"mirek": None, "mirek_valid": False},
        },
        {
            "id": L3, "type": "light", "metadata": {"name": "Bedside"},
            "on": {"on": False}, "dimming": {"brightness": 40.0},
        },
        {
            "id": L4, "type": "light", "metadata": {"name": "Loose Lamp"},
            "on": {"on": False}, "dimming": {"brightness": 100.0},
        },
        {"id": GL1, "type": "grouped_light", "on": {"on": False}, "dimming": {"brightness": 50.0}},
        {"id": GL2, "type": "grouped_light", "on": {"on": False}, "dimming": {"brightness": 40.0}},
        {
            "id": R1, "type": "room", "metadata": {"name": "Office"},
            "children": [{"rid": L1, "rtype": "light"}, {"rid": L2, "rtype": "light"}],
            "services": [{"rid": GL1, "rtype": "grouped_light"}],
        },
        {
            "id": R2, "type": "room", "metadata": {"name": "Bedroom"},
            "children": [{"rid": L3, "rtype": "light"}],
            "services": [{"rid": GL2, "rtype": "grouped_light"}],
        },
        {
            "id": Z1, "type": "zone", "metadata": {"name": "Upstairs"},
            "children": [{"rid": L1, "rtype": "light"}, {"rid": L3, "rtype": "light"}],
        },
        {
            "id": SCENE1, "type": "scene", "metadata": {"name": "Focus"},
            "group": {"rid": R1, "rtype": "room"}, "status": {"active": "inactive"},
        },
    ]
    if include_home:
        res.append({"id": HOME_GL, "type": "grouped_light", "on": {"on": False}})
        res.append({
            "id": HOME_ID, "type": "bridge_home",
            "services": [{"rid": HOME_GL, "rtype": "grouped_light"}],
        })
    return res


class Quiet(hue.Hue):
    def __init__(self, config=None):
        self.emitted = []
        hue.load_config = lambda: dict(config or {})
        super().__init__()

    def emit(self):
        self.emitted.append(self.snapshot())

    def discover_now(self):
        return []


class Base(unittest.TestCase):
    def setUp(self):
        self.real = (hue.https_request, hue.load_config, hue.save_config, hue.remove_config,
                     hue.CONFIG_DIR, hue.CONFIG_PATH)
        self.dir = tempfile.mkdtemp()
        hue.CONFIG_DIR = os.path.join(self.dir, "hue-lights")
        hue.CONFIG_PATH = os.path.join(hue.CONFIG_DIR, "config.json")

    def tearDown(self):
        (hue.https_request, hue.load_config, hue.save_config, hue.remove_config,
         hue.CONFIG_DIR, hue.CONFIG_PATH) = self.real
        shutil.rmtree(self.dir)

    def make_hue(self, resources=None):
        h = Quiet(PIN)
        res = sample_resources() if resources is None else resources
        hue.https_request = lambda *a, **k: (200, {"data": res}, None)
        h.refresh()
        h.emitted.clear()
        return h


class RichLightControlTests(Base):
    def test_build_model_rich_fields(self):
        rooms, total, on = hue.build_model(sample_resources())
        self.assertEqual((total, on), (4, 0))
        office = next(r for r in rooms if r["id"] == R1)
        desk = next(l for l in office["lights"] if l["id"] == L1)
        floor = next(l for l in office["lights"] if l["id"] == L2)
        bedroom = next(r for r in rooms if r["id"] == R2)
        bedside = bedroom["lights"][0]

        self.assertTrue(desk["supports_color"])
        self.assertTrue(desk["supports_ct"])
        self.assertEqual(desk["mirek"], 320)
        self.assertEqual(desk["mirek_min"], 153)
        self.assertEqual(desk["mirek_max"], 454)
        self.assertEqual(desk["effect"], "candle")
        self.assertEqual(desk["available_effects"], ["no_effect", "candle", "fire"])

        self.assertFalse(floor["supports_color"])
        self.assertTrue(floor["supports_ct"])
        self.assertIsNone(floor["mirek"])
        self.assertEqual((floor["mirek_min"], floor["mirek_max"]), (153, 500))
        self.assertEqual(floor["effect"], "no_effect")
        self.assertEqual(floor["available_effects"], [])

        self.assertFalse(bedside["supports_color"])
        self.assertFalse(bedside["supports_ct"])

    def test_mirek_xy_effect_commands_and_optimistic(self):
        h = self.make_hue()
        h.handle({"cmd": "light", "id": L1, "mirek": 250})
        self.assertEqual(h.pending[("light", L1)], {"color_temperature": {"mirek": 250}, "on": {"on": True}})
        office = next(r for r in h.rooms if r["id"] == R1)
        desk = next(l for l in office["lights"] if l["id"] == L1)
        self.assertTrue(desk["on"])
        self.assertEqual(desk["mirek"], 250)
        self.assertEqual(desk["color"], hue.mirek_to_hex(250))

        # Clamping mirek to 153..500
        h.pending.clear()
        h.handle({"cmd": "light", "id": L1, "mirek": 50})
        self.assertEqual(h.pending[("light", L1)]["color_temperature"]["mirek"], 153)
        h.pending.clear()
        h.handle({"cmd": "light", "id": L1, "mirek": 900})
        self.assertEqual(h.pending[("light", L1)]["color_temperature"]["mirek"], 500)

        # XY on group
        h.pending.clear()
        h.handle({"cmd": "group", "id": GL1, "xy": [0.651234, 0.312345]})
        self.assertEqual(h.pending[("grouped_light", GL1)], {
            "color": {"xy": {"x": 0.6512, "y": 0.3123}},
            "on": {"on": True},
        })
        self.assertIsNone(desk["mirek"])
        self.assertEqual(desk["color"], hue.xy_to_hex(0.6512, 0.3123))

        # Effect turns on unless no_effect
        h.pending.clear()
        h.handle({"cmd": "light", "id": L2, "effect": "fireplace"})
        self.assertEqual(h.pending[("light", L2)], {"effects": {"effect": "fireplace"}, "on": {"on": True}})
        h.pending.clear()
        h.handle({"cmd": "light", "id": L2, "effect": "no_effect"})
        self.assertEqual(h.pending[("light", L2)], {"effects": {"effect": "no_effect"}})

    def test_hostile_mirek_xy_effect_rejected(self):
        h = self.make_hue()
        hostile = [
            {"cmd": "light", "id": L1, "mirek": float("nan")},
            {"cmd": "light", "id": L1, "mirek": float("inf")},
            {"cmd": "light", "id": L1, "mirek": True},
            {"cmd": "light", "id": L1, "mirek": "300"},
            {"cmd": "light", "id": L1, "xy": [-0.1, 0.5]},
            {"cmd": "light", "id": L1, "xy": [0.5, 1.2]},
            {"cmd": "light", "id": L1, "xy": [float("nan"), 0.5]},
            {"cmd": "light", "id": L1, "xy": [True, 0.5]},
            {"cmd": "light", "id": L1, "xy": [0.5]},
            {"cmd": "light", "id": L1, "xy": "0.5,0.5"},
            {"cmd": "light", "id": L1, "effect": "bad-dash"},
            {"cmd": "light", "id": L1, "effect": "UPPER"},
            {"cmd": "light", "id": L1, "effect": "<script>"},
            {"cmd": "light", "id": L1, "effect": "a" * 33},
            {"cmd": "light", "id": L1, "effect": ""},
            {"cmd": "light", "id": L1, "effect": 123},
        ]
        for cmd in hostile:
            h.handle(cmd)
            self.assertEqual(h.pending, {}, cmd)


class AllOnTests(Base):
    def test_all_on_uses_bridge_home_when_no_exclusions(self):
        h = self.make_hue(sample_resources(include_home=True))
        self.assertEqual(h.bridge_home_gl, HOME_GL)
        h.handle({"cmd": "all_on"})
        self.assertEqual(h.pending, {("grouped_light", HOME_GL): {"on": {"on": True}}})
        self.assertEqual(h.on_count, 4)
        self.assertTrue(all(r["on"] for r in h.rooms))
        self.assertEqual(len(h.emitted), 1)

    def test_all_on_with_exclude_rooms(self):
        h = self.make_hue(sample_resources(include_home=True))
        h.handle({"cmd": "all_on", "exclude_rooms": [R2, "not-a-uuid"]})
        self.assertEqual(h.pending, {
            ("grouped_light", GL1): {"on": {"on": True}},
            ("light", L4): {"on": {"on": True}},
        })
        office = next(r for r in h.rooms if r["id"] == R1)
        bedroom = next(r for r in h.rooms if r["id"] == R2)
        other = next(r for r in h.rooms if r["kind"] == "other")
        self.assertTrue(office["on"])
        self.assertFalse(bedroom["on"])
        self.assertTrue(other["on"])
        self.assertEqual(h.on_count, 3)

    def test_all_on_without_bridge_home_queues_rooms_and_other(self):
        h = self.make_hue(sample_resources(include_home=False))
        self.assertEqual(h.bridge_home_gl, "")
        h.handle({"cmd": "all_on", "exclude_rooms": []})
        self.assertEqual(h.pending, {
            ("grouped_light", GL1): {"on": {"on": True}},
            ("grouped_light", GL2): {"on": {"on": True}},
            ("light", L4): {"on": {"on": True}},
        })
        self.assertEqual(h.on_count, 4)


class SseTests(Base):
    def test_parse_sse_data_line_and_model_update(self):
        h = self.make_hue()
        line = "data: " + json.dumps([{
            "type": "update",
            "data": [
                {
                    "id": L1, "type": "light",
                    "on": {"on": True},
                    "dimming": {"brightness": 77.5},
                    "color_temperature": {"mirek": 280, "mirek_valid": True},
                },
                {
                    "id": GL2, "type": "grouped_light",
                    "on": {"on": True}, "dimming": {"brightness": 65.0},
                },
                {"id": "bad-id", "type": "light", "on": {"on": True}},
            ],
        }]) + "\n"
        self.assertTrue(h.handle_sse_line(line))
        office = next(r for r in h.rooms if r["id"] == R1)
        desk = next(l for l in office["lights"] if l["id"] == L1)
        bedroom = next(r for r in h.rooms if r["id"] == R2)
        self.assertTrue(desk["on"])
        self.assertEqual(desk["bri"], 77.5)
        self.assertEqual(desk["mirek"], 280)
        self.assertTrue(office["on"])
        self.assertEqual(office["on_count"], 1)
        self.assertTrue(bedroom["on"])
        self.assertEqual(bedroom["bri"], 65.0)
        self.assertEqual(len(h.emitted), 1)

        # XY update clears mirek and updates swatch
        xy_line = "data: " + json.dumps([{
            "type": "update",
            "data": [{"id": L1, "type": "light", "color": {"xy": {"x": 0.65, "y": 0.3}}}],
        }])
        self.assertTrue(h.handle_sse_line(xy_line))
        self.assertIsNone(desk["mirek"])
        self.assertEqual(desk["color"], hue.xy_to_hex(0.65, 0.3))

        # Non-data / invalid / stale generation ignored
        self.assertFalse(h.handle_sse_line(": hi\n"))
        self.assertFalse(h.handle_sse_line("id: 123:0\n"))
        self.assertFalse(h.handle_sse_line("data: not-json\n"))
        self.assertFalse(h.handle_sse_line("data: " + json.dumps([{"type": "add", "data": []}])) )
        self.assertFalse(h.handle_sse_line(line, generation=h.conn_generation + 99))

    def test_iter_bounded_lines_drops_oversized(self):
        chunks = [b"data: ok1\n", b"data: " + b"x" * 200 + b"\n", b"data: ok2\n"]
        it = iter(chunks)
        lines = list(hue.iter_bounded_lines(lambda: next(it, b""), max_line=50))
        self.assertEqual(lines, [b"data: ok1\n", b"data: ok2\n"])

    def test_open_sse_stream_enforces_tls_pin(self):
        cert = os.path.join(self.dir, "c.pem")
        key = os.path.join(self.dir, "k.pem")
        openssl_bin = shutil.which("openssl") or (
            r"C:\Program Files\Git\usr\bin\openssl.exe"
            if os.name == "nt" and os.path.isfile(r"C:\Program Files\Git\usr\bin\openssl.exe")
            else "openssl"
        )
        subprocess.run([openssl_bin, "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                        "-subj", "/CN=" + BRIDGE_ID, "-keyout", key, "-out", cert],
                       check=True, capture_output=True)
        with open(cert, "rb") as fh:
            pem = fh.read().decode("ascii")
        der = ssl.PEM_cert_to_DER_cert(pem)
        fp = hue.fingerprint(der)

        srv_sock = socket.socket()
        srv_sock.bind(("127.0.0.1", 0))
        srv_sock.listen(4)
        port = srv_sock.getsockname()[1]
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(cert, key)
        stop = threading.Event()
        received_headers = []

        def serve():
            srv_sock.settimeout(0.2)
            while not stop.is_set():
                try:
                    c, _ = srv_sock.accept()
                except OSError:
                    continue
                sc = None
                try:
                    sc = ctx.wrap_socket(c, server_side=True)
                    req = sc.recv(4096)
                    if req:
                        received_headers.append(req)
                        payload = b'data: [{"type":"update","data":[{"id":"' + L1.encode() + b'","type":"light","on":{"on":true}}]}]\n\n'
                        sc.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n" + payload)
                except OSError:
                    pass
                finally:
                    try:
                        (sc or c).close()
                    except OSError:
                        pass

        t = threading.Thread(target=serve, daemon=True)
        t.start()
        try:
            # Wrong pin rejected BEFORE sending app key
            with self.assertRaises(hue.PinError):
                hue.open_sse_stream("127.0.0.1", "secret_key_123",
                                    {"fingerprint": "0" * 64, "bridge_id": BRIDGE_ID}, port=port)
            self.assertEqual(received_headers, [])

            # Correct pin succeeds and streams SSE data
            conn, resp, sock = hue.open_sse_stream("127.0.0.1", "secret_key_123",
                                                   {"fingerprint": fp, "bridge_id": BRIDGE_ID}, port=port)
            try:
                lines = list(hue.iter_bounded_lines(lambda: resp.read1(4096)))
            finally:
                resp.close()
                conn.close()
                if sock is not None:
                    sock.close()
            self.assertTrue(any(b"text/event-stream" in h and b"secret_key_123" in h for h in received_headers))
            updates = [u for line in lines for u in hue.parse_sse_data_line(line)]
            self.assertEqual(updates, [("light", L1, {"on": True})])
        finally:
            stop.set()
            srv_sock.close()


class ScheduleTests(Base):
    def test_parse_behavior_scripts_and_instances(self):
        res = sample_resources() + [
            {"id": SCRIPT_CUSTOM, "type": "behavior_script", "metadata": {"name": "Custom Schedule", "category": "schedule"}},
            {
                "id": SCHED1, "type": "behavior_instance", "script_id": SCRIPT_CUSTOM,
                "enabled": True, "metadata": {"name": "<b>Wake Up</b>"},
                "configuration": {
                    "where": [{"group": {"rid": R1, "rtype": "room"}}],
                    "when": {
                        "time_point": {"type": "time", "time": {"hour": 7, "minute": 15}},
                        "recurrence_days": ["monday", "wednesday", "friday"],
                    },
                    "what": [{"on": {"on": True}, "dimming": {"brightness": 85}}],
                    "fade_in_duration": {"seconds": 600},
                },
            },
            {
                "id": SCHED2, "type": "behavior_instance", "script_id": SCRIPT_CUSTOM,
                "enabled": False, "metadata": {"name": "Sunset Lamp"},
                "configuration": {
                    "where": [{"items": [{"rid": L1, "rtype": "light"}]}],
                    "when": {
                        "time_point": {"type": "sunset", "offset": {"minutes": -15}},
                        "recurrence_days": ["saturday", "sunday"],
                    },
                    "what": [{"recall": {"rid": SCENE1, "rtype": "scene"}}],
                },
            },
        ]
        rooms, _, _ = hue.build_model(res)
        schedules, script_id = hue.parse_schedules(res, rooms)
        self.assertEqual(script_id, SCRIPT_CUSTOM)
        self.assertEqual(len(schedules), 2)
        wake, sunset = schedules  # "bWake Up/b" sorts before "Sunset Lamp"
        self.assertEqual(wake["id"], SCHED1)
        self.assertEqual(wake["name"], "bWake Up/b")
        self.assertEqual(wake["target_kind"], "room")
        self.assertEqual(wake["target_id"], R1)
        self.assertEqual(wake["target_name"], "Office")
        self.assertEqual(wake["trigger_kind"], "time")
        self.assertEqual(wake["time"], "07:15")
        self.assertEqual(wake["days"], ["mon", "wed", "fri"])
        self.assertEqual(wake["action"], "on")
        self.assertEqual(wake["bri"], 85)
        self.assertEqual(wake["fade_min"], 10)
        self.assertEqual(wake["source"], "bridge")

        self.assertEqual(sunset["target_kind"], "light")
        self.assertEqual(sunset["target_name"], "Desk")
        self.assertEqual(sunset["trigger_kind"], "sunset")
        self.assertEqual(sunset["offset_min"], -15)
        self.assertEqual(sunset["days"], ["sat", "sun"])
        self.assertEqual(sunset["action"], "scene")
        self.assertEqual(sunset["scene_id"], SCENE1)

    def test_schedule_payload_roundtrip_and_fallback_script_id(self):
        resources = sample_resources()
        rooms, _, _ = hue.build_model(resources)
        _, fallback = hue.parse_schedules(resources)
        self.assertEqual(fallback, hue.DEFAULT_SCHEDULE_SCRIPT_ID)

        cmd = {
            "cmd": "schedule_create",
            "name": "Night Off",
            "enabled": True,
            "target_kind": "room",
            "target_id": R1,
            "trigger_kind": "time",
            "time": "23:30",
            "days": ["mon", "fri"],
            "action": "off",
            "fade_min": 5,
        }
        payload = hue.build_schedule_payload(cmd, fallback, rooms=rooms)
        self.assertIsNotNone(payload)
        self.assertEqual(payload["script_id"], hue.DEFAULT_SCHEDULE_SCRIPT_ID)
        cfg = payload["configuration"]
        self.assertIn("when_extended", cfg)
        self.assertNotIn("when", cfg)
        self.assertNotIn("fade_out_duration", cfg)
        self.assertEqual(cfg["where"], [{"group": {"rid": R1, "rtype": "room"}}])
        self.assertEqual(cfg["what"][0]["group"], {"rid": R1, "rtype": "room"})
        self.assertEqual(cfg["what"][0]["actions"][0]["action"], {"on": {"on": False}})
        parsed, _ = hue.parse_schedules(resources + [dict(payload, id=SCHED1)], rooms=rooms)
        self.assertEqual(len(parsed), 1)
        self.assertEqual(parsed[0]["name"], "Night Off")
        self.assertEqual(parsed[0]["target_kind"], "room")
        self.assertEqual(parsed[0]["target_id"], R1)
        self.assertEqual(parsed[0]["time"], "23:30")
        self.assertEqual(parsed[0]["days"], ["mon", "fri"])
        self.assertEqual(parsed[0]["action"], "off")

        # Single-light schedule includes parent room group + items and caps name to 32 chars
        light_cmd = {
            "cmd": "schedule_create",
            "name": "A" * 50,
            "enabled": True,
            "target_kind": "light",
            "target_id": L1,
            "trigger_kind": "time",
            "time": "08:15",
            "days": ["tue"],
            "action": "on",
            "bri": 65,
        }
        light_payload = hue.build_schedule_payload(light_cmd, fallback, rooms=rooms)
        self.assertIsNotNone(light_payload)
        self.assertEqual(len(light_payload["metadata"]["name"]), 32)
        self.assertEqual(light_payload["configuration"]["where"][0]["group"], {"rid": R1, "rtype": "room"})
        self.assertEqual(light_payload["configuration"]["where"][0]["items"], [{"rid": L1, "rtype": "light"}])
        parsed_light, _ = hue.parse_schedules(resources + [dict(light_payload, id=SCHED2)], rooms=rooms)
        self.assertEqual(parsed_light[0]["target_kind"], "light")
        self.assertEqual(parsed_light[0]["target_id"], L1)
        self.assertEqual(parsed_light[0]["action"], "on")
        self.assertEqual(parsed_light[0]["bri"], 65)

        # Single-light not in any room falls back to bridge_home group
        home_id = "dddddddd-dddd-dddd-dddd-dddddddddddd"
        loose_payload = hue.build_schedule_payload(light_cmd, fallback, rooms=[], bridge_home_id=home_id)
        self.assertIsNotNone(loose_payload)
        self.assertEqual(loose_payload["configuration"]["where"][0]["group"], {"rid": home_id, "rtype": "bridge_home"})
        self.assertEqual(loose_payload["configuration"]["where"][0]["items"], [{"rid": L1, "rtype": "light"}])
        # Room with no lights cannot build on/off action payload
        self.assertIsNone(hue.build_schedule_payload(cmd, fallback, rooms=[]))

        # Light Theme + end_time round-trip on bridge payload
        theme_cmd = {
            "cmd": "schedule_create",
            "name": "Reading Window",
            "enabled": True,
            "target_kind": "light",
            "target_id": L1,
            "trigger_kind": "time",
            "time": "19:00",
            "end_time": "23:00",
            "days": ["mon", "wed"],
            "action": "theme",
            "theme_id": "reading",
        }
        theme_payload = hue.build_schedule_payload(theme_cmd, fallback, rooms=rooms, themes=hue.BUILTIN_THEMES)
        self.assertIsNotNone(theme_payload)
        self.assertEqual(theme_payload["configuration"]["when_extended"]["end_at"]["time_point"], {"type": "time", "time": {"hour": 23, "minute": 0}})
        parsed_theme, _ = hue.parse_schedules(resources + [dict(theme_payload, id=SCHED1)], rooms=rooms, themes=hue.BUILTIN_THEMES)
        self.assertEqual(parsed_theme[0]["action"], "theme")
        self.assertEqual(parsed_theme[0]["theme_id"], "reading")
        self.assertEqual(parsed_theme[0]["time"], "19:00")
        self.assertEqual(parsed_theme[0]["end_time"], "23:00")
        self.assertIsNone(hue.build_schedule_payload(dict(theme_cmd, end_time="25:99"), fallback, rooms=rooms))
        self.assertIsNone(hue.build_schedule_payload(dict(theme_cmd, theme_id="nonexistent"), fallback, rooms=rooms))

        # Invalid schedule_create inputs rejected
        self.assertIsNone(hue.build_schedule_payload(dict(cmd, time="25:00"), rooms=rooms))
        self.assertIsNone(hue.build_schedule_payload(dict(cmd, target_id="bad"), rooms=rooms))
        self.assertIsNone(hue.build_schedule_payload(dict(cmd, days=["funday"]), rooms=rooms))
        self.assertIsNone(hue.build_schedule_payload(dict(cmd, action="scene", scene_id="bad"), rooms=rooms))
        self.assertIsNone(hue.build_schedule_payload(dict(cmd, fade_min=float("nan")), rooms=rooms))

    def test_schedule_cap_and_commands(self):
        many = sample_resources() + [
            {
                "id": "%08x-ffff-1111-1111-111111111111" % i,
                "type": "behavior_instance", "enabled": True,
                "metadata": {"name": "S%d" % i},
                "configuration": {
                    "where": [{"group": {"rid": R1, "rtype": "room"}}],
                    "when": {"time_point": {"type": "time", "time": {"hour": 8, "minute": 0}}},
                    "what": [{"on": {"on": True}}],
                },
            }
            for i in range(150)
        ]
        schedules, _ = hue.parse_schedules(many)
        self.assertEqual(len(schedules), hue.MAX_SCHEDULES)

        # End-to-end schedule_create, schedule_toggle, schedule_delete via api_queue
        res = sample_resources() + [{
            "id": SCHED1, "type": "behavior_instance", "enabled": True,
            "metadata": {"name": "Morning"},
            "configuration": {
                "where": [{"group": {"rid": R1, "rtype": "room"}}],
                "when": {"time_point": {"type": "time", "time": {"hour": 7, "minute": 0}}},
                "what": [{"on": {"on": True}}],
            },
        }]
        h = self.make_hue(res)
        sent = []
        hue.https_request = lambda ip, method, path, body=None, headers=None, **k: sent.append((method, path, body)) or (200, {"data": []}, None)

        # Unknown target rejected
        h.handle({"cmd": "schedule_create", "name": "Bad", "target_kind": "room",
                  "target_id": "99999999-9999-9999-9999-999999999999",
                  "trigger_kind": "time", "time": "08:00", "action": "on"})
        self.assertEqual(h.api_queue, [])

        # Valid create, update, toggle, delete
        h.handle({"cmd": "schedule_create", "name": "Good", "target_kind": "light", "target_id": L1,
                  "trigger_kind": "sunrise", "offset_min": 10, "days": ["mon"], "action": "on", "bri": 60})
        h.handle({"cmd": "schedule_update", "id": SCHED1, "name": "Updated Morning", "target_kind": "room",
                  "target_id": R1, "trigger_kind": "time", "time": "08:30", "days": ["tue"], "action": "off"})
        h.handle({"cmd": "schedule_toggle", "id": SCHED1, "enabled": False})
        h.handle({"cmd": "schedule_delete", "id": SCHED1})
        # Unknown schedule ID ignored
        h.handle({"cmd": "schedule_update", "id": SCHED2, "name": "Nope", "target_kind": "room",
                  "target_id": R1, "trigger_kind": "time", "time": "08:30", "action": "off"})
        h.handle({"cmd": "schedule_delete", "id": SCHED2})

        while h.send_api_queue():
            pass
        self.assertEqual([(m, p) for m, p, _ in sent], [
            ("POST", "/clip/v2/resource/behavior_instance"),
            ("PUT", "/clip/v2/resource/behavior_instance/" + SCHED1),
            ("PUT", "/clip/v2/resource/behavior_instance/" + SCHED1),
            ("DELETE", "/clip/v2/resource/behavior_instance/" + SCHED1),
        ])
        self.assertEqual(sent[1][2]["metadata"]["name"], "Updated Morning")
        self.assertNotIn("type", sent[1][2])
        self.assertNotIn("script_id", sent[1][2])
        self.assertEqual(sent[2][2], {"enabled": False})
        self.assertEqual(h.last_refresh, 0.0)


class RuleEngineTests(Base):
    def make_rule(self, **overrides):
        base = {
            "id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa1",
            "name": "Desk -> Floor",
            "enabled": True,
            "kind": "follow",
            "trigger_kind": "light",
            "trigger_id": L1,
            "trigger_state": "on",
            "targets": [{"kind": "light", "id": L2, "action": "on", "bri": None, "scene_id": ""}],
            "mirror_off": False,
            "match_bri": False,
            "time_start": "",
            "time_end": "",
            "only_if_off": False,
        }
        base.update(overrides)
        return base

    def test_follow_mirror_off_and_match_bri(self):
        h = self.make_hue()
        r = self.make_rule(mirror_off=True, match_bri=True)
        h.handle({"cmd": "rule_save", "rule": r})
        self.assertEqual(len(h.rules), 1)
        self.assertTrue(hue._plat.is_private_path(os.path.join(hue.CONFIG_DIR, "rules.json")))

        # L1 turns on at bri 72 via SSE -> L2 turns on at bri 72
        ev_on = "data: " + json.dumps([{"type": "update", "data": [
            {"id": L1, "type": "light", "on": {"on": True}, "dimming": {"brightness": 72.0}},
        ]}])
        h.handle_sse_line(ev_on, now_mono=100.0)
        self.assertEqual(h.pending[("light", L2)], {"on": {"on": True}, "dimming": {"brightness": 72.0}})
        self.assertEqual(len(h.rule_log), 1)

        # L1 dims to 45 after cooldown -> L2 matches brightness 45
        h.pending.clear()
        ev_dim = "data: " + json.dumps([{"type": "update", "data": [
            {"id": L1, "type": "light", "dimming": {"brightness": 45.0}},
        ]}])
        h.handle_sse_line(ev_dim, now_mono=105.0)
        self.assertEqual(h.pending[("light", L2)], {"on": {"on": True}, "dimming": {"brightness": 45.0}})

        # L1 turns off after cooldown -> mirror_off turns L2 off
        h.pending.clear()
        ev_off = "data: " + json.dumps([{"type": "update", "data": [
            {"id": L1, "type": "light", "on": {"on": False}},
        ]}])
        h.handle_sse_line(ev_off, now_mono=110.0)
        self.assertEqual(h.pending[("light", L2)], {"on": {"on": False}})

    def test_exclusive_rule(self):
        h = self.make_hue()
        # Start with L2 on
        h.apply_optimistic("light", L2, {"on": {"on": True}})
        r = self.make_rule(kind="exclusive", targets=[{"kind": "light", "id": L2, "action": "off", "bri": None, "scene_id": ""}])
        h.handle({"cmd": "rule_save", "rule": r})
        ev = "data: " + json.dumps([{"type": "update", "data": [{"id": L1, "type": "light", "on": {"on": True}}]}])
        h.handle_sse_line(ev, now_mono=200.0)
        self.assertEqual(h.pending[("light", L2)], {"on": {"on": False}})

    def test_time_window_including_overnight(self):
        # Daytime window 08:00-18:00
        self.assertFalse(hue.in_time_window("08:00", "18:00", now=(7, 59)))
        self.assertTrue(hue.in_time_window("08:00", "18:00", now=(8, 0)))
        self.assertTrue(hue.in_time_window("08:00", "18:00", now=(17, 59)))
        self.assertFalse(hue.in_time_window("08:00", "18:00", now=(18, 0)))

        # Overnight window 22:00-06:00
        self.assertFalse(hue.in_time_window("22:00", "06:00", now=(21, 59)))
        self.assertTrue(hue.in_time_window("22:00", "06:00", now=(22, 0)))
        self.assertTrue(hue.in_time_window("22:00", "06:00", now=(0, 30)))
        self.assertTrue(hue.in_time_window("22:00", "06:00", now=(5, 59)))
        self.assertFalse(hue.in_time_window("22:00", "06:00", now=(6, 0)))
        self.assertFalse(hue.in_time_window("22:00", "06:00", now=(14, 0)))

        h = self.make_hue()
        h.handle({"cmd": "rule_save", "rule": self.make_rule(time_start="22:00", time_end="06:00")})
        ev_on = "data: " + json.dumps([{"type": "update", "data": [{"id": L1, "type": "light", "on": {"on": True}}]}])
        # Outside window (14:00) -> does not fire
        h.handle_sse_line(ev_on, now_mono=300.0, now_time=(14, 0))
        self.assertEqual(h.pending, {})
        # Reset L1 off, then turn on inside overnight window (01:30) -> fires
        h.apply_optimistic("light", L1, {"on": {"on": False}})
        h.handle_sse_line(ev_on, now_mono=310.0, now_time=(1, 30))
        self.assertEqual(h.pending[("light", L2)], {"on": {"on": True}})

    def test_only_if_off(self):
        h = self.make_hue()
        h.apply_optimistic("light", L2, {"on": {"on": True}})
        r = self.make_rule(only_if_off=True, targets=[
            {"kind": "light", "id": L2, "action": "on", "bri": 90, "scene_id": ""},
            {"kind": "light", "id": L3, "action": "on", "bri": 50, "scene_id": ""},
        ])
        h.handle({"cmd": "rule_save", "rule": r})
        ev_on = "data: " + json.dumps([{"type": "update", "data": [{"id": L1, "type": "light", "on": {"on": True}}]}])
        h.handle_sse_line(ev_on, now_mono=400.0)
        self.assertNotIn(("light", L2), h.pending)  # L2 was already on -> skipped
        self.assertEqual(h.pending[("light", L3)], {"on": {"on": True}, "dimming": {"brightness": 50.0}})

    def test_desktop_wake_and_sleep(self):
        h = self.make_hue()
        r_wake = self.make_rule(
            id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa2", name="Wake Office",
            kind="desktop", trigger_kind="desktop", trigger_id="wake", trigger_state="",
            targets=[{"kind": "room", "id": R1, "action": "on", "bri": None, "scene_id": SCENE1}],
        )
        r_sleep = self.make_rule(
            id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa3", name="Sleep All",
            kind="desktop", trigger_kind="desktop", trigger_id="sleep", trigger_state="",
            targets=[{"kind": "room", "id": R2, "action": "off", "bri": None, "scene_id": ""}],
        )
        h.handle({"cmd": "rule_save", "rule": r_wake})
        h.handle({"cmd": "rule_save", "rule": r_sleep})
        h.handle({"cmd": "desktop_event", "event": "wake"})
        self.assertEqual(h.pending[("scene", SCENE1)], {"recall": {"action": "active"}})
        h.pending.clear()
        h.handle({"cmd": "desktop_event", "event": "sleep"})
        self.assertEqual(h.pending[("grouped_light", GL2)], {"on": {"on": False}})

    def test_symmetric_pair_echo_suppression_no_loop(self):
        h = self.make_hue()
        r_ab = self.make_rule(
            id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa4", name="A->B",
            trigger_id=L1, targets=[{"kind": "light", "id": L2, "action": "on", "bri": None, "scene_id": ""}],
            mirror_off=True,
        )
        r_ba = self.make_rule(
            id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa5", name="B->A",
            trigger_id=L2, targets=[{"kind": "light", "id": L1, "action": "on", "bri": None, "scene_id": ""}],
            mirror_off=True,
        )
        h.handle({"cmd": "rule_save", "rule": r_ab})
        h.handle({"cmd": "rule_save", "rule": r_ba})
        self.assertEqual(len(h.rules), 2)
        self.assertEqual(h.error_code, "")

        # L1 turns on at t=500.0 -> A->B fires and suppresses L2 until 501.5
        ev_a = "data: " + json.dumps([{"type": "update", "data": [{"id": L1, "type": "light", "on": {"on": True}}]}])
        h.handle_sse_line(ev_a, now_mono=500.0)
        self.assertEqual(list(h.pending), [("light", L2)])
        self.assertEqual(len(h.rule_log), 1)

        # Simulate L2 SSE echo arriving 0.2s later even if L2's optimistic state were reset
        h.pending.clear()
        for r in h.rooms:
            for l in r["lights"]:
                if l["id"] == L2:
                    l["on"] = False
        ev_b = "data: " + json.dumps([{"type": "update", "data": [{"id": L2, "type": "light", "on": {"on": True}}]}])
        h.handle_sse_line(ev_b, now_mono=500.2)
        self.assertEqual(h.pending, {})  # Echo suppressed! B->A did NOT loop back!
        self.assertEqual(len(h.rule_log), 1)

    def test_cooldown_and_pause_and_log_cap(self):
        h = self.make_hue()
        h.handle({"cmd": "rule_save", "rule": self.make_rule()})
        ev_on = "data: " + json.dumps([{"type": "update", "data": [{"id": L1, "type": "light", "on": {"on": True}}]}])
        h.handle_sse_line(ev_on, now_mono=600.0)
        self.assertEqual(len(h.pending), 1)

        # Within 2.0s cooldown -> ignored
        h.pending.clear()
        h.apply_optimistic("light", L1, {"on": {"on": False}})
        h.handle_sse_line(ev_on, now_mono=601.0)
        self.assertEqual(h.pending, {})

        # Pause rules -> ignored even after cooldown
        h.handle({"cmd": "rules_pause", "paused": True})
        self.assertTrue(h.snapshot()["rules_paused"])
        h.apply_optimistic("light", L1, {"on": {"on": False}})
        h.handle_sse_line(ev_on, now_mono=605.0)
        self.assertEqual(h.pending, {})

        # Unpause -> fires again, and rule_log caps at 20
        h.handle({"cmd": "rules_pause", "paused": False})
        for i in range(25):
            h.pending.clear()
            h.apply_optimistic("light", L1, {"on": {"on": False}})
            h.handle_sse_line(ev_on, now_mono=700.0 + i * 5.0)
        self.assertEqual(len(h.rule_log), hue.MAX_RULE_LOG)

    def test_cycle_detection_and_hostile_rules(self):
        # Contradictory cycle: A ON -> B OFF and B OFF -> A OFF
        r1 = self.make_rule(id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaa11", trigger_id=L1, trigger_state="on",
                            targets=[{"kind": "light", "id": L2, "action": "off", "bri": None, "scene_id": ""}])
        r2 = self.make_rule(id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaa12", trigger_id=L2, trigger_state="off",
                            targets=[{"kind": "light", "id": L1, "action": "off", "bri": None, "scene_id": ""}])
        self.assertTrue(hue.detect_rule_cycles([r1, r2]))

        # Safe mutual exclusion: A ON -> B OFF and B ON -> A OFF (allowed!)
        r2_excl = self.make_rule(id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaa13", trigger_id=L2, trigger_state="on",
                                 targets=[{"kind": "light", "id": L1, "action": "off", "bri": None, "scene_id": ""}])
        self.assertEqual(hue.detect_rule_cycles([r1, r2_excl]), "")

        # Chain depth 4 (> 3) rejected; depth 3 allowed
        c1 = self.make_rule(id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaa21", trigger_id=L1,
                            targets=[{"kind": "light", "id": L2, "action": "on", "bri": None, "scene_id": ""}])
        c2 = self.make_rule(id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaa22", trigger_id=L2,
                            targets=[{"kind": "light", "id": L3, "action": "on", "bri": None, "scene_id": ""}])
        c3 = self.make_rule(id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaa23", trigger_id=L3,
                            targets=[{"kind": "light", "id": L4, "action": "on", "bri": None, "scene_id": ""}])
        c4 = self.make_rule(id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaa24", trigger_id=L4,
                            targets=[{"kind": "light", "id": L5, "action": "on", "bri": None, "scene_id": ""}])
        self.assertEqual(hue.detect_rule_cycles([c1, c2, c3]), "")
        self.assertTrue(hue.detect_rule_cycles([c1, c2, c3, c4]))

        # Saving contradictory cycle via Hue rejects and keeps existing rules intact
        h = self.make_hue()
        h.handle({"cmd": "rule_save", "rule": r1})
        h.handle({"cmd": "rule_save", "rule": r2})
        self.assertEqual(len(h.rules), 1)
        self.assertEqual(h.error_code, "errRuleCycle")

        # Hostile / invalid rules rejected
        for bad in (
            None, "nope", {},
            self.make_rule(id="not-a-uuid"),
            self.make_rule(kind="evil"),
            self.make_rule(trigger_kind="bridge"),
            self.make_rule(trigger_kind="desktop", trigger_id="reboot"),
            self.make_rule(targets=[]),
            self.make_rule(targets=[{"kind": "light", "id": L1, "action": "on", "bri": None, "scene_id": ""}]),  # self-target
            self.make_rule(targets=[{"kind": "light", "id": "%08x-1111-1111-1111-111111111111" % i,
                                     "action": "on", "bri": None, "scene_id": ""} for i in range(17)]),
            self.make_rule(time_start="22:00", time_end=""),
            self.make_rule(time_start="99:99", time_end="06:00"),
            self.make_rule(mirror_off="yes"),
            self.make_rule(targets=[{"kind": "light", "id": L2, "action": "on", "bri": float("nan"), "scene_id": ""}]),
        ):
            self.assertIsNone(hue.validate_rule(bad), bad)

    def test_rules_persistence_hardening(self):
        # Symlinked rules.json rejected on load
        os.makedirs(hue.CONFIG_DIR, mode=0o700)
        other = os.path.join(self.dir, "other.json")
        with open(other, "w") as fh:
            json.dump({"paused": True, "rules": [self.make_rule()]}, fh)
        os.symlink(other, os.path.join(hue.CONFIG_DIR, "rules.json"))
        self.assertEqual(hue.load_rules(), {"paused": False, "rules": []})
        os.unlink(os.path.join(hue.CONFIG_DIR, "rules.json"))

        # Oversized rules.json rejected
        with open(os.path.join(hue.CONFIG_DIR, "rules.json"), "w") as fh:
            fh.write(" " * (hue.MAX_CONFIG + 1))
        self.assertEqual(hue.load_rules(), {"paused": False, "rules": []})

        # Toggle and delete persist cleanly
        h = self.make_hue()
        r = self.make_rule()
        h.handle({"cmd": "rule_save", "rule": r})
        h.handle({"cmd": "rule_toggle", "id": r["id"], "enabled": False})
        self.assertFalse(hue.load_rules()["rules"][0]["enabled"])
        h.handle({"cmd": "rule_delete", "id": r["id"]})
        self.assertEqual(hue.load_rules()["rules"], [])

    def test_state_aware_echo_suppression(self):
        h = self.make_hue()
        # A ON -> B ON, B ON -> C ON (should be suppressed on B's ON echo),
        # B OFF -> C ON (opposite external toggle within 1.5s MUST fire!)
        r_ab = self.make_rule(
            id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaab01", name="A->B",
            trigger_id=L1, trigger_state="on",
            targets=[{"kind": "light", "id": L2, "action": "on", "bri": None, "scene_id": ""}],
        )
        r_bc_on = self.make_rule(
            id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaab02", name="B ON->C",
            trigger_id=L2, trigger_state="on",
            targets=[{"kind": "light", "id": L3, "action": "on", "bri": None, "scene_id": ""}],
        )
        r_bc_off = self.make_rule(
            id="aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaab03", name="B OFF->C",
            trigger_id=L2, trigger_state="off",
            targets=[{"kind": "light", "id": L3, "action": "on", "bri": None, "scene_id": ""}],
        )
        for r in (r_ab, r_bc_on, r_bc_off):
            h.handle({"cmd": "rule_save", "rule": r})

        # L1 turns on at t=800.0 -> A->B fires and stores (801.5, True)
        ev_a = "data: " + json.dumps([{"type": "update", "data": [{"id": L1, "type": "light", "on": {"on": True}}]}])
        h.handle_sse_line(ev_a, now_mono=800.0)
        self.assertEqual(h.pending, {("light", L2): {"on": {"on": True}}})
        self.assertEqual(h.echo_suppress[("light", L2)], (800.0 + hue.RULE_ECHO_WINDOW, True))

        # Same-state ON echo 0.2s later -> suppressed (B ON->C does NOT fire)
        h.pending.clear()
        h.apply_optimistic("light", L2, {"on": {"on": False}})
        ev_b_on = "data: " + json.dumps([{"type": "update", "data": [{"id": L2, "type": "light", "on": {"on": True}}]}])
        h.handle_sse_line(ev_b_on, now_mono=800.2)
        self.assertEqual(h.pending, {})

        # Opposite external toggle (B OFF) 0.4s later -> NOT suppressed (B OFF->C FIRES!)
        ev_b_off = "data: " + json.dumps([{"type": "update", "data": [{"id": L2, "type": "light", "on": {"on": False}}]}])
        h.handle_sse_line(ev_b_off, now_mono=800.4)
        self.assertEqual(h.pending, {("light", L3): {"on": {"on": True}}})

        # Backward compatibility: legacy bare float timestamp still suppresses any transition
        h.pending.clear()
        h.rule_last_fired.clear()
        h.apply_optimistic("light", L2, {"on": {"on": True}})
        h.echo_suppress[("light", L2)] = 905.0
        h.handle_sse_line(ev_b_off, now_mono=900.0)
        self.assertEqual(h.pending, {})


class LightThemeTests(Base):
    def test_hex_to_xy_and_builtins(self):
        self.assertEqual(len(hue.BUILTIN_THEMES), 8)
        ids = [t["id"] for t in hue.BUILTIN_THEMES]
        self.assertEqual(ids, ["reading", "relax", "focus", "sunset", "ocean", "cyberpunk", "fireplace", "nightlight"])
        self.assertTrue(all(t["built_in"] is True for t in hue.BUILTIN_THEMES))

        for color in ("#ff0000", "#00ff00", "#0000ff", "#ffffff", "#000000", "ff6b35", "#FFD9A0"):
            xy = hue.hex_to_xy(color)
            self.assertIsNotNone(xy, color)
            self.assertEqual(len(xy), 2)
            self.assertTrue(0.0 <= xy[0] <= 1.0 and 0.0 <= xy[1] <= 1.0)
        # Red has higher x than blue; blue has lower y than green
        red = hue.hex_to_xy("#ff0000")
        green = hue.hex_to_xy("#00ff00")
        blue = hue.hex_to_xy("#0000ff")
        self.assertGreater(red[0], blue[0])
        self.assertGreater(green[1], blue[1])

        for bad in (None, "", "#123", "#1234567", "#gggggg", "not-hex", 12345):
            self.assertIsNone(hue.hex_to_xy(bad), bad)

    def test_theme_save_delete_persistence_and_builtin_protection(self):
        h = self.make_hue()
        self.assertEqual(len(h.snapshot()["themes"]), 8)

        # Save custom theme (auto-UUID)
        h.handle({"cmd": "theme_save", "theme": {
            "name": "Cozy Purple", "hex": "#9b59b6", "mirek": None, "bri": 68, "effect": "no_effect",
        }})
        self.assertEqual(len(h.custom_themes), 1)
        tid = h.custom_themes[0]["id"]
        self.assertFalse(h.custom_themes[0]["built_in"])
        self.assertEqual(len(h.snapshot()["themes"]), 9)
        self.assertTrue(hue._plat.is_private_path(os.path.join(hue.CONFIG_DIR, "themes.json")))

        # Upsert existing custom theme by id
        h.handle({"cmd": "theme_save", "theme": {
            "id": tid, "name": "Cozy Violet", "hex": "#8e44ad", "mirek": None, "bri": 75, "effect": "candle",
        }})
        self.assertEqual(len(h.custom_themes), 1)
        self.assertEqual(h.custom_themes[0]["name"], "Cozy Violet")
        self.assertEqual(hue.load_themes()[0]["bri"], 75)

        # Cannot overwrite or delete a built-in theme
        h.handle({"cmd": "theme_save", "theme": {
            "id": "reading", "name": "Hacked", "hex": "#000000", "mirek": 200, "bri": 50, "effect": "no_effect",
        }})
        self.assertEqual(len(h.custom_themes), 1)
        h.handle({"cmd": "theme_delete", "id": "reading"})
        self.assertEqual(len(h.snapshot()["themes"]), 9)

        # Delete custom theme persists
        h.handle({"cmd": "theme_delete", "id": tid})
        self.assertEqual(h.custom_themes, [])
        self.assertEqual(hue.load_themes(), [])

        # Symlinked themes.json rejected
        other = os.path.join(self.dir, "other_themes.json")
        with open(other, "w") as fh:
            json.dump([{"id": "custom1", "name": "Sneaky", "hex": "#112233", "bri": 50}], fh)
        os.unlink(os.path.join(hue.CONFIG_DIR, "themes.json"))
        os.symlink(other, os.path.join(hue.CONFIG_DIR, "themes.json"))
        self.assertEqual(hue.load_themes(), [])

    def test_theme_apply_ct_vs_color_and_effects(self):
        h = self.make_hue()

        # Nightlight (mirek=500) on L1 (supports_ct=True, mirek_max=454) clamps mirek to 454
        h.handle({"cmd": "theme_apply", "theme_id": "nightlight", "light_id": L1})
        self.assertEqual(h.pending[("light", L1)], {
            "on": {"on": True},
            "dimming": {"brightness": 12.0},
            "color_temperature": {"mirek": 454},
            "effects": {"effect": "no_effect"},
        })

        # Fireplace (mirek=450, effect="candle") on L1 includes candle effect
        h.pending.clear()
        h.handle({"cmd": "theme_apply", "theme_id": "fireplace", "light_id": L1})
        self.assertEqual(h.pending[("light", L1)], {
            "on": {"on": True},
            "dimming": {"brightness": 60.0},
            "color_temperature": {"mirek": 450},
            "effects": {"effect": "candle"},
        })

        # Fireplace on L2 (supports_ct=True, available_effects=[]) omits unsupported "candle" effect
        h.pending.clear()
        h.handle({"cmd": "theme_apply", "theme_id": "fireplace", "light_id": L2})
        self.assertEqual(h.pending[("light", L2)], {
            "on": {"on": True},
            "dimming": {"brightness": 60.0},
            "color_temperature": {"mirek": 450},
        })

        # Cyberpunk (mirek=None) on L1 (supports_color=True) uses color.xy
        h.pending.clear()
        h.handle({"cmd": "theme_apply", "theme_id": "cyberpunk", "light_id": L1})
        xy = hue.hex_to_xy("#ff2e93")
        self.assertEqual(h.pending[("light", L1)], {
            "on": {"on": True},
            "dimming": {"brightness": 85.0},
            "color": {"xy": {"x": xy[0], "y": xy[1]}},
            "effects": {"effect": "no_effect"},
        })

        # Cyberpunk on L3 (dimmable-only: no CT, no color) omits color and CT
        h.pending.clear()
        h.handle({"cmd": "theme_apply", "theme_id": "cyberpunk", "light_id": L3})
        self.assertEqual(h.pending[("light", L3)], {
            "on": {"on": True},
            "dimming": {"brightness": 85.0},
            "effects": {"effect": "no_effect"},
        })

        # Unknown light or unknown theme ignored
        h.pending.clear()
        h.handle({"cmd": "theme_apply", "theme_id": "nonexistent", "light_id": L1})
        h.handle({"cmd": "theme_apply", "theme_id": "reading", "light_id": "99999999-9999-9999-9999-999999999999"})
        self.assertEqual(h.pending, {})


class LocalScheduleTests(Base):
    def test_schedule_mode_persistence_and_local_crud(self):
        res = sample_resources() + [{
            "id": SCHED1, "type": "behavior_instance", "enabled": True,
            "metadata": {"name": "Bridge Morning"},
            "configuration": {
                "where": [{"group": {"rid": R1, "rtype": "room"}}],
                "when": {"time_point": {"type": "time", "time": {"hour": 7, "minute": 0}}},
                "what": [{"on": {"on": True}}],
            },
        }]
        h = self.make_hue(res)
        self.assertEqual(h.snapshot()["schedule_mode"], "bridge")
        self.assertEqual(len(h.schedules), 1)

        # Switch schedule_mode to local and verify persistence + 0600 mode
        h.handle({"cmd": "schedule_mode", "mode": "local"})
        self.assertEqual(h.snapshot()["schedule_mode"], "local")
        self.assertEqual(hue.load_local_schedules()["mode"], "local")
        self.assertTrue(hue._plat.is_private_path(os.path.join(hue.CONFIG_DIR, "local_schedules.json")))
        # Invalid mode ignored
        h.handle({"cmd": "schedule_mode", "mode": "cloud"})
        self.assertEqual(h.schedule_mode, "local")

        # Create local schedule -> saved locally, combined in h.schedules, api_queue stays empty
        h.handle({
            "cmd": "schedule_create", "name": "Desk Wake", "target_kind": "light", "target_id": L1,
            "trigger_kind": "time", "time": "08:15", "days": ["mon", "wed", "fri"],
            "action": "on", "bri": 80, "fade_min": 2,
        })
        self.assertEqual(h.api_queue, [])
        self.assertEqual(len(h.local_schedules), 1)
        self.assertEqual(len(h.schedules), 2)
        local_s = h.local_schedules[0]
        self.assertEqual(local_s["source"], "local")
        self.assertEqual(local_s["target_name"], "Desk")
        self.assertEqual(local_s["time"], "08:15")
        self.assertEqual(local_s["days"], ["mon", "wed", "fri"])

        # Toggle local schedule locally (does NOT touch bridge api_queue)
        h.handle({"cmd": "schedule_toggle", "id": local_s["id"], "enabled": False})
        self.assertEqual(h.api_queue, [])
        self.assertFalse(h.local_schedules[0]["enabled"])
        self.assertFalse(hue.load_local_schedules()["schedules"][0]["enabled"])

        # Update local schedule in place (preserves ID & enabled state, updates time/name/action)
        h.handle({
            "cmd": "schedule_update", "id": local_s["id"], "name": "Desk Evening", "target_kind": "light",
            "target_id": L1, "trigger_kind": "time", "time": "21:45", "days": ["tue", "thu"],
            "action": "off", "fade_min": 5,
        })
        self.assertEqual(h.api_queue, [])
        self.assertEqual(len(h.local_schedules), 1)
        self.assertEqual(h.local_schedules[0]["id"], local_s["id"])
        self.assertEqual(h.local_schedules[0]["name"], "Desk Evening")
        self.assertEqual(h.local_schedules[0]["time"], "21:45")
        self.assertEqual(h.local_schedules[0]["days"], ["tue", "thu"])
        self.assertEqual(h.local_schedules[0]["action"], "off")
        self.assertFalse(h.local_schedules[0]["enabled"])
        self.assertEqual(hue.load_local_schedules()["schedules"][0]["time"], "21:45")

        # Toggle bridge schedule still queues PUT to Bridge
        h.handle({"cmd": "schedule_toggle", "id": SCHED1, "enabled": False})
        self.assertEqual(len(h.api_queue), 1)
        self.assertEqual(h.api_queue[0][0], "PUT")

        # Delete local schedule locally
        h.api_queue.clear()
        h.handle({"cmd": "schedule_delete", "id": local_s["id"]})
        self.assertEqual(h.api_queue, [])
        self.assertEqual(h.local_schedules, [])
        self.assertEqual(len(h.schedules), 1)
        self.assertEqual(hue.load_local_schedules()["schedules"], [])

    def test_check_local_schedules_weekday_and_dedup(self):
        h = self.make_hue()
        h.handle({"cmd": "schedule_mode", "mode": "local"})
        # Schedule 1: Monday 08:30 -> L1 ON @ 75%
        h.handle({
            "cmd": "schedule_create", "name": "Mon Desk", "target_kind": "light", "target_id": L1,
            "time": "08:30", "days": ["mon"], "action": "on", "bri": 75,
        })
        # Schedule 2: Every day 22:00 -> R1 scene SCENE1
        h.handle({
            "cmd": "schedule_create", "name": "Night Scene", "target_kind": "room", "target_id": R1,
            "time": "22:00", "days": [], "action": "scene", "scene_id": SCENE1,
        })

        # Tuesday 08:30 -> Monday-only schedule must NOT fire
        tue_0830 = datetime.datetime(2026, 11, 24, 8, 30)  # 2026-11-24 is Tuesday
        self.assertEqual(tue_0830.weekday(), 1)
        self.assertEqual(h.check_local_schedules(now=tue_0830), 0)
        self.assertEqual(h.pending, {})

        # Monday 08:30 -> fires once
        mon_0830 = datetime.datetime(2026, 11, 23, 8, 30)  # Monday
        self.assertEqual(mon_0830.weekday(), 0)
        self.assertEqual(h.check_local_schedules(now=mon_0830), 1)
        self.assertEqual(h.pending[("light", L1)], {"on": {"on": True}, "dimming": {"brightness": 75.0}})

        # Calling again in the same minute is deduplicated!
        h.pending.clear()
        self.assertEqual(h.check_local_schedules(now=mon_0830), 0)
        self.assertEqual(h.pending, {})

        # Next Monday at 08:30 fires again
        next_mon_0830 = datetime.datetime(2026, 11, 30, 8, 30)
        self.assertEqual(h.check_local_schedules(now=next_mon_0830), 1)
        self.assertIn(("light", L1), h.pending)

        # Everyday 22:00 scene fires on Tuesday
        h.pending.clear()
        tue_2200 = datetime.datetime(2026, 11, 24, 22, 0)
        self.assertEqual(h.check_local_schedules(now=tue_2200), 1)
        self.assertEqual(h.pending[("scene", SCENE1)], {"recall": {"action": "active"}})

    def test_local_schedule_lock_fails_closed_and_preserves_claims(self):
        h1 = self.make_hue()
        h1.handle({"cmd": "schedule_mode", "mode": "local"})
        h1.handle({
            "cmd": "schedule_create", "name": "Desk 09:00", "target_kind": "light", "target_id": L1,
            "time": "09:00", "days": ["mon"], "action": "on", "bri": 80,
        })
        # Second independent helper loads the same persisted schedules
        h2 = self.make_hue()
        mon_0900 = datetime.datetime(2026, 11, 23, 9, 0)
        self.assertEqual(h1.check_local_schedules(now=mon_0900), 1)
        # Second helper in the same minute must NOT double-fire
        self.assertEqual(h2.check_local_schedules(now=mon_0900), 0)
        # Writing schedule_mode from stale h2 preserves h1's last_fired claim on disk
        h2.handle({"cmd": "schedule_mode", "mode": "local"})
        persisted = hue.load_local_schedules()["schedules"][0]
        self.assertEqual(persisted.get("last_fired"), "2026-11-23 09:00")

        # Symlinked lock file fails closed and never touches the symlink target
        victim = os.path.join(os.path.dirname(hue.CONFIG_DIR), "victim.txt")
        with open(victim, "w") as f:
            f.write("KEEP")
        lock_path = os.path.join(hue.CONFIG_DIR, ".local_schedules.lock")
        if os.path.exists(lock_path):
            os.unlink(lock_path)
        os.symlink(victim, lock_path)
        self.assertFalse(hue.claim_local_schedule_bucket(persisted["id"], "2026-11-30 09:00"))
        with open(victim) as f:
            self.assertEqual(f.read(), "KEEP")

    def test_sse_iter_bounded_lines_times_out_on_dripping_partial_line(self):
        chunks = [b"data: partial", None, None]
        def reader():
            if not chunks:
                return b""
            c = chunks.pop(0)
            if c is None:
                time.sleep(0.04)
            return c
        with self.assertRaises(OSError):
            list(hue.iter_bounded_lines(reader, max_line=1024, line_timeout=0.03))


class AudioSynthTests(Base):
    def _sine_samples(self, freq, n=512, sr=16000, amp=0.9):
        return [amp * math.sin(2.0 * math.pi * freq * i / sr) for i in range(n)]

    def test_analyze_pcm_bands_and_beat_tracker(self):
        # 100 Hz sine -> bass dominates
        b1, m1, t1 = hue.analyze_pcm_bands(self._sine_samples(100.0), sample_rate=16000)
        self.assertGreater(b1, 0.7)
        self.assertGreater(b1, m1 * 3.0)
        self.assertGreater(b1, t1 * 3.0)

        # 4000 Hz sine (raw s16le bytes) -> treble dominates
        s4k = [int(28000 * math.sin(2.0 * math.pi * 4000.0 * i / 16000.0)) for i in range(512)]
        raw_bytes = struct.pack("<%dh" % len(s4k), *s4k)
        b2, m2, t2 = hue.analyze_pcm_bands(raw_bytes, sample_rate=16000)
        self.assertGreater(t2, 0.3)
        self.assertGreater(t2, b2 * 3.0)
        self.assertGreater(t2, m2 * 2.0)

        # Empty -> zeros
        self.assertEqual(hue.analyze_pcm_bands([]), (0.0, 0.0, 0.0))

        # AudioBeatTracker detects sudden bass hit and respects min_beat_gap
        tracker = hue.AudioBeatTracker()
        for i in range(6):
            _, _, _, beat = tracker.update(0.05, 0.05, 0.05, now_mono=10.0 + i * 0.05)
            self.assertFalse(beat)
        b, m, t, beat = tracker.update(0.9, 0.2, 0.1, now_mono=10.5)
        self.assertTrue(beat)
        self.assertTrue(0.0 <= b <= 1.0 and 0.0 <= m <= 1.0 and 0.0 <= t <= 1.0)
        # Immediate second hit within min_beat_gap suppressed
        _, _, _, beat2 = tracker.update(0.95, 0.2, 0.1, now_mono=10.55)
        self.assertFalse(beat2)

    def test_demo_beat_levels_and_map_synth_frame(self):
        b0, m0, t0, beat0 = hue.demo_beat_levels(0.0, bpm=120.0)
        b1, m1, t1, beat1 = hue.demo_beat_levels(0.25, bpm=120.0)
        b2, m2, t2, beat2 = hue.demo_beat_levels(0.50, bpm=120.0)
        self.assertTrue(beat0)
        self.assertFalse(beat1)
        self.assertTrue(beat2)
        self.assertGreater(b0, b1)
        for v in (b0, m0, t0, b1, m1, t1):
            self.assertTrue(0.0 <= v <= 1.0)

        for mode in hue.SYNTH_MODES:
            for palette in hue.SYNTH_PALETTES:
                for band in hue.SYNTH_BANDS:
                    frame = hue.map_synth_frame(1, (0.8, 0.4, 0.6, True), mode, palette, band, 1.2, 0.4, 1.5)
                    self.assertTrue(1 <= frame["bri"] <= 100)
                    self.assertEqual(len(frame["xy"]), 2)
                    self.assertTrue(0.0 <= frame["xy"][0] <= 1.0 and 0.0 <= frame["xy"][1] <= 1.0)
                    self.assertRegex(frame["hex"], r"^#[0-9a-f]{6}$")

    def test_synth_demo_lifecycle_and_missing_parec(self):
        h = self.make_hue()
        try:
            h.handle({
                "cmd": "synth_config", "source": "demo", "mode": "club", "palette": "aurora",
                "room_id": R1, "sensitivity": 1.3, "smoothness": 0.3,
                "light_bands": {L1: "bass", L2: "treble"},
            })
            snap = h.snapshot()["synth"]
            self.assertEqual(snap["source"], "demo")
            self.assertEqual(snap["palette"], "aurora")
            self.assertEqual(snap["room_id"], R1)
            self.assertEqual(snap["light_bands"], {L1: "bass", L2: "treble"})
            self.assertFalse(snap["running"])

            # Start demo synth -> queues lights in R1 (L1, L2) and suppresses echo
            h.handle({"cmd": "synth_start"})
            self.assertTrue(h.snapshot()["synth"]["running"])
            deadline = time.monotonic() + 1.5
            while time.monotonic() < deadline and ("light", L1) not in h.pending:
                time.sleep(0.03)
            self.assertIn(("light", L1), h.pending)
            self.assertIn(("light", L2), h.pending)
            self.assertNotIn(("light", L3), h.pending)  # outside room R1
            self.assertIn("color", h.pending[("light", L1)])  # L1 supports color
            self.assertNotIn("color", h.pending[("light", L2)])  # L2 is CT-only
            self.assertIn(("light", L1), h.echo_suppress)

            # Switching capture source while running MUST stop synth (never auto-launch parec)
            h.handle({"cmd": "synth_config", "source": "mic"})
            self.assertFalse(h.snapshot()["synth"]["running"])
            self.assertEqual(h.snapshot()["synth"]["source"], "mic")

            # Stop cleanly
            h.handle({"cmd": "synth_stop"})
            snap_stopped = h.snapshot()["synth"]
            self.assertFalse(snap_stopped["running"])
            self.assertEqual((snap_stopped["bass"], snap_stopped["mids"], snap_stopped["treble"]), (0.0, 0.0, 0.0))

            # Missing `parec` sets error cleanly and stops without crashing
            real_which = hue.shutil.which
            real_find_cap = hue._plat.find_windows_capture_exe
            try:
                hue.shutil.which = lambda _: None
                hue._plat.find_windows_capture_exe = lambda which_fn=None: (which_fn or hue.shutil.which)("maprisma-lights-capture.exe")
                h.handle({"cmd": "synth_config", "source": "system"})
                h.handle({"cmd": "synth_start"})
                deadline = time.monotonic() + 1.5
                while time.monotonic() < deadline and h.snapshot()["synth"]["running"]:
                    time.sleep(0.02)
                snap_err = h.snapshot()["synth"]
                self.assertFalse(snap_err["running"])
                self.assertTrue(bool(snap_err["error"]))
            finally:
                hue._plat.find_windows_capture_exe = real_find_cap
                hue.shutil.which = real_which
        finally:
            h.synth.stop(emit=False)

    def test_synth_source_switch_before_popen_never_launches_parec(self):
        h = self.make_hue()
        h.handle({"cmd": "synth_config", "source": "system"})
        at_which = threading.Event()
        release_which = threading.Event()
        popen_called = []

        def fake_which(name):
            if name in ("parec", "maprisma-lights-capture.exe"):
                at_which.set()
                release_which.wait(timeout=2.0)
                return "/usr/bin/parec"
            return None

        def fake_popen(*args, **kwargs):
            popen_called.append(args)
            raise AssertionError("Popen must not run after source switch stopped synth")

        orig_which = hue.shutil.which
        orig_find_cap = hue._plat.find_windows_capture_exe
        orig_popen = hue.subprocess.Popen
        try:
            hue.shutil.which = fake_which
            hue._plat.find_windows_capture_exe = lambda which_fn=None: (which_fn or hue.shutil.which)("maprisma-lights-capture.exe")
            hue.subprocess.Popen = fake_popen
            h.handle({"cmd": "synth_start"})
            self.assertTrue(at_which.wait(timeout=1.5))
            # Switch source while thread is paused right before Popen
            def release_soon():
                time.sleep(0.05)
                release_which.set()
            threading.Thread(target=release_soon, daemon=True).start()
            h.handle({"cmd": "synth_config", "source": "demo"})
            self.assertFalse(h.snapshot()["synth"]["running"])
            self.assertEqual(h.snapshot()["synth"]["source"], "demo")
            self.assertEqual(popen_called, [])
        finally:
            release_which.set()
            hue._plat.find_windows_capture_exe = orig_find_cap
            hue.shutil.which = orig_which
            hue.subprocess.Popen = orig_popen
            h.synth.stop(emit=False)


D1 = "aaaa1111-1111-1111-1111-111111111111"
D2 = "aaaa2222-2222-2222-2222-222222222222"
D3 = "aaaa3333-3333-3333-3333-333333333333"
D4 = "aaaa4444-4444-4444-4444-444444444444"
ENT_AREA1 = "eeeeeeee-aaaa-1111-1111-111111111111"
ENT_SVC1 = "eeeeeeee-1111-1111-1111-111111111111"
ENT_SVC2 = "eeeeeeee-2222-2222-2222-222222222222"
ENT_SVC3 = "eeeeeeee-3333-3333-3333-333333333333"

MINIMAL_PNG = b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\rIHDR" + struct.pack(">II", 16, 16) + b"\x08\x02\x00\x00\x00"
MINIMAL_JPG = (
    b"\xff\xd8\xff\xe0\x00\x10JFIF\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00"
    b"\xff\xc0\x00\x0b\x08" + struct.pack(">HH", 16, 16) + b"\x01\x01\x11\x00\xff\xd9"
)
MINIMAL_WEBP = b"RIFF\x1a\x00\x00\x00WEBPVP8 \x0e\x00\x00\x00\x30\x01\x00\x9d\x01\x2a" + struct.pack("<HH", 16, 16)
BOMB_PNG = b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\rIHDR" + struct.pack(">II", 20000, 20000) + b"\x08\x02\x00\x00\x00"


def sample_floorplan_resources():
    """Rich CLIP v2 resources with devices, entertainment services & entertainment_configuration."""
    return [
        {
            "id": D1, "type": "device",
            "services": [{"rid": L1, "rtype": "light"}, {"rid": ENT_SVC1, "rtype": "entertainment"}],
        },
        {
            "id": D2, "type": "device",
            "services": [{"rid": L2, "rtype": "light"}, {"rid": ENT_SVC2, "rtype": "entertainment"}],
        },
        {
            "id": D3, "type": "device",
            "services": [{"rid": L3, "rtype": "light"}, {"rid": ENT_SVC3, "rtype": "entertainment"}],
        },
        {"id": D4, "type": "device", "services": [{"rid": L4, "rtype": "light"}]},
        {"id": ENT_SVC1, "type": "entertainment", "owner": {"rid": D1, "rtype": "device"}},
        {"id": ENT_SVC2, "type": "entertainment", "owner": {"rid": D2, "rtype": "device"}},
        {"id": ENT_SVC3, "type": "entertainment", "owner": {"rid": D3, "rtype": "device"}},
        {
            "id": L1, "type": "light", "owner": {"rid": D1, "rtype": "device"},
            "metadata": {"name": "Desk Lamp"},
            "on": {"on": True}, "dimming": {"brightness": 80.0},
            "color_temperature": {"mirek": 280, "mirek_valid": True, "mirek_schema": {"mirek_minimum": 153, "mirek_maximum": 454}},
            "color": {"xy": {"x": 0.4, "y": 0.4}},
        },
        {
            "id": L2, "type": "light", "owner": {"rid": D2, "rtype": "device"},
            "metadata": {"name": "Floor Lamp"},
            "on": {"on": True}, "dimming": {"brightness": 65.0},
            "color": {"xy": {"x": 0.65, "y": 0.32}},
        },
        {
            "id": L3, "type": "light",  # omit owner to also test reverse device->light fallback
            "metadata": {"name": "Bedside"},
            "on": {"on": False}, "dimming": {"brightness": 40.0},
        },
        {
            "id": L4, "type": "light", "owner": {"rid": D4, "rtype": "device"},
            "metadata": {"name": "Loose Lamp"},
            "on": {"on": False}, "dimming": {"brightness": 100.0},
        },
        {"id": GL1, "type": "grouped_light", "on": {"on": True}, "dimming": {"brightness": 72.5}},
        {"id": GL2, "type": "grouped_light", "on": {"on": False}, "dimming": {"brightness": 40.0}},
        {
            "id": R1, "type": "room", "metadata": {"name": "Wohnzimmer", "archetype": "living_room"},
            "children": [{"rid": D1, "rtype": "device"}, {"rid": D2, "rtype": "device"}],
            "services": [{"rid": GL1, "rtype": "grouped_light"}],
        },
        {
            "id": R2, "type": "room", "metadata": {"name": "Schlafzimmer", "archetype": "bedroom"},
            "children": [{"rid": D3, "rtype": "device"}],
            "services": [{"rid": GL2, "rtype": "grouped_light"}],
        },
        {
            "id": Z1, "type": "zone", "metadata": {"name": "Evening Zone", "archetype": "lounge"},
            "children": [{"rid": L1, "rtype": "light"}, {"rid": L3, "rtype": "light"}],
        },
        {
            "id": ENT_AREA1, "type": "entertainment_configuration",
            "metadata": {"name": "<b>TV Area</b>"},
            "channels": [{
                "channel_id": 0,
                "position": {"x": -0.5, "y": 0.8, "z": 0.2},
                "members": [{"service": {"rid": ENT_SVC1, "rtype": "entertainment"}, "index": 0}],
            }],
            "locations": {
                "service_locations": [
                    {"service": {"rid": ENT_SVC1, "rtype": "entertainment"}, "positions": [{"x": -0.5, "y": 0.8, "z": 0.2}]},
                    {"service": {"rid": ENT_SVC2, "rtype": "entertainment"}, "position": {"x": 0.5, "y": 0.4, "z": -0.1}},
                ]
            },
        },
    ]


class FloorplanAndBridgeSyncTests(Base):
    def test_device_id_and_entertainment_areas_in_model_and_snapshot(self):
        res = sample_floorplan_resources()
        rooms, total, on = hue.build_model(res)
        self.assertEqual((total, on), (4, 2))
        living = next(r for r in rooms if r["id"] == R1)
        bed = next(r for r in rooms if r["id"] == R2)
        desk = next(l for l in living["lights"] if l["id"] == L1)
        bedside = next(l for l in bed["lights"] if l["id"] == L3)
        self.assertEqual(desk["device_id"], D1)
        # L3 had no owner field -> resolved via device.services reverse map
        self.assertEqual(bedside["device_id"], D3)

        areas = hue.parse_entertainment_areas(res)
        self.assertEqual(len(areas), 1)
        self.assertEqual(areas[0]["id"], ENT_AREA1)
        self.assertEqual(areas[0]["name"], "bTV Area/b")
        self.assertEqual(len(areas[0]["channels"]), 1)
        self.assertEqual(len(areas[0]["locations"]), 2)
        loc_by_light = {loc["light_id"]: loc for loc in areas[0]["locations"]}
        self.assertEqual(loc_by_light[L1]["service_id"], ENT_SVC1)
        self.assertEqual((loc_by_light[L1]["x"], loc_by_light[L1]["y"], loc_by_light[L1]["z"]), (-0.5, 0.8, 0.2))
        self.assertEqual(loc_by_light[L2]["service_id"], ENT_SVC2)

        h = self.make_hue(res)
        snap = h.snapshot()
        self.assertEqual(len(snap["entertainment_areas"]), 1)
        # Auto-bootstrapped from auto_bridge when no saved floorplan exists
        self.assertIsNotNone(snap["floorplan"])
        self.assertEqual(snap["floorplan"]["template_id"], "auto_bridge")
        self.assertEqual(len(snap["floorplan"]["boxes"]), 2)
        self.assertEqual(hue.compute_room_membership_diffs(snap["floorplan"], h.rooms), [])

    def test_all_six_templates_and_hue_room_auto_matching(self):
        rooms, _, _ = hue.build_model(sample_floorplan_resources())
        # Also test multilingual keyword matching when archetype is empty
        rooms_no_arch = [dict(r, archetype="") for r in rooms]
        for tid in hue.FLOORPLAN_TEMPLATES:
            fp = hue.build_floorplan_template(tid, rooms, bridge_id=BRIDGE_ID)
            self.assertIsNotNone(fp, tid)
            self.assertEqual(fp["template_id"], tid)
            self.assertEqual(fp["bridge_id"], BRIDGE_ID)
            self.assertIsNotNone(hue.validate_floorplan(fp), tid)
            self.assertGreaterEqual(len(fp["boxes"]), 1, tid)
            self.assertGreaterEqual(len(fp["stamps"]), 1, tid)
            # All 4 lights placed, and all room lights sit inside their matched room box (0 diffs!)
            self.assertEqual(set(fp["lamps"].keys()), {L1, L2, L3, L4}, tid)
            self.assertEqual(hue.compute_room_membership_diffs(fp, rooms), [], tid)

        # Multilingual German room names auto-match right boxes even without archetypes
        fp_house = hue.build_floorplan_template("one_bed_apt", rooms_no_arch, bridge_id=BRIDGE_ID)
        box_by_hue = {b["hue_id"]: b for b in fp_house["boxes"] if b["hue_id"]}
        self.assertEqual(box_by_hue[R1]["id"], "box-living")
        self.assertEqual(box_by_hue[R2]["id"], "box-bedroom")
        self.assertIsNone(hue.build_floorplan_template("nonexistent_template", rooms))

    def test_validate_floorplan_rejects_hostile_inputs_and_hardens_persistence(self):
        rooms, _, _ = hue.build_model(sample_floorplan_resources())
        good = hue.build_floorplan_template("family_house", rooms, bridge_id=BRIDGE_ID)
        self.assertIsNotNone(hue.validate_floorplan(good))

        # Auto-sync preference round-trip
        good_sync = dict(good, auto_sync=True)
        good_sync.pop("auto_sync_rooms", None)
        v_sync = hue.validate_floorplan(good_sync)
        self.assertTrue(v_sync["auto_sync"])
        self.assertTrue(v_sync["auto_sync_rooms"])

        # Selectable lamp icons: allowlisted icons persist, legacy aliases map, unknown safe names fall back to bulb
        for ic in hue.LAMP_ICONS:
            fp_ic = json.loads(json.dumps(good))
            fp_ic["lamps"][L1]["icon"] = ic
            v_ic = hue.validate_floorplan(fp_ic)
            self.assertIsNotNone(v_ic, ic)
            self.assertEqual(v_ic["lamps"][L1]["icon"], ic)
        fp_unk = json.loads(json.dumps(good))
        fp_unk["lamps"][L1]["icon"] = "unknown_icon_name"
        self.assertEqual(hue.validate_floorplan(fp_unk)["lamps"][L1]["icon"], "bulb")
        fp_alias = json.loads(json.dumps(good))
        fp_alias["lamps"][L1]["icon"] = "floor_lamp"
        self.assertEqual(hue.validate_floorplan(fp_alias)["lamps"][L1]["icon"], "floor")

        def mutated(**changes):
            copy = json.loads(json.dumps(good))
            copy.update(changes)
            return copy

        hostile_cases = [
            None, "nope", [],
            mutated(version=99),
            mutated(version=True),
            mutated(bridge_id="NOT_A_BRIDGE"),
            mutated(template_id="<script>"),
            mutated(entertainment_id="bad-uuid"),
            mutated(show_wires="yes"),
            mutated(auto_sync="true"),
            mutated(canvas=dict(good["canvas"], width=float("nan"))),
            mutated(canvas=dict(good["canvas"], zoom=float("inf"))),
            mutated(canvas=dict(good["canvas"], pan_x=float("-inf"))),
            mutated(canvas=dict(good["canvas"], snap="yes")),
            # Markup & bad UUIDs in boxes
            mutated(boxes=[dict(good["boxes"][0], name="<script>alert(1)</script>")]),
            mutated(boxes=[dict(good["boxes"][0], name="Living & Dining")]),
            mutated(boxes=[dict(good["boxes"][0], id="<bad>")]),
            mutated(boxes=[dict(good["boxes"][0], hue_id="not-a-uuid")]),
            mutated(boxes=[dict(good["boxes"][0], entertainment_area_id="not-a-uuid")]),
            mutated(boxes=[dict(good["boxes"][0], kind="evil")]),
            mutated(boxes=[dict(good["boxes"][0], archetype="<b>bad</b>")]),
            mutated(boxes=[dict(good["boxes"][0], x=float("nan"))]),
            mutated(boxes=[dict(good["boxes"][0], w=float("inf"))]),
            # Duplicate box id
            mutated(boxes=[good["boxes"][0], dict(good["boxes"][0])]),
            # Oversized boxes (>40)
            mutated(boxes=[dict(good["boxes"][0], id="b-%d" % i, hue_id=None) for i in range(41)]),
            # Invalid stamps & oversized stamps (>80)
            mutated(stamps=[{"id": "s1", "kind": "invalid", "x": 10, "y": 10, "w": 40, "h": 40, "rot": 0}]),
            mutated(stamps=[{"id": "s1", "kind": "sofa", "x": 10, "y": 10, "w": 40, "h": 40, "rot": 45}]),
            mutated(stamps=[{"id": "s1", "kind": "sofa", "x": float("nan"), "y": 10, "w": 40, "h": 40, "rot": 0}]),
            mutated(stamps=[{"id": "s-%d" % i, "kind": "door", "x": 10, "y": 10, "w": 40, "h": 40, "rot": 0} for i in range(81)]),
            # Invalid lamps & oversized lamps (>120)
            mutated(lamps={"not-a-uuid": {"x": 10, "y": 10, "z": 0.0, "icon": "bulb"}}),
            mutated(lamps={L1: {"x": float("nan"), "y": 10, "z": 0.0, "icon": "bulb"}}),
            mutated(lamps={L1: {"x": 10, "y": 10, "z": float("inf"), "icon": "bulb"}}),
            mutated(lamps={L1: {"x": 10, "y": 10, "z": 0.0, "icon": "<svg>"}}),
            mutated(lamps={"%08x-1111-1111-1111-111111111111" % i: {"x": 10, "y": 10, "z": 0.0, "icon": "bulb"} for i in range(121)}),
            # Invalid background
            mutated(background={"path": "/etc/passwd", "opacity": 0.5, "fit": "contain"}),
            mutated(background={"path": "", "opacity": float("nan"), "fit": "contain"}),
            mutated(background={"path": "", "opacity": 0.5, "fit": "stretch"}),
        ]
        for bad in hostile_cases:
            self.assertIsNone(hue.validate_floorplan(bad), bad)

        # Save -> 0600 atomic write + symlink & oversized rejection on load
        h = self.make_hue(sample_floorplan_resources())
        h.handle({"cmd": "floorplan_template", "template_id": "studio_loft"})
        fp_path = os.path.join(hue.CONFIG_DIR, "floorplan.json")
        self.assertTrue(hue._plat.is_private_path(fp_path))
        self.assertEqual(hue.load_floorplan()["template_id"], "studio_loft")

        # Symlinked floorplan.json rejected
        other = os.path.join(self.dir, "other_fp.json")
        with open(other, "w") as fh:
            json.dump(good, fh)
        os.unlink(fp_path)
        os.symlink(other, fp_path)
        self.assertIsNone(hue.load_floorplan())
        os.unlink(fp_path)

        # Oversized floorplan.json rejected
        with open(fp_path, "w") as fh:
            fh.write(" " * (hue.MAX_CONFIG + 1))
        self.assertIsNone(hue.load_floorplan())

    def test_light_rename_room_crud_and_scene_create(self):
        h = self.make_hue(sample_floorplan_resources())
        sent = []
        hue.https_request = lambda ip, method, path, body=None, headers=None, **k: sent.append((method, path, body)) or (200, {"data": []}, None)

        # 1. light_rename queues PUT light AND PUT device + optimistic update across rooms & zones
        h.handle({"cmd": "light_rename", "id": L1, "name": "  <b>Arc Lamp</b>  "})
        self.assertEqual(h.api_queue, [
            ("PUT", "/clip/v2/resource/light/" + L1, {"metadata": {"name": "bArc Lamp/b"}}),
            ("PUT", "/clip/v2/resource/device/" + D1, {"metadata": {"name": "bArc Lamp/b"}}),
        ])
        self.assertEqual(h._find_light(L1)["name"], "bArc Lamp/b")
        zone = next(r for r in h.rooms if r["id"] == Z1)
        self.assertEqual(next(l for l in zone["lights"] if l["id"] == L1)["name"], "bArc Lamp/b")

        # Hostile/empty/unknown light_rename rejected
        h.api_queue.clear()
        for bad in (
            {"cmd": "light_rename", "id": "bad", "name": "Ok"},
            {"cmd": "light_rename", "id": L5, "name": "Ok"},
            {"cmd": "light_rename", "id": L1, "name": "<><>"},
            {"cmd": "light_rename", "id": L1, "name": 123},
        ):
            h.handle(bad)
        self.assertEqual(h.api_queue, [])

        # 2. room_create (room & zone) + invalid rejection
        h.handle({"cmd": "room_create", "kind": "room", "name": "Home Office", "archetype": "office", "device_ids": [D4, D4]})
        h.handle({"cmd": "room_create", "kind": "zone", "name": "Reading Corner", "archetype": "reading", "light_ids": [L1, L2]})
        h.handle({"cmd": "room_create", "kind": "room", "name": "Bad Arch", "archetype": "evil_type", "device_ids": []})
        h.handle({"cmd": "room_create", "kind": "room", "name": "Bad Child", "archetype": "office", "device_ids": ["bad"]})
        self.assertEqual(h.api_queue, [
            ("POST", "/clip/v2/resource/room", {
                "metadata": {"name": "Home Office", "archetype": "office"},
                "children": [{"rid": D4, "rtype": "device"}],
            }),
            ("POST", "/clip/v2/resource/zone", {
                "metadata": {"name": "Reading Corner", "archetype": "reading"},
                "children": [{"rid": L1, "rtype": "light"}, {"rid": L2, "rtype": "light"}],
            }),
        ])

        # 3. room_update + optimistic rename + room_delete
        h.api_queue.clear()
        h.handle({"cmd": "room_update", "id": R1, "kind": "room", "name": "Living Studio", "archetype": "lounge", "children": [D1]})
        h.handle({"cmd": "room_update", "id": R1, "kind": "room", "archetype": "bad_arch"})
        h.handle({"cmd": "room_delete", "id": Z1, "kind": "zone"})
        h.handle({"cmd": "room_delete", "id": "99999999-9999-9999-9999-999999999999", "kind": "room"})
        self.assertEqual(next(r for r in h.rooms if r["id"] == R1)["name"], "Living Studio")
        self.assertEqual(h.api_queue, [
            ("PUT", "/clip/v2/resource/room/" + R1, {
                "metadata": {"name": "Living Studio", "archetype": "lounge"},
                "children": [{"rid": D1, "rtype": "device"}],
            }),
            ("DELETE", "/clip/v2/resource/zone/" + Z1, None),
        ])

        # 4. scene_create captures on, bri, mirek/color for every light in room
        h.api_queue.clear()
        h.handle({"cmd": "scene_create", "room_id": R1, "name": "Sunset Vibe"})
        h.handle({"cmd": "scene_create", "room_id": R2, "name": "All Off Scene"})
        h.handle({"cmd": "scene_create", "room_id": "99999999-9999-9999-9999-999999999999", "name": "Nope"})
        self.assertEqual(len(h.api_queue), 2)
        m1, p1, b1 = h.api_queue[0]
        self.assertEqual((m1, p1), ("POST", "/clip/v2/resource/scene"))
        self.assertEqual(b1["metadata"], {"name": "Sunset Vibe"})
        self.assertEqual(b1["group"], {"rid": R1, "rtype": "room"})
        acts = {a["target"]["rid"]: a["action"] for a in b1["actions"]}
        self.assertEqual(acts[L1], {"on": {"on": True}, "dimming": {"brightness": 80.0}, "color_temperature": {"mirek": 280}})
        self.assertTrue(acts[L2]["on"]["on"])
        self.assertEqual(acts[L2]["dimming"]["brightness"], 65.0)
        self.assertIn("color", acts[L2])
        # Off light in R2 only sets on: false
        acts_r2 = {a["target"]["rid"]: a["action"] for a in h.api_queue[1][2]["actions"]}
        self.assertEqual(acts_r2[L3], {"on": {"on": False}})

        # SSE metadata name update reflects external Hue app rename
        ev_rename = "data: " + json.dumps([{"type": "update", "data": [{"id": L2, "type": "light", "metadata": {"name": "Tall Lamp"}}]}])
        self.assertTrue(h.handle_sse_line(ev_rename))
        self.assertEqual(h._find_light(L2)["name"], "Tall Lamp")

    def test_floorplan_sync_rooms_respects_one_room_per_device_rule(self):
        h = self.make_hue(sample_floorplan_resources())
        fp = json.loads(json.dumps(h.snapshot()["floorplan"]))
        box_r1 = next(b for b in fp["boxes"] if b["hue_id"] == R1)
        box_r2 = next(b for b in fp["boxes"] if b["hue_id"] == R2)
        # Swap: move L2 (D2, in R1) into R2 box AND move L3 (D3, in R2) into R1 box!
        fp["lamps"][L2] = {"x": box_r2["x"] + 80.0, "y": box_r2["y"] + 80.0, "z": 0.0, "icon": "floor_lamp"}
        fp["lamps"][L3] = {"x": box_r1["x"] + 80.0, "y": box_r1["y"] + 80.0, "z": 0.0, "icon": "bulb"}
        h.handle({"cmd": "floorplan_save", "floorplan": fp})

        diffs = hue.compute_room_membership_diffs(h.floorplan, h.rooms)
        self.assertEqual({(d["light_id"], d["from_room_id"], d["to_room_id"]) for d in diffs}, {
            (L2, R1, R2), (L3, R2, R1),
        })

        h.handle({"cmd": "floorplan_sync_rooms"})
        # Phase A (removals) MUST precede Phase B (additions) so no device is ever in 2 rooms!
        self.assertEqual(len(h.api_queue), 4)
        # First 2 PUTs remove D2 from R1 and D3 from R2
        rem_calls = h.api_queue[:2]
        add_calls = h.api_queue[2:]
        rem_map = {path: [c["rid"] for c in body["children"]] for m, path, body in rem_calls}
        add_map = {path: [c["rid"] for c in body["children"]] for m, path, body in add_calls}
        self.assertEqual(rem_map["/clip/v2/resource/room/" + R1], [D1])
        self.assertEqual(rem_map["/clip/v2/resource/room/" + R2], [])
        self.assertEqual(add_map["/clip/v2/resource/room/" + R1], [D1, D3])
        self.assertEqual(add_map["/clip/v2/resource/room/" + R2], [D2])

    def test_entertainment_sync_and_floorplan_sync_all(self):
        h = self.make_hue(sample_floorplan_resources())
        fp = json.loads(json.dumps(h.snapshot()["floorplan"]))
        box_r1 = next(b for b in fp["boxes"] if b["hue_id"] == R1)
        box_r2 = next(b for b in fp["boxes"] if b["hue_id"] == R2)

        # Link box_r1 to ENT_AREA1 and place L1 at top-left, L2 at bottom-right of box_r1
        box_r1["entertainment_area_id"] = ENT_AREA1
        fp["lamps"][L1] = {"x": box_r1["x"], "y": box_r1["y"], "z": 0.5, "icon": "desk_lamp"}
        fp["lamps"][L2] = {"x": box_r1["x"] + box_r1["w"], "y": box_r1["y"] + box_r1["h"], "z": -0.25, "icon": "floor_lamp"}
        h.handle({"cmd": "floorplan_save", "floorplan": fp})

        positions = hue.compute_entertainment_positions(box_r1, h.floorplan, h.rooms)
        pos_map = {p["light_id"]: (p["x"], p["y"], p["z"]) for p in positions}
        # Top-left -> x=-1.0, y=1.0 (front TV wall); Bottom-right -> x=1.0, y=0.0 (back)
        self.assertEqual(pos_map[L1], (-1.0, 1.0, 0.5))
        self.assertEqual(pos_map[L2], (1.0, 0.0, -0.25))

        h.handle({"cmd": "entertainment_sync", "area_id": ENT_AREA1, "box_id": box_r1["id"]})
        self.assertEqual(len(h.api_queue), 1)
        m, p, b = h.api_queue[0]
        self.assertEqual((m, p), ("PUT", "/clip/v2/resource/entertainment_configuration/" + ENT_AREA1))
        locs = {sl["service"]["rid"]: sl["positions"][0] for sl in b["locations"]["service_locations"]}
        self.assertEqual(locs[ENT_SVC1], {"x": -1.0, "y": 1.0, "z": 0.5})
        self.assertEqual(locs[ENT_SVC2], {"x": 1.0, "y": 0.0, "z": -0.25})

        # Now test 1-click floorplan_sync_all: room rename + device move + new room + zone update + entertainment sync!
        h.api_queue.clear()
        fp2 = json.loads(json.dumps(h.floorplan))
        b_r1 = next(b for b in fp2["boxes"] if b["hue_id"] == R1)
        b_r2 = next(b for b in fp2["boxes"] if b["hue_id"] == R2)
        b_r1["name"] = "Cinema Room"
        b_r1["entertainment_area_id"] = None  # test top-level entertainment_id too!
        fp2["entertainment_id"] = ENT_AREA1
        # Move L2 into R2 box; add an unlinked new room box containing L4; add zone Z1 box containing L1 & L2
        fp2["lamps"][L2] = {"x": b_r2["x"] + 60.0, "y": b_r2["y"] + 60.0, "z": 0.0, "icon": "floor_lamp"}
        fp2["boxes"].append({
            "id": "box-new-office", "kind": "room", "hue_id": None,
            "name": "New Study", "archetype": "office",
            "x": 960.0, "y": 80.0, "w": 300.0, "h": 240.0, "entertainment_area_id": None,
        })
        fp2["lamps"][L4] = {"x": 1060.0, "y": 180.0, "z": 0.0, "icon": "desk_lamp"}
        fp2["boxes"].append({
            "id": "box-zone-1", "kind": "zone", "hue_id": Z1,
            "name": "Movie Zone", "archetype": "tv",
            "x": min(b_r1["x"], b_r2["x"]), "y": min(b_r1["y"], b_r2["y"]),
            "w": b_r1["w"] + b_r2["w"], "h": max(b_r1["h"], b_r2["h"]), "entertainment_area_id": None,
        })
        h.handle({"cmd": "floorplan_save", "floorplan": fp2})
        h.handle({"cmd": "floorplan_sync_all"})

        methods_paths = [(m, p) for m, p, _ in h.api_queue]
        # R1 removal MUST happen before R2 addition!
        idx_r1 = methods_paths.index(("PUT", "/clip/v2/resource/room/" + R1))
        idx_r2 = methods_paths.index(("PUT", "/clip/v2/resource/room/" + R2))
        self.assertLess(idx_r1, idx_r2)
        self.assertEqual(h.api_queue[idx_r1][2]["metadata"], {"name": "Cinema Room"})
        self.assertEqual([c["rid"] for c in h.api_queue[idx_r1][2]["children"]], [D1])
        self.assertEqual([c["rid"] for c in h.api_queue[idx_r2][2]["children"]], [D3, D2])
        # New room created with D4
        self.assertIn(("POST", "/clip/v2/resource/room"), methods_paths)
        post_room = next(b for m, p, b in h.api_queue if (m, p) == ("POST", "/clip/v2/resource/room"))
        self.assertEqual(post_room["metadata"], {"name": "New Study", "archetype": "office"})
        self.assertEqual(post_room["children"], [{"rid": D4, "rtype": "device"}])
        # Zone Z1 updated (name + archetype + lights L1, L2, L3 inside big zone box)
        self.assertIn(("PUT", "/clip/v2/resource/zone/" + Z1), methods_paths)
        put_zone = next(b for m, p, b in h.api_queue if (m, p) == ("PUT", "/clip/v2/resource/zone/" + Z1))
        self.assertEqual(put_zone["metadata"], {"name": "Movie Zone", "archetype": "tv"})
        self.assertEqual({c["rid"] for c in put_zone["children"]}, {L1, L2, L3})
        # Entertainment area synced via top-level entertainment_id
        self.assertIn(("PUT", "/clip/v2/resource/entertainment_configuration/" + ENT_AREA1), methods_paths)

    def test_floorplan_background_commands_and_security(self):
        h = self.make_hue(sample_floorplan_resources())
        png_src = os.path.join(self.dir, "plan.png")
        jpg_src = os.path.join(self.dir, "plan.jpeg")
        webp_src = os.path.join(self.dir, "plan.webp")
        fake_png = os.path.join(self.dir, "fake.png")
        bad_ext = os.path.join(self.dir, "evil.svg")
        link_png = os.path.join(self.dir, "link.png")
        with open(png_src, "wb") as fh:
            fh.write(MINIMAL_PNG)
        with open(jpg_src, "wb") as fh:
            fh.write(MINIMAL_JPG)
        with open(webp_src, "wb") as fh:
            fh.write(MINIMAL_WEBP)
        with open(fake_png, "wb") as fh:
            fh.write(b"<html>not a png</html>")
        with open(bad_ext, "wb") as fh:
            fh.write(MINIMAL_PNG)
        os.symlink(png_src, link_png)

        # 1. Valid PNG background set -> atomic 0600 copy into CONFIG_DIR/floorplan_bg.png
        h.handle({"cmd": "floorplan_bg_set", "path": png_src, "opacity": 0.45, "fit": "cover"})
        bg = h.snapshot()["floorplan"]["background"]
        managed_png = os.path.join(hue.CONFIG_DIR, "floorplan_bg.png")
        self.assertEqual(bg["path"], managed_png)
        self.assertEqual(bg["opacity"], 0.45)
        self.assertEqual(bg["fit"], "cover")
        self.assertTrue(hue._plat.is_private_path(managed_png))
        self.assertEqual(hue.load_floorplan()["background"]["path"], managed_png)

        # 2. Switch to JPEG removes old .png and writes floorplan_bg.jpg
        h.handle({"cmd": "floorplan_bg_set", "source_path": jpg_src})
        managed_jpg = os.path.join(hue.CONFIG_DIR, "floorplan_bg.jpg")
        self.assertFalse(os.path.exists(managed_png))
        self.assertTrue(os.path.exists(managed_jpg))
        self.assertEqual(h.floorplan["background"]["path"], managed_jpg)

        # 3. Switch to WEBP works too
        h.handle({"cmd": "floorplan_bg_set", "path": webp_src})
        managed_webp = os.path.join(hue.CONFIG_DIR, "floorplan_bg.webp")
        self.assertFalse(os.path.exists(managed_jpg))
        self.assertTrue(os.path.exists(managed_webp))

        # 4. floorplan_bg_update clamps opacity to [0.05, 1.0] and validates fit
        h.handle({"cmd": "floorplan_bg_update", "opacity": 0.01, "fit": "contain"})
        self.assertEqual(h.floorplan["background"]["opacity"], 0.05)
        self.assertEqual(h.floorplan["background"]["fit"], "contain")
        h.handle({"cmd": "floorplan_bg_update", "opacity": 5.0, "fit": "cover"})
        self.assertEqual(h.floorplan["background"]["opacity"], 1.0)
        self.assertEqual(h.floorplan["background"]["fit"], "cover")
        # Invalid update ignored
        h.handle({"cmd": "floorplan_bg_update", "opacity": float("nan"), "fit": "contain"})
        h.handle({"cmd": "floorplan_bg_update", "opacity": 0.5, "fit": "fill"})
        self.assertEqual(h.floorplan["background"]["opacity"], 1.0)
        self.assertEqual(h.floorplan["background"]["fit"], "cover")

        # 5. Hostile sources rejected (symlink, bad magic, bad extension, missing file)
        for bad_src in (link_png, fake_png, bad_ext, os.path.join(self.dir, "missing.png")):
            h.handle({"cmd": "floorplan_bg_set", "path": bad_src})
            self.assertEqual(h.floorplan["background"]["path"], managed_webp, bad_src)

        # 6. Hostile background.path smuggled into floorplan.json rejected on load_floorplan()
        fp_path = os.path.join(hue.CONFIG_DIR, "floorplan.json")
        # Path traversal outside CONFIG_DIR
        tampered = json.loads(json.dumps(h.floorplan))
        tampered["background"]["path"] = os.path.join(hue.CONFIG_DIR, "..", "plan.png")
        with open(fp_path, "w") as fh:
            json.dump(tampered, fh)
        self.assertIsNone(hue.load_floorplan())

        # Symlink planted at CONFIG_DIR/floorplan_bg.png rejected by validate_floorplan / load_floorplan
        os.unlink(managed_webp)
        os.symlink(png_src, managed_png)
        tampered["background"]["path"] = managed_png
        with open(fp_path, "w") as fh:
            json.dump(tampered, fh)
        self.assertIsNone(hue.load_floorplan())
        os.unlink(managed_png)

        # 7. floorplan_bg_clear removes managed bg file without touching unrelated files in CONFIG_DIR
        keep_file = os.path.join(hue.CONFIG_DIR, "keep.txt")
        with open(keep_file, "w") as fh:
            fh.write("keep")
        h.handle({"cmd": "floorplan_bg_set", "path": png_src})
        self.assertTrue(os.path.exists(managed_png))
        h.handle({"cmd": "floorplan_bg_clear"})
        self.assertFalse(os.path.exists(managed_png))
        self.assertTrue(os.path.exists(keep_file))
        self.assertEqual(h.floorplan["background"]["path"], "")
        self.assertEqual(hue.load_floorplan()["background"]["path"], "")

        # 8. Direct CLI subcommands (floorplan_bg_set / floorplan_bg_update / floorplan_bg_clear)
        script = os.path.join(HERE, "..", "scripts", "hue-lights.py")
        cli_env = dict(os.environ, XDG_CONFIG_HOME=self.dir)
        r_set = subprocess.run(
            [sys.executable, script, "floorplan_bg_set", png_src, "0.4", "cover"],
            capture_output=True, text=True, env=cli_env, check=True,
        )
        out_set = json.loads(r_set.stdout)
        self.assertEqual(out_set["background"]["path"], managed_png)
        self.assertEqual(out_set["background"]["opacity"], 0.4)
        self.assertEqual(out_set["background"]["fit"], "cover")

        r_upd = subprocess.run(
            [sys.executable, script, "floorplan_bg_update", "0.75", "contain"],
            capture_output=True, text=True, env=cli_env, check=True,
        )
        out_upd = json.loads(r_upd.stdout)
        self.assertEqual(out_upd["background"]["opacity"], 0.75)
        self.assertEqual(out_upd["background"]["fit"], "contain")

        r_clr = subprocess.run(
            [sys.executable, script, "floorplan_bg_clear"],
            capture_output=True, text=True, env=cli_env, check=True,
        )
        out_clr = json.loads(r_clr.stdout)
        self.assertEqual(out_clr["background"]["path"], "")
        self.assertFalse(os.path.exists(managed_png))

        # CLI rejects symlink source with non-zero exit code
        r_bad = subprocess.run(
            [sys.executable, script, "floorplan_bg_set", link_png],
            capture_output=True, text=True, env=cli_env, check=False,
        )
        self.assertNotEqual(r_bad.returncode, 0)

    def test_floorplan_v2_polygons_multifloor_and_planned_lights(self):
        # 1. Polygon L-shape containment excludes notch & computes exact Shoelace area
        l_box = {
            "id": "b-l", "kind": "room", "name": "Hallway", "archetype": "hallway",
            "x": 100.0, "y": 100.0, "w": 400.0, "h": 400.0, "floor_id": "eg",
            "points": [
                {"x": 100.0, "y": 100.0},
                {"x": 260.0, "y": 100.0},
                {"x": 260.0, "y": 320.0},
                {"x": 500.0, "y": 320.0},
                {"x": 500.0, "y": 500.0},
                {"x": 100.0, "y": 500.0},
            ],
        }
        self.assertTrue(hue._point_in_box(150.0, 150.0, l_box))
        self.assertTrue(hue._point_in_box(420.0, 420.0, l_box))
        self.assertFalse(hue._point_in_box(420.0, 150.0, l_box))
        # Area = 160*400 + 240*180 = 64000 + 43200 = 107200
        self.assertAlmostEqual(hue._box_area(l_box), 107200.0, places=1)

        # 2. Multi-floor family_house template & bungalow_l_shape with include_plan=True
        h = self.make_hue()
        h.handle({"cmd": "floorplan_template", "template_id": "family_house", "include_plan": True})
        fp = h.floorplan
        self.assertIn(fp["version"], (1, 2))
        self.assertEqual([f["id"] for f in fp["floors"]], ["eg", "og"])
        self.assertTrue(any(b["floor_id"] == "og" for b in fp["boxes"]))
        self.assertTrue(any(s["kind"] == "stairs" for s in fp["stamps"]))
        self.assertGreater(len(fp["planned_lights"]), 0)

        h.handle({"cmd": "floorplan_template", "template_id": "bungalow_l_shape", "include_plan": True})
        fp2 = h.floorplan
        self.assertTrue(any(len(b.get("points") or []) >= 5 for b in fp2["boxes"]))
        self.assertGreater(len(fp2["planned_lights"]), 0)

        # 3. compute_room_membership_diffs respects floor_id & polygon boundaries
        multi_fp = {
            "version": 2,
            "floors": [{"id": "eg", "name": "EG", "level": 0}, {"id": "og", "name": "OG", "level": 1}],
            "active_floor_id": "eg",
            "boxes": [
                {**l_box, "hue_id": R2},
                {"id": "b-og", "kind": "room", "hue_id": R1, "name": "OG Office",
                 "x": 100.0, "y": 100.0, "w": 400.0, "h": 400.0, "floor_id": "og"},
            ],
            "lamps": {
                # Inside L-shape on EG -> differs from R1 (should move to R2)
                L1: {"x": 150.0, "y": 150.0, "z": 0.0, "icon": "bulb", "floor_id": "eg"},
                # In the notch of L-shape on EG -> outside b-l, no diff!
                L2: {"x": 420.0, "y": 150.0, "z": 0.0, "icon": "bulb", "floor_id": "eg"},
                # On OG inside b-og (R1) while L3 belongs to R2 -> differs to R1
                L3: {"x": 420.0, "y": 150.0, "z": 0.0, "icon": "bulb", "floor_id": "og"},
            },
            "stamps": [], "sensors": {}, "planned_lights": [],
        }
        diffs = {d["light_id"]: d["to_room_id"] for d in hue.compute_room_membership_diffs(multi_fp, h.rooms)}
        self.assertEqual(diffs, {L1: R2, L3: R1})

    def test_review_fixes_c1_c2_b1_c6(self):
        # C1: Saved floorplan with non-Hue lamp survives Hue() startup even if _PROVIDERS_MOD was None
        fp_with_wiz = hue.build_floorplan_template("studio_loft", [], bridge_id="")
        fp_with_wiz["lamps"]["wiz:w1:light"] = {"x": 200.0, "y": 200.0, "z": 0.0, "icon": "bulb", "floor_id": "eg"}
        hue.save_floorplan(fp_with_wiz)
        old_mod = hue._PROVIDERS_MOD
        try:
            hue._PROVIDERS_MOD = None
            loaded = hue.load_floorplan()
            self.assertIsNotNone(loaded)
            self.assertIn("wiz:w1:light", loaded["lamps"])
        finally:
            hue._PROVIDERS_MOD = old_mod

        # C2: validate_local_schedule & validate_rule accept non-Hue resource IDs
        sched = hue.validate_local_schedule({
            "name": "WiZ Morning",
            "target_kind": "light",
            "target_id": "wiz:w1:light",
            "trigger_kind": "time",
            "time": "07:30",
            "days": ["mon", "tue"],
            "action": "on",
            "bri": 80,
        })
        self.assertIsNotNone(sched)
        self.assertEqual(sched["target_id"], "wiz:w1:light")

        rule = hue.validate_rule({
            "name": "Cross-brand",
            "kind": "follow",
            "trigger_kind": "light",
            "trigger_id": L1,
            "trigger_state": "on",
            "targets": [{"kind": "light", "id": "ha:h1:light.desk", "action": "on"}],
        })
        self.assertIsNotNone(rule)
        self.assertEqual(rule["targets"][0]["id"], "ha:h1:light.desk")

        # C2: Rejected rule save surfaces an error instead of failing silently
        h = self.make_hue()
        h.handle({"cmd": "rule_save", "rule": {"name": "Bad", "kind": "follow", "trigger_kind": "light", "trigger_id": "bad", "targets": []}})
        self.assertTrue(h.error)

        # B1: build_floorplan_sync_calls zone membership filters by floor_id
        fp_zone = {
            "version": 2,
            "floors": [{"id": "eg", "name": "EG", "level": 0}, {"id": "og", "name": "OG", "level": 1}],
            "active_floor_id": "eg",
            "boxes": [
                {"id": "z-og", "kind": "zone", "hue_id": Z1, "name": "Upstairs", "archetype": "other",
                 "x": 100.0, "y": 100.0, "w": 300.0, "h": 300.0, "floor_id": "og"},
            ],
            "lamps": {
                # L1 is on EG at (150, 150) — must NOT be pulled into OG zone Z1!
                L1: {"x": 150.0, "y": 150.0, "z": 0.0, "icon": "bulb", "floor_id": "eg"},
                # L3 is on OG at (150, 150) — SHOULD stay in OG zone Z1
                L3: {"x": 150.0, "y": 150.0, "z": 0.0, "icon": "bulb", "floor_id": "og"},
            },
            "stamps": [], "sensors": {}, "planned_lights": [],
        }
        calls = hue.build_floorplan_sync_calls(fp_zone, h.rooms)
        zone_puts = [c for c in calls if c[0] == "PUT" and f"/zone/{Z1}" in c[1]]
        self.assertEqual(len(zone_puts), 1)
        child_rids = [ch["rid"] for ch in zone_puts[0][2]["children"]]
        self.assertEqual(child_rids, [L3])

        # C6: Ask AI catalog includes non-Hue rooms & lights
        ai_spec = importlib.util.spec_from_file_location("hue_ai_test", os.path.join(HERE, "..", "scripts", "hue-ai.py"))
        ai_mod = importlib.util.module_from_spec(ai_spec)
        ai_spec.loader.exec_module(ai_mod)

        class FakeExtraHue:
            config = {}
            def _has_extra_providers(self):
                return True
            def snapshot(self):
                return {
                    "rooms": [{
                        "id": "wiz:w1:room", "kind": "room", "name": "Desk",
                        "lights": [{"id": "wiz:w1:light", "name": "WiZ Bulb", "on": False, "bri": 80}],
                        "scenes": [{"id": "wiz:w1:scene:1", "name": "Ocean"}],
                    }],
                    "themes": [], "sensors": [], "motion_areas": [],
                }

        fake = FakeExtraHue()
        self.assertTrue(ai_mod._is_paired(fake))
        cat = ai_mod._build_catalog(fake)
        self.assertEqual(len(cat["rooms"]), 1)
        self.assertEqual(cat["lights"][0]["id"], "wiz:w1:light")
        self.assertEqual(cat["scenes"][0]["id"], "wiz:w1:scene:1")


if __name__ == "__main__":
    unittest.main()
