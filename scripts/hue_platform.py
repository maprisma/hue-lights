#!/usr/bin/env python3
"""Cross-platform OS storage, file-locking, subprocess I/O, and LAN discovery helpers
for Maprisma Lights (Linux POSIX + Windows Win32).

Python 3 standard library only (`ctypes` + `msvcrt` on Windows; `fcntl` + `select`
on POSIX). Loaded by sibling scripts relative to `__file__` so `python -I` works.
"""

from contextlib import contextmanager
import ctypes
from ctypes import wintypes
import errno
import ntpath
import os
import queue
import secrets
import shutil
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import threading
import time

IS_WINDOWS = os.name == "nt"

if not IS_WINDOWS:
    import fcntl
    import select
else:
    import msvcrt

CREATE_NO_WINDOW = 0x08000000 if IS_WINDOWS else 0
_SETPRIV = None


def _is_fully_qualified_windows_path(path):
    """True only for drive-rooted (C:\\foo) or UNC (\\\\server\\share) paths, never C:foo or \\foo."""
    if not isinstance(path, str) or not path or "\x00" in path:
        return False
    if path.startswith("\\\\"):
        parts = [p for p in path[2:].replace("/", "\\").split("\\") if p]
        return len(parts) >= 2
    drive, rest = ntpath.splitdrive(path)
    return bool(drive) and bool(rest) and rest[0] in ("\\", "/")


def config_home():
    """Return user config root (absolute XDG_CONFIG_HOME on POSIX; LOCALAPPDATA on Windows)."""
    override = os.environ.get("XDG_CONFIG_HOME", "")
    if IS_WINDOWS:
        if _is_fully_qualified_windows_path(override):
            return os.path.normpath(override)
        local = os.environ.get("LOCALAPPDATA", "")
        if _is_fully_qualified_windows_path(local):
            return os.path.normpath(local)
        return os.path.join(os.path.expanduser("~"), "AppData", "Local")
    return override if os.path.isabs(override) else os.path.join(os.path.expanduser("~"), ".config")


def paths_same_dir(dir_a, dir_b):
    """Canonical directory equality check accounting for Windows case insensitivity."""
    try:
        ra = os.path.realpath(dir_a)
        rb = os.path.realpath(dir_b)
    except OSError:
        return False
    if IS_WINDOWS:
        return os.path.normcase(ra) == os.path.normcase(rb)
    return ra == rb


def is_regular_or_link_file_path(path):
    """True if path looks free of NULs and invalid namespaces."""
    return isinstance(path, str) and bool(path) and "\x00" not in path


# ---------------------------------------------------------------------------
# Windows Win32 handle security helpers (reparse points + owner SID + private DACL)

