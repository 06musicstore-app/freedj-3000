#!/usr/bin/env python3
"""Run commands on the handheld over USB Link.

USB Link (UsbLink.sh, on the handheld) makes the OTG port a USB network
adapter and has a root shell dial this computer at 10.55.0.1:4444 every two
seconds.  This waits for that call (listening on the cable's address only),
runs the command, prints its output and hangs up.

    deploy/r36/r36sh.py 'dmesg | tail'
    deploy/r36/r36sh.py --put build/opendeck /storage/roms/ports/opendeck/opendeck

The computer's end of the cable needs 10.55.0.1/24 (deploy/r36/README.md).
"""
import base64, os, socket, sys, time, uuid

# The cable's address, or this computer's LAN address when the handheld is
# on the network (R36SH_HOST=192.168.68.64).
HOST, PORT = os.environ.get("R36SH_HOST", "10.55.0.1"), 4444


def call(cmd: str, limit: float = 60.0) -> str:
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind((HOST, PORT))
    srv.listen(1)
    srv.settimeout(15)
    conn, _ = srv.accept()
    srv.close()
    tag = uuid.uuid4().hex[:8]
    conn.sendall(f"echo BEGIN{tag}; {{ {cmd}\n}} 2>&1; echo END{tag}; exit\n".encode())
    conn.settimeout(limit)
    buf = b""
    t0 = time.time()
    while time.time() - t0 < limit:
        try:
            d = conn.recv(65536)
        except socket.timeout:
            break
        if not d:
            break
        buf += d
        if f"END{tag}".encode() in buf.split(f"BEGIN{tag}".encode())[-1]:
            break
    conn.close()
    out = buf.decode("latin1")
    return out.split(f"BEGIN{tag}")[-1].split(f"END{tag}")[0].strip("\r\n") if f"BEGIN{tag}" in out else out


def put(local: str, remote: str) -> str:
    """Copy a file over, then check its size and MD5 against the local file.
    The handheld pulls it in one stream from a one-shot server here (port
    4445; bash's /dev/tcp reads fine, it is only reading *commands* from a
    socket that crashes it).  Small files could go as base64 (no base64 tool
    there: openssl decodes); one stream is minutes faster for a 19 MB build."""
    import hashlib, threading
    data = open(local, "rb").read()
    tmp = remote + ".part"

    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind((HOST, PORT + 1))
    srv.listen(1)
    srv.settimeout(60)

    def serve():
        try:
            c, _ = srv.accept()
            c.sendall(data)
            c.close()
        except OSError:
            pass
        finally:
            srv.close()

    t = threading.Thread(target=serve, daemon=True)
    t.start()
    call(f"$(command -v bash) --norc --noprofile -c 'cat </dev/tcp/{HOST}/{PORT + 1} >\"{tmp}\"'", limit=300)
    t.join(5)
    want = hashlib.md5(data).hexdigest()
    got = call(f"md5sum '{tmp}' | cut -d' ' -f1").strip()
    if got != want:
        call(f"rm -f '{tmp}'")
        raise SystemExit(f"upload of {local} failed: {got!r} != {want} (left {remote} as it was)")
    return call(f"mv '{tmp}' '{remote}' && chmod +x '{remote}' 2>/dev/null; ls -l '{remote}'")


if __name__ == "__main__":
    if len(sys.argv) >= 4 and sys.argv[1] == "--put":
        print(put(sys.argv[2], sys.argv[3]))
    else:
        print(call(" ".join(sys.argv[1:]) or "id"))
