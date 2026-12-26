"""Cross-platform tests for scripts/hue_platform.py (Windows DACL/locking/paths + mDNS parser)."""
import importlib.util
import os
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
PLAT_PATH = os.path.join(HERE, "..", "scripts", "hue_platform.py")
spec = importlib.util.spec_from_file_location("hue_platform_test", PLAT_PATH)
plat = importlib.util.module_from_spec(spec)
spec.loader.exec_module(plat)


def _dns_name(dotted):
    parts = [p.encode("ascii") for p in dotted.strip(".").split(".") if p]
    return b"".join(bytes([len(p)]) + p for p in parts) + b"\x00"


class MdnsParserTests(unittest.TestCase):
    def test_parses_ptr_srv_and_a_records(self):
        # Craft a synthetic mDNS response with PTR -> SRV -> A records.
        ptr_name = _dns_name("_hue._tcp.local")
        inst_name = _dns_name("Philips Hue Bridge._hue._tcp.local")
        host_name = _dns_name("hue-bridge.local")

        header = struct.pack(">HHHHHH", 0, 0x8400, 0, 3, 0, 0)
        rr_ptr = ptr_name + struct.pack(">HHIH", 12, 1, 120, len(inst_name)) + inst_name
        srv_rdata = struct.pack(">HHH", 0, 0, 443) + host_name
        rr_srv = inst_name + struct.pack(">HHIH", 33, 1, 120, len(srv_rdata)) + srv_rdata
        rr_a = host_name + struct.pack(">HHIH", 1, 1, 120, 4) + socket.inet_aton("192.168.178.50")

        ptrs, srvs, a_recs = plat.parse_mdns_packet(header + rr_ptr + rr_srv + rr_a)
        self.assertEqual(ptrs, [("Philips Hue Bridge._hue._tcp.local", "_hue._tcp.local")])
        self.assertEqual(srvs["philips hue bridge._hue._tcp.local"], (443, "hue-bridge.local"))
        self.assertEqual(a_recs["hue-bridge.local"], "192.168.178.50")


class WindowsSecurityTests(unittest.TestCase):
    @unittest.skipUnless(os.name == "nt", "Windows-only path and ACL checks")
    def test_fully_qualified_windows_path_rejects_drive_relative(self):
        self.assertTrue(plat._is_fully_qualified_windows_path(r"C:\Users\uwe\AppData\Local"))
        self.assertTrue(plat._is_fully_qualified_windows_path(r"\\server\share"))
        self.assertFalse(plat._is_fully_qualified_windows_path(r"C:relative"))
        self.assertFalse(plat._is_fully_qualified_windows_path(r"\drive_root_relative"))
        self.assertFalse(plat._is_fully_qualified_windows_path("relative/path"))

    @unittest.skipUnless(os.name == "nt", "Windows-only ADS/device/junction/lock checks")
    def test_windows_private_storage_ads_junction_and_lock(self):
        tmp = tempfile.mkdtemp(prefix="hue_plat_")
        try:
            cfg = os.path.join(tmp, "cfg")
            target = os.path.join(cfg, "secret.json")
            plat.atomic_write_private(target, cfg, ".secret.", ".tmp", b'{"ok":true}')
            self.assertTrue(plat.is_private_path(cfg, expect_dir=True))
            self.assertTrue(plat.is_private_path(target))

            data, _ = plat.open_private_read(target, 4096)
            self.assertEqual(data, b'{"ok":true}')

            # Reject ADS and device namespace paths
            with self.assertRaises(PermissionError):
                plat.open_private_read(target + ":stream", 4096)
            with self.assertRaises(PermissionError):
                plat.open_private_read(r"\\.\NUL", 4096)

            # Reject directory junction on managed dir via mklink /J (works without elevation)
            real_dir = os.path.join(tmp, "real_dir")
            os.makedirs(real_dir)
            junc = os.path.join(tmp, "junc_dir")
            subprocess.run(["cmd", "/c", "mklink", "/J", junc, real_dir], check=True, capture_output=True)
            with self.assertRaises(PermissionError):
                plat.ensure_private_dir(junc)

            # Exclusive lock serializes overlapping lock acquisitions (all workers must run cleanly)
            lock_path = os.path.join(cfg, ".test.lock")
            active = [0]
            peak = [0]
            entered = [0]
            errors = []

            def worker():
                try:
                    def critical():
                        entered[0] += 1
                        active[0] += 1
                        peak[0] = max(peak[0], active[0])
                        time.sleep(0.05)
                        active[0] -= 1
                    plat.lock_exclusive_file(lock_path, critical)
                except BaseException as exc:
                    errors.append(exc)

            threads = [threading.Thread(target=worker) for _ in range(3)]
            for t in threads:
                t.start()
            for t in threads:
                t.join(10)
                self.assertFalse(t.is_alive(), "lock worker timed out")
            self.assertEqual(errors, [])
            self.assertEqual(entered[0], 3)
            self.assertEqual(peak[0], 1)

            # Broad inherited ACL on a user-owned file fails closed under check_private_mode=True
            unprotected = os.path.join(tmp, "inherited.json")
            with open(unprotected, "w", encoding="utf-8") as fh:
                fh.write("{}")
            with self.assertRaises(PermissionError):
                plat.open_private_read(unprotected, 4096, repair_mode=False, check_private_mode=True)
        finally:
            shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