if IS_WINDOWS:
    _kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    _advapi32 = ctypes.WinDLL("advapi32", use_last_error=True)

    _INVALID_HANDLE_VALUE = wintypes.HANDLE(-1).value
    _GENERIC_READ = 0x80000000
    _GENERIC_WRITE = 0x40000000
    _DELETE = 0x00010000
    _READ_CONTROL = 0x00020000
    _WRITE_DAC = 0x00040000
    _FILE_READ_DATA = 0x0001
    _FILE_WRITE_DATA = 0x0002
    _FILE_LIST_DIRECTORY = 0x0001
    _FILE_APPEND_DATA = 0x0004
    _FILE_READ_ATTRIBUTES = 0x0080

    _FILE_SHARE_READ = 0x00000001
    _FILE_SHARE_WRITE = 0x00000002
    _FILE_SHARE_DELETE = 0x00000004

    _OPEN_EXISTING = 3
    _OPEN_ALWAYS = 4
    _CREATE_NEW = 1

    _FILE_ATTRIBUTE_DIRECTORY = 0x00000010
    _FILE_ATTRIBUTE_REPARSE_POINT = 0x00000400
    _FILE_FLAG_BACKUP_SEMANTICS = 0x02000000
    _FILE_FLAG_OPEN_REPARSE_POINT = 0x00200000
    _FILE_TYPE_DISK = 0x0001

    _OWNER_SECURITY_INFORMATION = 0x00000001
    _DACL_SECURITY_INFORMATION = 0x00000004
    _PROTECTED_DACL_SECURITY_INFORMATION = 0x80000000
    _SE_DACL_PROTECTED = 0x1000
    _SE_FILE_OBJECT = 1
    _ACL_REVISION = 2
    _ACCESS_ALLOWED_ACE_TYPE = 0
    _ACCESS_DENIED_ACE_TYPE = 1
    _OBJECT_INHERIT_ACE = 0x1
    _CONTAINER_INHERIT_ACE = 0x2
    _FileDispositionInfo = 4
    _VOLUME_NAME_DOS = 0x0

    _TOKEN_QUERY = 0x0008
    _TokenUser = 1
    _TokenOwner = 4
    _FILE_ALL_ACCESS = 0x001F01FF

    class _BY_HANDLE_FILE_INFORMATION(ctypes.Structure):
        _fields_ = [
            ("dwFileAttributes", wintypes.DWORD),
            ("ftCreationTime", wintypes.FILETIME),
            ("ftLastAccessTime", wintypes.FILETIME),
            ("ftLastWriteTime", wintypes.FILETIME),
            ("dwVolumeSerialNumber", wintypes.DWORD),
            ("nFileSizeHigh", wintypes.DWORD),
            ("nFileSizeLow", wintypes.DWORD),
            ("nNumberOfLinks", wintypes.DWORD),
            ("nFileIndexHigh", wintypes.DWORD),
            ("nFileIndexLow", wintypes.DWORD),
        ]

    class _ACL_SIZE_INFORMATION(ctypes.Structure):
        _fields_ = [
            ("AceCount", wintypes.DWORD),
            ("AclBytesInUse", wintypes.DWORD),
            ("AclBytesFree", wintypes.DWORD),
        ]

    class _ACE_HEADER(ctypes.Structure):
        _fields_ = [
            ("AceType", ctypes.c_ubyte),
            ("AceFlags", ctypes.c_ubyte),
            ("AceSize", wintypes.WORD),
        ]

    class _ACCESS_ALLOWED_ACE(ctypes.Structure):
        _fields_ = [
            ("Header", _ACE_HEADER),
            ("Mask", wintypes.DWORD),
            ("SidStart", wintypes.DWORD),
        ]

    class _SID_AND_ATTRIBUTES(ctypes.Structure):
        _fields_ = [
            ("Sid", ctypes.c_void_p),
            ("Attributes", wintypes.DWORD),
        ]

    class _TOKEN_USER(ctypes.Structure):
        _fields_ = [("User", _SID_AND_ATTRIBUTES)]

    _kernel32.CreateFileW.argtypes = [
        wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p,
        wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE,
    ]
    _kernel32.CreateFileW.restype = wintypes.HANDLE
    _kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    _kernel32.CloseHandle.restype = wintypes.BOOL
    _kernel32.GetFileType.argtypes = [wintypes.HANDLE]
    _kernel32.GetFileType.restype = wintypes.DWORD
    _kernel32.GetFileInformationByHandle.argtypes = [wintypes.HANDLE, ctypes.POINTER(_BY_HANDLE_FILE_INFORMATION)]
    _kernel32.GetFileInformationByHandle.restype = wintypes.BOOL
    _kernel32.GetFinalPathNameByHandleW.argtypes = [
        wintypes.HANDLE, wintypes.LPWSTR, wintypes.DWORD, wintypes.DWORD,
    ]
    _kernel32.GetFinalPathNameByHandleW.restype = wintypes.DWORD
    class _FILE_DISPOSITION_INFO(ctypes.Structure):
        _fields_ = [("DeleteFile", wintypes.BOOLEAN)]
    _kernel32.SetFileInformationByHandle.argtypes = [
        wintypes.HANDLE, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD,
    ]
    _kernel32.SetFileInformationByHandle.restype = wintypes.BOOL
    _kernel32.ReadFile.argtypes = [
        wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD,
        ctypes.POINTER(wintypes.DWORD), ctypes.c_void_p,
    ]
    _kernel32.ReadFile.restype = wintypes.BOOL
    _kernel32.WriteFile.argtypes = [
        wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD,
        ctypes.POINTER(wintypes.DWORD), ctypes.c_void_p,
    ]
    _kernel32.WriteFile.restype = wintypes.BOOL
    _kernel32.FlushFileBuffers.argtypes = [wintypes.HANDLE]
    _kernel32.FlushFileBuffers.restype = wintypes.BOOL
    _kernel32.GetCurrentProcess.argtypes = []
    _kernel32.GetCurrentProcess.restype = wintypes.HANDLE
    _kernel32.LocalFree.argtypes = [ctypes.c_void_p]
    _kernel32.LocalFree.restype = ctypes.c_void_p

    _advapi32.OpenProcessToken.argtypes = [wintypes.HANDLE, wintypes.DWORD, ctypes.POINTER(wintypes.HANDLE)]
    _advapi32.OpenProcessToken.restype = wintypes.BOOL
    _advapi32.GetTokenInformation.argtypes = [
        wintypes.HANDLE, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD),
    ]
    _advapi32.GetTokenInformation.restype = wintypes.BOOL
    _advapi32.GetLengthSid.argtypes = [ctypes.c_void_p]
    _advapi32.GetLengthSid.restype = wintypes.DWORD
    _advapi32.CopySid.argtypes = [wintypes.DWORD, ctypes.c_void_p, ctypes.c_void_p]
    _advapi32.CopySid.restype = wintypes.BOOL
    _advapi32.EqualSid.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    _advapi32.EqualSid.restype = wintypes.BOOL
    _advapi32.ConvertStringSidToSidW.argtypes = [wintypes.LPCWSTR, ctypes.POINTER(ctypes.c_void_p)]
    _advapi32.ConvertStringSidToSidW.restype = wintypes.BOOL
    _advapi32.GetSecurityInfo.argtypes = [
        wintypes.HANDLE, wintypes.DWORD, wintypes.DWORD,
        ctypes.POINTER(ctypes.c_void_p), ctypes.POINTER(ctypes.c_void_p),
        ctypes.POINTER(ctypes.c_void_p), ctypes.POINTER(ctypes.c_void_p),
        ctypes.POINTER(ctypes.c_void_p),
    ]
    _advapi32.GetSecurityInfo.restype = wintypes.DWORD
    _advapi32.SetSecurityInfo.argtypes = [
        wintypes.HANDLE, wintypes.DWORD, wintypes.DWORD,
        ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p,
    ]
    _advapi32.SetSecurityInfo.restype = wintypes.DWORD
    _advapi32.GetAclInformation.argtypes = [ctypes.c_void_p, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD]
    _advapi32.GetAclInformation.restype = wintypes.BOOL
    _advapi32.GetAce.argtypes = [ctypes.c_void_p, wintypes.DWORD, ctypes.POINTER(ctypes.c_void_p)]
    _advapi32.GetAce.restype = wintypes.BOOL
    _advapi32.InitializeAcl.argtypes = [ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD]
    _advapi32.InitializeAcl.restype = wintypes.BOOL
    _advapi32.AddAccessAllowedAceEx.argtypes = [
        ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p,
    ]
    _advapi32.AddAccessAllowedAceEx.restype = wintypes.BOOL
    _advapi32.GetSecurityDescriptorControl.argtypes = [
        ctypes.c_void_p, ctypes.POINTER(wintypes.WORD), ctypes.POINTER(wintypes.DWORD),
    ]
    _advapi32.GetSecurityDescriptorControl.restype = wintypes.BOOL

    def _win_raise_errno(err=None):
        code = ctypes.get_last_error() if err is None else err
        if code in (2, 3):
            raise FileNotFoundError(errno.ENOENT, os.strerror(errno.ENOENT))
        if code == 5:
            raise PermissionError(errno.EACCES, os.strerror(errno.EACCES))
        if code == 80:
            raise FileExistsError(errno.EEXIST, os.strerror(errno.EEXIST))
        raise OSError(0, ctypes.FormatError(code) if code else "Win32 file error", None, code)

    def _reject_unsafe_win_name(path):
        if not isinstance(path, str) or not path or "\x00" in path:
            raise ValueError("invalid Windows path")
        if path.startswith("\\\\.\\"):
            raise PermissionError("device namespace path rejected")
        if not _is_fully_qualified_windows_path(path):
            raise ValueError("relative or drive-relative Windows path rejected")
        _, tail = ntpath.splitdrive(path)
        if ":" in tail:
            raise PermissionError("alternate data stream path rejected")

    _CACHED_ALLOWED_SIDS = None
    _CACHED_OWNER_SIDS = None

    def _copy_sid(psid):
        slen = _advapi32.GetLengthSid(psid)
        out = (ctypes.c_ubyte * slen)()
        if not _advapi32.CopySid(slen, out, psid):
            _win_raise_errno()
        return bytes(out)

    def _token_owner_and_user_sid_bytes():
        tok = wintypes.HANDLE()
        if not _advapi32.OpenProcessToken(_kernel32.GetCurrentProcess(), _TOKEN_QUERY, ctypes.byref(tok)):
            _win_raise_errno()
        try:
            def _read_tok_sid(cls_id):
                needed = wintypes.DWORD(0)
                _advapi32.GetTokenInformation(tok, cls_id, None, 0, ctypes.byref(needed))
                if needed.value == 0:
                    return None
                buf = (ctypes.c_ubyte * needed.value)()
                if not _advapi32.GetTokenInformation(tok, cls_id, buf, needed.value, ctypes.byref(needed)):
                    return None
                psid = ctypes.cast(buf, ctypes.POINTER(ctypes.c_void_p)).contents.value
                return _copy_sid(ctypes.c_void_p(psid)) if psid else None
            user_b = _read_tok_sid(_TokenUser)
            if not user_b:
                _win_raise_errno()
            owner_b = _read_tok_sid(_TokenOwner)
            out = [user_b]
            if owner_b and owner_b != user_b:
                out.append(owner_b)
            return out
        finally:
            _kernel32.CloseHandle(tok)

    def _well_known_sid_bytes(sddl):
        psid = ctypes.c_void_p()
        if not _advapi32.ConvertStringSidToSidW(sddl, ctypes.byref(psid)):
            _win_raise_errno()
        try:
            return _copy_sid(psid)
        finally:
            _kernel32.LocalFree(psid)

    def _owner_sid_buffers():
        global _CACHED_OWNER_SIDS
        if _CACHED_OWNER_SIDS is None:
            _CACHED_OWNER_SIDS = tuple(
                ctypes.create_string_buffer(b, len(b)) for b in _token_owner_and_user_sid_bytes()
            )
        return _CACHED_OWNER_SIDS

    def _allowed_sid_buffers():
        global _CACHED_ALLOWED_SIDS
        if _CACHED_ALLOWED_SIDS is None:
            owners = _token_owner_and_user_sid_bytes()
            sys_b = _well_known_sid_bytes("S-1-5-18")      # NT AUTHORITY\SYSTEM
            adm_b = _well_known_sid_bytes("S-1-5-32-544")    # BUILTIN\Administrators
            seen = set(owners)
            all_b = list(owners)
            for extra in (sys_b, adm_b):
                if extra not in seen:
                    seen.add(extra)
                    all_b.append(extra)
            _CACHED_ALLOWED_SIDS = tuple(ctypes.create_string_buffer(b, len(b)) for b in all_b)
        return _CACHED_ALLOWED_SIDS

    def _is_owned_by_current_user(owner_sid):
        return bool(owner_sid) and any(_advapi32.EqualSid(owner_sid, s) for s in _owner_sid_buffers())

    def _build_private_acl(is_dir):
        sids = _allowed_sid_buffers()
        flags = (_OBJECT_INHERIT_ACE | _CONTAINER_INHERIT_ACE) if is_dir else 0
        acl_size = 8 + sum(8 + ctypes.sizeof(s) for s in sids)
        acl_buf = (ctypes.c_ubyte * acl_size)()
        if not _advapi32.InitializeAcl(acl_buf, acl_size, _ACL_REVISION):
            _win_raise_errno()
        for sbuf in sids:
            if not _advapi32.AddAccessAllowedAceEx(acl_buf, _ACL_REVISION, flags, _FILE_ALL_ACCESS, sbuf):
                _win_raise_errno()
        return acl_buf

    def _dacl_is_private(dacl_ptr, sd_ptr=None):
        if sd_ptr:
            ctrl = wintypes.WORD(0)
            rev = wintypes.DWORD(0)
            if not _advapi32.GetSecurityDescriptorControl(sd_ptr, ctypes.byref(ctrl), ctypes.byref(rev)):
                return False
            if (ctrl.value & _SE_DACL_PROTECTED) == 0:
                return False
        if not dacl_ptr:
            return False  # NULL DACL = Everyone Full Control -> unsafe!
        size_info = _ACL_SIZE_INFORMATION()
        if not _advapi32.GetAclInformation(dacl_ptr, ctypes.byref(size_info), ctypes.sizeof(size_info), 2):
            return False
        if size_info.AceCount == 0:
            return False
        allowed = _allowed_sid_buffers()
        for idx in range(size_info.AceCount):
            pace = ctypes.c_void_p()
            if not _advapi32.GetAce(dacl_ptr, idx, ctypes.byref(pace)):
                return False
            hdr = ctypes.cast(pace, ctypes.POINTER(_ACE_HEADER)).contents
            if hdr.AceType == _ACCESS_DENIED_ACE_TYPE:
                continue
            if hdr.AceType != _ACCESS_ALLOWED_ACE_TYPE:
                # Reject conditional/callback/object allow ACEs conservatively.
                return False
            sid_ptr = ctypes.c_void_p(pace.value + _ACCESS_ALLOWED_ACE.SidStart.offset)
            if not any(_advapi32.EqualSid(sid_ptr, a) for a in allowed):
                return False
        return True

    def _norm_win_path_str(p):
        if p.startswith("\\\\?\\UNC\\") or p.startswith("\\\\?\\unc\\"):
            p = "\\\\" + p[8:]
        elif p.startswith("\\\\?\\"):
            p = p[4:]
        return os.path.normcase(p)

    def _win_final_path(handle):
        buf = ctypes.create_unicode_buffer(1024)
        n = _kernel32.GetFinalPathNameByHandleW(handle, buf, len(buf), _VOLUME_NAME_DOS)
        if n == 0 or n >= len(buf):
            return None
        return _norm_win_path_str(buf.value)

    def _verify_parent_dir_handle(path):
        parent = os.path.dirname(os.path.normpath(path))
        if not parent:
            return None
        ph = _win_open_handle(
            parent,
            _FILE_LIST_DIRECTORY | _FILE_READ_ATTRIBUTES | _READ_CONTROL,
            _OPEN_EXISTING,
            _FILE_FLAG_BACKUP_SEMANTICS | _FILE_FLAG_OPEN_REPARSE_POINT,
        )
        try:
            pinfo = _BY_HANDLE_FILE_INFORMATION()
            if not _kernel32.GetFileInformationByHandle(ph, ctypes.byref(pinfo)):
                _win_raise_errno()
            if pinfo.dwFileAttributes & _FILE_ATTRIBUTE_REPARSE_POINT:
                raise PermissionError("parent directory is a reparse point")
            if not (pinfo.dwFileAttributes & _FILE_ATTRIBUTE_DIRECTORY):
                raise PermissionError("parent is not a directory")
            owner = ctypes.c_void_p()
            sd = ctypes.c_void_p()
            rc = _advapi32.GetSecurityInfo(
                ph, _SE_FILE_OBJECT, _OWNER_SECURITY_INFORMATION,
                ctypes.byref(owner), None, None, None, ctypes.byref(sd),
            )
            if rc != 0:
                _win_raise_errno(rc)
            try:
                if not _is_owned_by_current_user(owner):
                    raise PermissionError("parent directory owner mismatch")
            finally:
                _kernel32.LocalFree(sd)
            return ph
        except BaseException:
            _kernel32.CloseHandle(ph)
            raise

    def _inspect_handle_security(handle, expect_dir=False, require_private_dacl=True, allow_repair=False):
        if _kernel32.GetFileType(handle) != _FILE_TYPE_DISK:
            raise PermissionError("non-disk file handle rejected")
        info = _BY_HANDLE_FILE_INFORMATION()
        if not _kernel32.GetFileInformationByHandle(handle, ctypes.byref(info)):
            _win_raise_errno()
        if info.dwFileAttributes & _FILE_ATTRIBUTE_REPARSE_POINT:
            raise PermissionError("reparse point rejected")
        is_dir = bool(info.dwFileAttributes & _FILE_ATTRIBUTE_DIRECTORY)
        if expect_dir != is_dir:
            raise PermissionError("unexpected directory/file type")

        owner = ctypes.c_void_p()
        dacl = ctypes.c_void_p()
        sd = ctypes.c_void_p()
        rc = _advapi32.GetSecurityInfo(
            handle, _SE_FILE_OBJECT, _OWNER_SECURITY_INFORMATION | _DACL_SECURITY_INFORMATION,
            ctypes.byref(owner), None, ctypes.byref(dacl), None, ctypes.byref(sd),
        )
        if rc != 0:
            _win_raise_errno(rc)
        try:
            if not _is_owned_by_current_user(owner):
                raise PermissionError("file/directory owner does not match current user")
            repaired = False
            if (require_private_dacl or allow_repair) and not _dacl_is_private(dacl, sd):
                if not allow_repair:
                    raise PermissionError("permissions are too open")
                new_acl = _build_private_acl(expect_dir)
                rc2 = _advapi32.SetSecurityInfo(
                    handle, _SE_FILE_OBJECT, _DACL_SECURITY_INFORMATION | _PROTECTED_DACL_SECURITY_INFORMATION,
                    None, None, new_acl, None,
                )
                if rc2 != 0:
                    _win_raise_errno(rc2)
                repaired = True
        finally:
            _kernel32.LocalFree(sd)
        size = (info.nFileSizeHigh << 32) | info.nFileSizeLow
        return size, repaired

    def _apply_private_dacl(handle, is_dir=False):
        new_acl = _build_private_acl(is_dir)
        rc = _advapi32.SetSecurityInfo(
            handle, _SE_FILE_OBJECT, _DACL_SECURITY_INFORMATION | _PROTECTED_DACL_SECURITY_INFORMATION,
            None, None, new_acl, None,
        )
        if rc != 0:
            _win_raise_errno(rc)

    def _win_open_handle(path, access, disposition, flags, share=_FILE_SHARE_READ | _FILE_SHARE_WRITE | _FILE_SHARE_DELETE):
        h = _kernel32.CreateFileW(path, access, share, None, disposition, flags, None)
        if h == _INVALID_HANDLE_VALUE:
            _win_raise_errno()
        return h

    def _win_read_handle_bytes(handle, max_bytes):
        chunks = []
        total = 0
        buf = (ctypes.c_ubyte * 65536)()
        read_n = wintypes.DWORD(0)
        while total <= max_bytes:
            to_read = min(65536, max_bytes + 1 - total)
            if not _kernel32.ReadFile(handle, buf, to_read, ctypes.byref(read_n), None):
                _win_raise_errno()
            if read_n.value == 0:
                break
            chunks.append(bytes(buf[: read_n.value]))
            total += read_n.value
        if total > max_bytes:
            raise ValueError("file exceeds maximum size")
        return b"".join(chunks)


# ---------------------------------------------------------------------------
# Public cross-platform private file APIs

def ensure_private_dir(path):
    """Create/verify a private directory owned by the current user (0700 on POSIX; protected DACL on Windows)."""
    if not IS_WINDOWS:
        os.makedirs(path, mode=0o700, exist_ok=True)
        info = os.lstat(path)
        if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid():
            raise OSError("config directory is not a private directory owned by this user")
        if info.st_mode & 0o077:
            os.chmod(path, 0o700)
        return path

    _reject_unsafe_win_name(path)
    norm = os.path.normpath(path)
    os.makedirs(norm, exist_ok=True)
    h = _win_open_handle(
        norm,
        _FILE_LIST_DIRECTORY | _FILE_READ_ATTRIBUTES | _READ_CONTROL | _WRITE_DAC,
        _OPEN_EXISTING,
        _FILE_FLAG_BACKUP_SEMANTICS | _FILE_FLAG_OPEN_REPARSE_POINT,
    )
    try:
        _inspect_handle_security(h, expect_dir=True, allow_repair=True)
    finally:
        _kernel32.CloseHandle(h)
    return norm


def verify_private_regular_file(path, max_bytes):
    """Return True iff `path` is a real non-symlink regular file owned by current user and <= max_bytes."""
    if not isinstance(path, str) or not path or "\x00" in path:
        return False
    if not IS_WINDOWS:
        try:
            fd = os.open(path, os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0))
        except OSError:
            return False
        try:
            info = os.fstat(fd)
            return stat.S_ISREG(info.st_mode) and info.st_uid == os.getuid() and 0 < info.st_size <= max_bytes
        except OSError:
            return False
        finally:
            os.close(fd)
    try:
        _reject_unsafe_win_name(path)
        h = _win_open_handle(
            path,
            _READ_CONTROL | _FILE_READ_ATTRIBUTES,
            _OPEN_EXISTING,
            _FILE_FLAG_OPEN_REPARSE_POINT,
        )
    except (ValueError, OSError):
        return False
    try:
        size, _ = _inspect_handle_security(h, expect_dir=False, require_private_dacl=False, allow_repair=False)
        return 0 < size <= max_bytes
    except OSError:
        return False
    finally:
        _kernel32.CloseHandle(h)


def is_private_path(path, expect_dir=False):
    """Return True iff `path` has private user permissions (0700/0600 on POSIX; protected DACL on Windows)."""
    if not IS_WINDOWS:
        expected = 0o700 if expect_dir else 0o600
        try:
            st = os.lstat(path)
            return (st.st_mode & 0o777) == expected and st.st_uid == os.getuid()
        except OSError:
            return False
    try:
        _reject_unsafe_win_name(path)
        flags = _FILE_FLAG_OPEN_REPARSE_POINT | (_FILE_FLAG_BACKUP_SEMANTICS if expect_dir else 0)
        h = _win_open_handle(path, _READ_CONTROL | _FILE_READ_ATTRIBUTES, _OPEN_EXISTING, flags)
    except (ValueError, OSError):
        return False
    try:
        _inspect_handle_security(h, expect_dir=expect_dir, require_private_dacl=True, allow_repair=False)
        return True
    except OSError:
        return False
    finally:
        _kernel32.CloseHandle(h)


def open_private_read(path, max_bytes, repair_mode=False, check_private_mode=False):
    """Read a regular non-symlink file owned by the current user. Returns (bytes, repaired)."""
    if not IS_WINDOWS:
        flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
        fd = os.open(path, flags)
        try:
            info = os.fstat(fd)
            if not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid() or info.st_size > max_bytes:
                raise PermissionError("file is not a valid private file")
            repaired = False
            if (check_private_mode or repair_mode) and (info.st_mode & 0o077) != 0:
                if not repair_mode:
                    raise PermissionError("file permissions are too open")
                os.fchmod(fd, 0o600)
                repaired = True
            chunks = []
            total = 0
            while total <= max_bytes:
                chunk = os.read(fd, min(65536, max_bytes + 1 - total))
                if not chunk:
                    break
                chunks.append(chunk)
                total += len(chunk)
            if total > max_bytes:
                raise ValueError("file exceeds maximum size")
            return b"".join(chunks), repaired
        finally:
            os.close(fd)

    _reject_unsafe_win_name(path)
    ph = _verify_parent_dir_handle(path)
    try:
        access = _FILE_READ_DATA | _FILE_READ_ATTRIBUTES | _READ_CONTROL | (_WRITE_DAC if repair_mode else 0)
        h = _win_open_handle(path, access, _OPEN_EXISTING, _FILE_FLAG_OPEN_REPARSE_POINT)
        try:
            if ph is not None:
                p_real = _win_final_path(ph)
                h_real = _win_final_path(h)
                if not p_real or not h_real or os.path.dirname(h_real) != p_real:
                    raise PermissionError("leaf path escaped verified parent directory")
            size, repaired = _inspect_handle_security(
                h, expect_dir=False, require_private_dacl=check_private_mode, allow_repair=repair_mode
            )
            if size > max_bytes:
                raise ValueError("file exceeds maximum size")
            data = _win_read_handle_bytes(h, max_bytes)
            return data, repaired
        finally:
            _kernel32.CloseHandle(h)
    finally:
        if ph is not None:
            _kernel32.CloseHandle(ph)


def atomic_write_private(path, directory, prefix, suffix, payload):
    """Atomically write `payload` bytes via a unique temp file with private permissions."""
    directory = ensure_private_dir(directory)
    if not IS_WINDOWS:
        fd, tmp = tempfile.mkstemp(dir=directory, prefix=prefix, suffix=suffix)
        try:
            os.fchmod(fd, 0o600)
            with os.fdopen(fd, "wb") as fh:
                fh.write(payload)
                fh.flush()
                os.fsync(fh.fileno())
            os.replace(tmp, path)
        except BaseException:
            try:
                os.unlink(tmp)
            except OSError:
                pass
            raise
        return

    _reject_unsafe_win_name(path)
    norm_dir = ensure_private_dir(directory)
    ph = _verify_parent_dir_handle(path)
    tmp = os.path.join(norm_dir, f"{prefix}{os.getpid()}.{secrets.token_hex(6)}{suffix}")
    h = _win_open_handle(
        tmp,
        _FILE_WRITE_DATA | _FILE_READ_ATTRIBUTES | _READ_CONTROL | _WRITE_DAC,
        _CREATE_NEW,
        _FILE_FLAG_OPEN_REPARSE_POINT,
    )
    try:
        _apply_private_dacl(h, is_dir=False)
        if ph is not None:
            p_real = _win_final_path(ph)
            h_real = _win_final_path(h)
            if not p_real or not h_real or os.path.dirname(h_real) != p_real:
                raise PermissionError("temp file created outside verified directory")
        view = memoryview(payload)
        written = wintypes.DWORD(0)
        offset = 0
        while offset < len(view):
            chunk = bytes(view[offset : offset + 65536])
            if not _kernel32.WriteFile(h, chunk, len(chunk), ctypes.byref(written), None):
                _win_raise_errno()
            offset += written.value
        _kernel32.FlushFileBuffers(h)
        _kernel32.CloseHandle(h)
        h = None
        if ph is not None:
            # Verify parent directory was not replaced before atomic rename.
            p_cur = _win_final_path(ph)
            if not p_cur or _norm_win_path_str(os.path.realpath(norm_dir)) != p_cur:
                raise PermissionError("parent directory changed before replace")
        os.replace(tmp, path)
    except BaseException:
        if h is not None:
            _kernel32.CloseHandle(h)
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise
    finally:
        if ph is not None:
            _kernel32.CloseHandle(ph)


def remove_private_file(path):
    """Delete a regular or symlink entry owned by the current user. True when nothing remains at `path`."""
    if not IS_WINDOWS:
        try:
            info = os.lstat(path)
        except FileNotFoundError:
            return True
        except OSError:
            return False
        if not ((stat.S_ISREG(info.st_mode) or stat.S_ISLNK(info.st_mode)) and info.st_uid == os.getuid()):
            return False
        try:
            os.unlink(path)
        except FileNotFoundError:
            return True
        except OSError:
            return False
        return True

    try:
        _reject_unsafe_win_name(path)
    except (ValueError, OSError):
        return False
    try:
        ph = _verify_parent_dir_handle(path)
    except FileNotFoundError:
        return True
    except (ValueError, OSError):
        return False
    try:
        try:
            h = _win_open_handle(
                path,
                _READ_CONTROL | _FILE_READ_ATTRIBUTES | _DELETE,
                _OPEN_EXISTING,
                _FILE_FLAG_OPEN_REPARSE_POINT,
            )
        except FileNotFoundError:
            return True
        except OSError:
            return False
        try:
            if _kernel32.GetFileType(h) != _FILE_TYPE_DISK:
                return False
            info = _BY_HANDLE_FILE_INFORMATION()
            if not _kernel32.GetFileInformationByHandle(h, ctypes.byref(info)):
                return False
            if info.dwFileAttributes & _FILE_ATTRIBUTE_DIRECTORY:
                return False
            if ph is not None and not (info.dwFileAttributes & _FILE_ATTRIBUTE_REPARSE_POINT):
                p_real = _win_final_path(ph)
                h_real = _win_final_path(h)
                if not p_real or not h_real or os.path.dirname(h_real) != p_real:
                    return False
            owner = ctypes.c_void_p()
            sd = ctypes.c_void_p()
            rc = _advapi32.GetSecurityInfo(
                h, _SE_FILE_OBJECT, _OWNER_SECURITY_INFORMATION,
                ctypes.byref(owner), None, None, None, ctypes.byref(sd),
            )
            if rc != 0:
                return False
            try:
                if not _is_owned_by_current_user(owner):
                    return False
            finally:
                _kernel32.LocalFree(sd)
            # Mark exact verified handle for deletion on close (cannot be redirected).
            disp = _FILE_DISPOSITION_INFO(1)
            ok = _kernel32.SetFileInformationByHandle(
                h, _FileDispositionInfo, ctypes.byref(disp), ctypes.sizeof(disp)
            )
            return bool(ok)
        finally:
            _kernel32.CloseHandle(h)
    finally:
        if ph is not None:
            _kernel32.CloseHandle(ph)


def lock_exclusive_file(lock_path, fn):
    """Run `fn()` while holding an exclusive OS file lock on a verified private lock file."""
    if not IS_WINDOWS:
        fd = os.open(lock_path, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
        try:
            info = os.fstat(fd)
            if not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid():
                raise OSError("unsafe local schedules lock file")
            fcntl.flock(fd, fcntl.LOCK_EX)
            return fn()
        finally:
            try:
                fcntl.flock(fd, fcntl.LOCK_UN)
            except OSError:
                pass
            os.close(fd)

    _reject_unsafe_win_name(lock_path)
    h = _win_open_handle(
        lock_path,
        _FILE_READ_DATA | _FILE_WRITE_DATA | _FILE_READ_ATTRIBUTES | _READ_CONTROL | _WRITE_DAC,
        _OPEN_ALWAYS,
        _FILE_FLAG_OPEN_REPARSE_POINT,
    )
    try:
        _inspect_handle_security(h, expect_dir=False, allow_repair=True)
    except BaseException:
        _kernel32.CloseHandle(h)
        raise

    fd = msvcrt.open_osfhandle(h, os.O_RDWR)
    locked = False
    try:
        deadline = time.monotonic() + 5.0
        while True:
            try:
                os.lseek(fd, 0, os.SEEK_SET)
                msvcrt.locking(fd, msvcrt.LK_NBLCK, 1)
                locked = True
                break
            except OSError as exc:
                if exc.errno not in (errno.EACCES, errno.EDEADLK, 13, 36):
                    raise
                if time.monotonic() >= deadline:
                    raise TimeoutError("timed out acquiring local schedules lock")
                time.sleep(0.015)
        return fn()
    finally:
        if locked:
            try:
                os.lseek(fd, 0, os.SEEK_SET)
                msvcrt.locking(fd, msvcrt.LK_UNLCK, 1)
            except OSError:
                pass
        os.close(fd)


def read_source_file_bytes(path, max_bytes):
    """Read a user-selected source file up to `max_bytes` without following symlinks/reparse points."""
    if not isinstance(path, str) or not path or "\x00" in path:
        raise ValueError("invalid path")
    if not IS_WINDOWS:
        if os.path.islink(path):
            raise ValueError("symlinks are not allowed")
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        try:
            info = os.fstat(fd)
            if not stat.S_ISREG(info.st_mode):
                raise ValueError("source is not a regular file")
            if info.st_size <= 0 or info.st_size > max_bytes:
                raise ValueError("source exceeds size limit")
            chunks = []
            total = 0
            while total <= max_bytes:
                chunk = os.read(fd, min(65536, max_bytes + 1 - total))
                if not chunk:
                    break
                chunks.append(chunk)
                total += len(chunk)
            if total <= 0 or total > max_bytes:
                raise ValueError("source exceeds size limit")
            return b"".join(chunks)
        finally:
            os.close(fd)

    _reject_unsafe_win_name(path)
    h = _win_open_handle(path, _FILE_READ_DATA | _FILE_READ_ATTRIBUTES, _OPEN_EXISTING, _FILE_FLAG_OPEN_REPARSE_POINT)
    try:
        if _kernel32.GetFileType(h) != _FILE_TYPE_DISK:
            raise ValueError("source is not a regular file")
        info = _BY_HANDLE_FILE_INFORMATION()
        if not _kernel32.GetFileInformationByHandle(h, ctypes.byref(info)):
            _win_raise_errno()
        if info.dwFileAttributes & (_FILE_ATTRIBUTE_REPARSE_POINT | _FILE_ATTRIBUTE_DIRECTORY):
            raise ValueError("symlinks or directories are not allowed")
        size = (info.nFileSizeHigh << 32) | info.nFileSizeLow
        if size <= 0 or size > max_bytes:
            raise ValueError("source exceeds size limit")
        return _win_read_handle_bytes(h, max_bytes)
    finally:
        _kernel32.CloseHandle(h)


# ---------------------------------------------------------------------------
# Subprocess execution, bounded reads, and pipe streaming

def parent_death_prefix(which_fn=None):
    """On Linux, prepend `setpriv --pdeathsig KILL --` if available; empty on Windows."""
    if IS_WINDOWS:
        return []
    global _SETPRIV
    if which_fn is not None:
        p = which_fn("setpriv") or ""
        return [p, "--pdeathsig", "KILL", "--"] if p else []
    if _SETPRIV is None:
        _SETPRIV = shutil.which("setpriv") or ""
    return [_SETPRIV, "--pdeathsig", "KILL", "--"] if _SETPRIV else []


def popen_hidden_kwargs():
    """Return extra Popen keyword arguments to hide console windows on Windows."""
    if IS_WINDOWS:
        return {"creationflags": CREATE_NO_WINDOW}
    return {}


def run_bounded(argv, timeout=6.0, max_bytes=262144, children_set=None, children_lock=None,
                popen_fn=None, which_fn=None, prefix=None):
    """Run fixed `argv` (no shell) and collect up to `max_bytes` of stdout before `timeout`."""
    eff_prefix = parent_death_prefix(which_fn=which_fn) if prefix is None else list(prefix)
    spawn = popen_fn or subprocess.Popen
    kw = {"stdin": subprocess.DEVNULL, "stdout": subprocess.PIPE, "stderr": subprocess.DEVNULL}
    kw.update(popen_hidden_kwargs())
    try:
        if children_lock and children_set is not None:
            with children_lock:
                proc = spawn(eff_prefix + list(argv), **kw)
                children_set.add(proc)
        else:
            proc = spawn(eff_prefix + list(argv), **kw)
    except OSError:
        return ""

    chunks, size = [], 0
    deadline = time.monotonic() + timeout
    if not IS_WINDOWS:
        fd = proc.stdout.fileno()
        try:
            while size < max_bytes:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    break
                ready, _, _ = select.select([fd], [], [], remaining)
                if not ready:
                    break
                chunk = os.read(fd, min(65536, max_bytes - size))
                if not chunk:
                    break
                chunks.append(chunk)
                size += len(chunk)
        except OSError:
            pass
    else:
        fd = proc.stdout.fileno()
        q = queue.Queue()
        def _reader():
            try:
                while True:
                    chunk = os.read(fd, 8192)
                    if not chunk:
                        break
                    q.put(chunk)
            except OSError:
                pass
            finally:
                q.put(None)
        t = threading.Thread(target=_reader, daemon=True)
        t.start()
        try:
            while size < max_bytes:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    break
                try:
                    item = q.get(timeout=remaining)
                except queue.Empty:
                    break
                if item is None:
                    break
                take = item[: max_bytes - size]
                chunks.append(take)
                size += len(take)
        finally:
            # Kill child first so the write pipe closes and `_reader` exits without blocking in close().
            if proc.poll() is None:
                try:
                    proc.kill()
                except OSError:
                    pass
            try:
                proc.wait(timeout=0.5)
            except (OSError, subprocess.SubprocessError):
                pass
            t.join(timeout=0.4)
            try:
                proc.stdout.close()
            except OSError:
                pass

    try:
        if not IS_WINDOWS:
            proc.stdout.close()
    except OSError:
        pass
    try:
        if proc.poll() is None:
            proc.kill()
        proc.wait(timeout=0.5)
    except (OSError, subprocess.SubprocessError):
        pass
    if children_lock and children_set is not None:
        with children_lock:
            children_set.discard(proc)
    return b"".join(chunks).decode("utf-8", "replace")


class PipeChunkReader:
    """Cross-platform non-blocking chunk reader for long-lived audio/child stdout streams."""

    def __init__(self, stream):
        self._stream = stream
        self._fd = stream.fileno()
        self._closed = False
        if IS_WINDOWS:
            self._q = queue.Queue(maxsize=64)
            self._t = threading.Thread(target=self._win_loop, daemon=True)
            self._t.start()

    def _win_loop(self):
        try:
            while not self._closed:
                data = os.read(self._fd, 4096)
                if not data:
                    self._q.put(b"")
                    return
                try:
                    self._q.put(data, timeout=0.5)
                except queue.Full:
                    # Drop oldest PCM chunk under consumer lag to keep live audio low-latency.
                    try:
                        self._q.get_nowait()
                    except queue.Empty:
                        pass
                    self._q.put_nowait(data)
        except OSError:
            try:
                self._q.put_nowait(b"")
            except queue.Full:
                pass

    def read_chunk(self, timeout=0.1):
        """Return bytes on data, `b""` on EOF, or `None` on timeout."""
        if self._closed:
            return b""
        if not IS_WINDOWS:
            ready, _, _ = select.select([self._fd], [], [], timeout)
            if not ready:
                return None
            return os.read(self._fd, 4096)
        try:
            return self._q.get(timeout=timeout)
        except queue.Empty:
            return None

    def close(self):
        self._closed = True
        try:
            self._stream.close()
        except OSError:
            pass


def find_windows_capture_exe(which_fn=None):
    """Locate `maprisma-lights-capture.exe` next to current Python/exe or via env override."""
    override = os.environ.get("MAPRISMA_LIGHTS_CAPTURE", "")
    if override and os.path.isfile(override):
        return override
    here = os.path.dirname(os.path.abspath(__file__))
    parent = os.path.dirname(here)
    candidates = [
        os.path.join(parent, "runtime", "bin", "maprisma-lights-capture.exe"),
        os.path.join(parent, "bin", "maprisma-lights-capture.exe"),
        os.path.join(parent, "maprisma-lights-capture.exe"),
        os.path.join(parent, "windows_app", "target", "x86_64-pc-windows-msvc", "release", "maprisma-lights-capture.exe"),
        os.path.join(parent, "windows_app", "target", "release", "maprisma-lights-capture.exe"),
        os.path.join(parent, "windows_app", "target", "debug", "maprisma-lights-capture.exe"),
    ]
    for c in candidates:
        if os.path.isfile(c):
            return c
    return (which_fn or shutil.which)("maprisma-lights-capture.exe")


# ---------------------------------------------------------------------------
# Pure-Python mDNS (224.0.0.251:5353) + Hue SSDP (239.255.255.250:1900) discovery

def _build_mdns_ptr_query(service):
    """Build an RFC 6762 mDNS PTR query packet for `<service>.local`."""
    labels = [p.encode("ascii") for p in service.strip(".").split(".") if p] + [b"local"]
    qname = b"".join(bytes([len(lbl)]) + lbl for lbl in labels) + b"\x00"
    header = struct.pack(">HHHHHH", 0, 0, 1, 0, 0, 0)
    question = qname + struct.pack(">HH", 12, 1)  # TYPE=PTR (12), CLASS=IN (1)
    return header + question


def _read_dns_name(packet, offset):
    """Read a DNS compressed domain name and return `(dotted_name, next_offset)`."""
    labels = []
    jumped = False
    orig_next = offset
    seen = set()
    while offset < len(packet):
        if offset in seen:
            return "", len(packet)
        seen.add(offset)
        length = packet[offset]
        if length == 0:
            if not jumped:
                orig_next = offset + 1
            break
        if (length & 0xC0) == 0xC0:
            if offset + 1 >= len(packet):
                return "", len(packet)
            ptr = ((length & 0x3F) << 8) | packet[offset + 1]
            if not jumped:
                orig_next = offset + 2
            offset = ptr
            jumped = True
            continue
        offset += 1
        end = offset + length
        if end > len(packet):
            return "", len(packet)
        labels.append(packet[offset:end].decode("utf-8", "replace"))
        offset = end
        if not jumped:
            orig_next = end
    return ".".join(labels), orig_next


def parse_mdns_packet(packet):
    """Parse mDNS response packet and return `(ptrs, srvs, a_records)` dicts."""
    ptrs = []    # (service_instance, ptr_service_type)
    srvs = {}    # instance_lower -> (port, target_lower)
    a_recs = {}  # host_lower -> ipv4_str
    if len(packet) < 12:
        return ptrs, srvs, a_recs
    _, flags, qdcount, ancount, nscount, arcount = struct.unpack(">HHHHHH", packet[:12])
    if (flags & 0x8000) == 0:
        return ptrs, srvs, a_recs
    off = 12
    for _ in range(qdcount):
        _, off = _read_dns_name(packet, off)
        off += 4
        if off > len(packet):
            return ptrs, srvs, a_recs
    for _ in range(ancount + nscount + arcount):
        name, off = _read_dns_name(packet, off)
        if off + 10 > len(packet):
            break
        rtype, _rclass, _ttl, rdlen = struct.unpack(">HHIH", packet[off : off + 10])
        off += 10
        rdata_start = off
        rdata_end = off + rdlen
        if rdata_end > len(packet):
            break
        if rtype == 12:  # PTR
            target, _ = _read_dns_name(packet, rdata_start)
            if target:
                ptrs.append((target, name.lower()))
        elif rtype == 33 and rdlen >= 6:  # SRV
            _prio, _w, port = struct.unpack(">HHH", packet[rdata_start : rdata_start + 6])
            target, _ = _read_dns_name(packet, rdata_start + 6)
            if target:
                srvs[name.lower()] = (port, target.lower())
        elif rtype == 1 and rdlen == 4:  # A
            ip = socket.inet_ntoa(packet[rdata_start : rdata_start + 4])
            a_recs[name.lower()] = ip
        off = rdata_end
    return ptrs, srvs, a_recs


def browse_mdns_services(services, timeout=1.6):
    """Send mDNS PTR queries for `services` and return `[(service_type, name, ip, port), ...]`."""
    services = [s for s in services if s]
    if not services:
        return []
    ptrs = []
    srvs = {}
    a_recs = {}
    try:
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM, socket.IPPROTO_UDP)
        sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 2)
        sock.settimeout(0.25)
        for svc in services:
            sock.sendto(_build_mdns_ptr_query(svc), ("224.0.0.251", 5353))
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                data, sender = sock.recvfrom(8192)
            except socket.timeout:
                continue
            except OSError:
                break
            p, s, a = parse_mdns_packet(data)
            ptrs.extend(p)
            srvs.update(s)
            a_recs.update(a)
            for inst, _ in p:
                if inst.lower() in srvs and srvs[inst.lower()][1] not in a_recs:
                    a_recs[srvs[inst.lower()][1]] = sender[0]
        sock.close()
    except OSError:
        pass

    results = []
    seen = set()
    wanted = {f"{s.strip('.').lower()}.local": s for s in services}
    for inst, ptr_svc in ptrs:
        matched_svc = wanted.get(ptr_svc)
        if not matched_svc:
            continue
        srv = srvs.get(inst.lower())
        if not srv:
            continue
        port, target_host = srv
        ip = a_recs.get(target_host)
        if not ip:
            continue
        suffix = f".{ptr_svc}"
        friendly = inst[:-len(suffix)] if inst.lower().endswith(suffix) else inst
        key = (matched_svc, ip, port)
        if key not in seen:
            seen.add(key)
            results.append((matched_svc, friendly, ip, port))
    return results


def discover_hue_ssdp(timeout=1.2):
    """Best-effort SSDP M-SEARCH fallback to find Hue Bridges on Windows LANs."""
    msg = (
        "M-SEARCH * HTTP/1.1\r\n"
        "HOST: 239.255.255.250:1900\r\n"
        "MAN: \"ssdp:discover\"\r\n"
        "MX: 1\r\n"
        "ST: upnp:rootdevice\r\n\r\n"
    ).encode("ascii")
    found = {}
    try:
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sock.settimeout(0.3)
        sock.sendto(msg, ("239.255.255.250", 1900))
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                data, addr = sock.recvfrom(4096)
            except socket.timeout:
                continue
            except OSError:
                break
            text = data.decode("utf-8", "replace")
            low = text.lower()
            if "ipbridge" in low or "hue" in low:
                bid = ""
                for line in text.splitlines():
                    if line.lower().startswith("hue-bridgeid:"):
                        bid = line.split(":", 1)[1].strip()
                ip = addr[0]
                if ip not in found:
                    found[ip] = {"ip": ip, "name": bid or "Hue Bridge"}
        sock.close()
    except OSError:
        pass
    return list(found.values())
