#!/usr/bin/env python3
"""Loopback-only IMAP/SMTP fixture, with a temporary trusted CA. Linux/OpenSSL."""
import argparse
import base64
from email import policy
from email.parser import BytesParser
import os
from pathlib import Path
import re
import shlex
import socketserver
import ssl
import subprocess
import tempfile
import threading

ROOT = Path(__file__).resolve().parents[1]
RAW = (b"From: Sender <sender@example.invalid>\r\n"
       b"To: fixture@example.invalid, other@example.invalid\r\n"
       b"Subject: Fixture message\r\n"
       b"Date: Fri, 27 Nov 2026 00:00:00 +0000\r\n"
       b"Message-ID: <fixture-1@example.invalid>\r\n"
       b"MIME-Version: 1.0\r\n"
       b"Content-Type: multipart/mixed; boundary=fixture-mixed\r\n\r\n"
       b"--fixture-mixed\r\nContent-Type: multipart/alternative; boundary=fixture-alt\r\n\r\n"
       b"--fixture-alt\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nFixture body.\r\n"
       b"--fixture-alt\r\nContent-Type: text/html; charset=utf-8\r\n\r\n"
       b"<p><b>Fixture HTML.</b><img src='https://tracker.invalid/a'></p>\r\n"
       b"--fixture-alt--\r\n"
       b"--fixture-mixed\r\nContent-Type: text/plain\r\n"
       b"Content-Disposition: attachment; filename=incoming.txt\r\n"
       b"Content-Transfer-Encoding: base64\r\n\r\nYWJj\r\n"
       b"--fixture-mixed--\r\n")
MAILBOXES = {"INBOX": {1: {"raw": RAW, "flags": set()}},
             "Sent": {}, "Archive": {}, "Trash": {}}
ROLES = {"INBOX": "\\HasNoChildren", "Sent": "\\Sent",
         "Archive": "\\Archive", "Trash": "\\Trash"}
UIDNEXTS = {name: max(box, default=0)+1 for name, box in MAILBOXES.items()}
DELIVERIES = []
REJECTED = []
LOCK = threading.Lock()
POP_COMMANDS = []
POP_UIDL_COUNT = 0
CAL_REPORTS = 0
ICS = (
    "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\n"
    "UID:fixture-meeting@example.invalid\r\nDTSTART:20261201T080000Z\r\n"
    "DTEND:20261201T090000Z\r\nSUMMARY:Fixture meeting\r\n"
    "ORGANIZER:mailto:host@example.invalid\r\nATTENDEE:mailto:fixture@example.invalid\r\n"
    "SEQUENCE:1\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
)
POP_RAW = (
    b"From: Host <host@example.invalid>\r\nTo: fixture@example.invalid\r\n"
    b"Subject: POP fixture invitation\r\nMIME-Version: 1.0\r\n"
    b"Content-Type: multipart/mixed; boundary=pop-boundary\r\n\r\n"
    b"--pop-boundary\r\nContent-Type: text/plain\r\n\r\n.dot fixture\r\n"
    b"--pop-boundary\r\nContent-Type: text/calendar; method=REQUEST\r\n\r\n"
    + ICS.encode("ascii") + b"--pop-boundary--\r\n"
)

class TLSFixture(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True
    def __init__(self, handler, context):
        self.context = context
        super().__init__(("127.0.0.1", 0), handler)
    def get_request(self):
        conn, addr = super().get_request()
        conn.settimeout(10)
        try:
            return self.context.wrap_socket(conn, server_side=True), addr
        except Exception:
            conn.close()
            raise

class Handler(socketserver.StreamRequestHandler):
    def line(self, value):
        if isinstance(value, str):
            value = value.encode("ascii")
        self.wfile.write(value + b"\r\n")
        self.wfile.flush()

class IMAP(Handler):
    def handle(self):
        self.line("* OK EX Mail local IMAP fixture")
        selected = "INBOX"
        while True:
            raw = self.rfile.readline()
            if not raw:
                return
            parts = shlex.split(raw.decode("ascii").strip())
            if len(parts) < 2:
                return
            tag, command, *args = parts
            cmd = command.upper()
            ok = True
            with LOCK:
                if cmd == "CAPABILITY":
                    self.line("* CAPABILITY IMAP4rev1 MOVE UIDPLUS IDLE")
                elif cmd == "LOGIN":
                    ok = args == ["fixture@example.invalid", "fixture-only-secret"]
                elif cmd == "LIST":
                    for name, role in ROLES.items():
                        self.line(f'* LIST ({role}) "/" "{name}"')
                elif cmd == "CREATE" and len(args) == 1:
                    name = args[0]
                    if name in MAILBOXES:
                        ok = False
                    else:
                        MAILBOXES[name] = {}
                        UIDNEXTS[name] = 1
                        ROLES[name] = ""
                elif cmd == "RENAME" and len(args) == 2:
                    src, dest = args
                    if src not in MAILBOXES or dest in MAILBOXES:
                        ok = False
                    else:
                        MAILBOXES[dest] = MAILBOXES.pop(src)
                        UIDNEXTS[dest] = UIDNEXTS.pop(src)
                        ROLES[dest] = ROLES.pop(src)
                elif cmd == "DELETE" and len(args) == 1:
                    name = args[0]
                    if name not in MAILBOXES or MAILBOXES[name] or name == "INBOX":
                        ok = False
                    else:
                        del MAILBOXES[name]
                        del UIDNEXTS[name]
                        del ROLES[name]
                elif cmd in ("SELECT", "EXAMINE"):
                    selected = args[0]
                    if selected not in MAILBOXES:
                        ok = False
                    else:
                        self.line("* FLAGS (\\Seen \\Flagged \\Deleted)")
                        self.line(f"* {len(MAILBOXES[selected])} EXISTS")
                        self.line("* 0 RECENT")
                        self.line("* OK [UIDVALIDITY 100] Stable fixture")
                        self.line(f"* OK [UIDNEXT {UIDNEXTS[selected]}] Next UID")
                        self.line(f"{tag} OK [{'READ-ONLY' if cmd == 'EXAMINE' else 'READ-WRITE'}] Selected")
                        continue
                elif cmd == "APPEND" and args:
                    name = args[0]
                    literal = re.search(rb"\{(\d+)\}\r\n$", raw)
                    if name != "Sent" or not literal:
                        ok = False
                    else:
                        self.line("+ Send literal")
                        size = int(literal.group(1))
                        message = self.rfile.read(size)
                        terminator = self.rfile.readline()
                        if len(message) != size or terminator != b"\r\n":
                            ok = False
                        else:
                            MAILBOXES[name][UIDNEXTS[name]] = {"raw": message, "flags": {"\\Seen"}}
                            UIDNEXTS[name] += 1
                elif cmd == "UID" and args:
                    op = args[0].upper()
                    box = MAILBOXES[selected]
                    if op == "SEARCH":
                        cond = " ".join(args[1:]).upper()
                        ids = list(box)
                        if "UNSEEN" in cond:
                            ids = [i for i in ids if "\\Seen" not in box[i]["flags"]]
                        if "FLAGGED" in cond:
                            ids = [i for i in ids if "\\Flagged" in box[i]["flags"]]
                        if cond.startswith("UID "):
                            bounds = cond.split()[1].split(":")
                            lo = int(bounds[0])
                            hi = int(bounds[-1])
                            ids = [i for i in ids if lo <= i <= hi]
                        self.line("* SEARCH" + (" " + " ".join(map(str, ids)) if ids else ""))
                    elif op == "FETCH":
                        for uid in map(int, args[1].split(",")):
                            if uid not in box:
                                continue
                            msg = box[uid]["raw"]
                            seq = list(box).index(uid) + 1
                            self.line(f"* {seq} FETCH (UID {uid} BODY[] {{{len(msg)}}}")
                            self.wfile.write(msg + b")\r\n")
                            self.wfile.flush()
                    elif op == "STORE":
                        uid = int(args[1])
                        if uid not in box:
                            ok = False
                        else:
                            operation = args[2]
                            # Use the original command, not shlex, to retain the flag's backslash.
                            match = re.search(rb"\((\\Seen|\\Flagged)\)", raw, re.I)
                            if not match:
                                ok = False
                            else:
                                flag = "\\Seen" if match.group(1).lower() == b"\\seen" else "\\Flagged"
                                flags = box[uid]["flags"]
                                if operation.startswith("+"):
                                    flags.add(flag)
                                else:
                                    flags.discard(flag)
                                self.line(f"* {list(box).index(uid)+1} FETCH (UID {uid} FLAGS ({' '.join(sorted(flags))}))")
                    elif op == "MOVE":
                        uid = int(args[1])
                        dest = args[2]
                        if uid not in box or dest not in MAILBOXES:
                            ok = False
                        else:
                            seq = list(box).index(uid)+1
                            target_uid = UIDNEXTS[dest]
                            MAILBOXES[dest][target_uid] = box.pop(uid)
                            UIDNEXTS[dest] += 1
                            if dest != "NoMapping":
                                self.line(f"* OK [COPYUID 100 {uid} {target_uid}] Moved")
                            self.line(f"* {seq} EXPUNGE")
                    else:
                        ok = False
                elif cmd == "IDLE":
                    self.line("+ idling")
                    self.line(f"* {len(MAILBOXES[selected])} EXISTS")
                    done = self.rfile.readline()
                    ok = done.strip().upper() == b"DONE"
                elif cmd == "LOGOUT":
                    self.line("* BYE Local fixture")
                    self.line(f"{tag} OK Logout")
                    return
                elif cmd != "NOOP":
                    ok = False
            self.line(f"{tag} {'OK' if ok else 'NO'} Fixture response")

class SMTP(Handler):
    def handle(self):
        self.line("220 localhost EX Mail local SMTP fixture")
        authenticated = False
        recipients = []
        while True:
            raw = self.rfile.readline()
            if not raw:
                return
            text = raw.decode("ascii", errors="replace").strip()
            command, _, value = text.partition(" ")
            command = command.upper()
            if command in ("EHLO", "HELO"):
                self.line("250-localhost")
                self.line("250-AUTH PLAIN")
                self.line("250 8BITMIME")
            elif command == "AUTH" and value.startswith("PLAIN"):
                _, _, token = value.partition(" ")
                if not token:
                    self.line("334 ")
                    token = self.rfile.readline().decode("ascii").strip()
                try:
                    decoded = base64.b64decode(token).split(b"\0")
                    authenticated = decoded[-2:] == [b"fixture@example.invalid", b"fixture-only-secret"]
                except Exception:
                    authenticated = False
                self.line("235 2.7.0 Authenticated" if authenticated else "535 5.7.8 Invalid fixture credentials")
            elif command == "MAIL" and authenticated:
                recipients = []
                self.line("250 OK")
            elif command == "RCPT" and authenticated:
                if "reject@example.invalid" in value:
                    with LOCK:
                        REJECTED.append(value)
                    self.line("550 5.1.1 Fixture rejection")
                else:
                    recipients.append(value)
                    self.line("250 OK")
            elif command == "DATA" and authenticated and recipients:
                self.line("354 Finish with dot")
                data = []
                while True:
                    line = self.rfile.readline()
                    if not line:
                        return
                    if line == b".\r\n":
                        break
                    data.append(line[1:] if line.startswith(b"..") else line)
                with LOCK:
                    DELIVERIES.append((recipients[:], b"".join(data)))
                self.line("250 2.0.0 Accepted locally")
            elif command in ("NOOP", "RSET"):
                self.line("250 OK")
            elif command == "QUIT":
                self.line("221 Bye")
                return
            else:
                self.line("500 Unsupported fixture command")

class POP3(Handler):
    def handle(self):
        global POP_UIDL_COUNT
        self.line("+OK loopback POP3")
        user_ok = False
        auth = False
        while True:
            line = self.rfile.readline()
            if not line:
                return
            cmd, _, arg = line.decode("ascii").strip().partition(" ")
            cmd = cmd.upper()
            with LOCK:
                POP_COMMANDS.append(cmd)
                if cmd == "USER":
                    user_ok = arg == "fixture@example.invalid"
                    self.line("+OK" if user_ok else "-ERR")
                elif cmd == "PASS":
                    auth = user_ok and arg == "fixture-only-secret"
                    self.line("+OK" if auth else "-ERR")
                elif cmd == "UIDL" and auth:
                    POP_UIDL_COUNT += 1
                    self.line("+OK UIDL")
                    if POP_UIDL_COUNT <= 3:
                        self.line("1 stable-pop-uid")
                    self.line(".")
                elif cmd == "RETR" and auth and arg == "1":
                    self.line("+OK message")
                    for row in POP_RAW.splitlines(keepends=True):
                        self.wfile.write((b"." if row.startswith(b".") else b"") + row)
                    self.line(".")
                elif cmd == "QUIT":
                    self.line("+OK bye")
                    return
                else:
                    self.line("-ERR unsupported fixture command")

class CalDAV(Handler):
    def handle(self):
        global CAL_REPORTS
        request = self.rfile.readline().decode("ascii").strip()
        headers = {}
        while True:
            line = self.rfile.readline()
            if line in (b"", b"\r\n"):
                break
            key, value = line.decode("ascii").split(":", 1)
            headers[key.lower()] = value.strip()
        body = self.rfile.read(int(headers.get("content-length", "0")))
        expected = "Basic " + base64.b64encode(b"fixture@example.invalid:fixture-only-secret").decode("ascii")
        valid = request.startswith("REPORT /calendar/ ") and headers.get("authorization") == expected and headers.get("depth") == "1" and b"calendar-query" in body and b"calendar-data" in body
        with LOCK:
            CAL_REPORTS += 1
            status = "200 OK" if CAL_REPORTS == 1 else "404 Not Found"
        if valid:
            xml = (
                '<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">'
                '<d:response><d:href>/calendar/fixture.ics</d:href><d:propstat><d:prop>'
                '<c:calendar-data><![CDATA[' + ICS + ']]></c:calendar-data></d:prop>'
                '<d:status>HTTP/1.1 ' + status + '</d:status></d:propstat></d:response></d:multistatus>'
            ).encode("utf-8")
            code = "207 Multi-Status"
        else:
            xml = b"invalid fixture request"
            code = "400 Bad Request"
        self.wfile.write(("HTTP/1.1 " + code + "\r\nContent-Type: application/xml\r\nContent-Length: " + str(len(xml)) + "\r\nConnection: close\r\n\r\n").encode("ascii") + xml)
        self.wfile.flush()

def run():
    parser = argparse.ArgumentParser()
    parser.add_argument("--vendored", action="store_true", help="Build native-tls with vendored OpenSSL")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="mail-ex-fixture-") as tmp:
        path = Path(tmp)
        def openssl(*command):
            subprocess.run(["openssl", *command], cwd=path, check=True,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                "-subj", "/CN=EX Mail Fixture CA", "-keyout", "ca.key", "-out", "ca.crt",
                "-addext", "basicConstraints=critical,CA:TRUE")
        openssl("req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=localhost",
                "-keyout", "server.key", "-out", "server.csr")
        (path / "extensions.cnf").write_text(
            "subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE\n")
        openssl("x509", "-req", "-in", "server.csr", "-CA", "ca.crt", "-CAkey", "ca.key",
                "-CAcreateserial", "-days", "1", "-out", "server.crt", "-extfile", "extensions.cnf")
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(path / "server.crt", path / "server.key")
        with TLSFixture(IMAP, context) as imap, TLSFixture(SMTP, context) as smtp, TLSFixture(POP3, context) as pop, TLSFixture(CalDAV, context) as cal:
            for server in (imap, smtp, pop, cal):
                threading.Thread(target=server.serve_forever, daemon=True).start()
            env = os.environ.copy()
            env.update(SSL_CERT_FILE=str(path / "ca.crt"),
                       MAIL_EX_FIXTURE_IMAP_PORT=str(imap.server_address[1]),
                       MAIL_EX_FIXTURE_SMTP_PORT=str(smtp.server_address[1]),
                       MAIL_EX_FIXTURE_POP_PORT=str(pop.server_address[1]),
                       MAIL_EX_FIXTURE_CAL_PORT=str(cal.server_address[1]),
                       NO_PROXY="localhost,127.0.0.1", no_proxy="localhost,127.0.0.1")
            command = ["cargo", "test", "--manifest-path", str(ROOT / "core/Cargo.toml"),
                       "--test", "protocol_fixture"]
            if args.vendored:
                command.extend(["--features", "native-tls/vendored"])
            command.extend(["--", "--ignored", "--nocapture"])
            try:
                subprocess.run(command, cwd=ROOT, env=env, check=True)
                assert len(DELIVERIES) == 2, "Expected one IMAP-account delivery and one POP3-account delivery"
                assert POP_COMMANDS.count("RETR") == 1 and "DELE" not in POP_COMMANDS, "POP3 must retrieve once and never delete"
                assert CAL_REPORTS == 2, "Expected successful and incomplete CalDAV reports"
                assert len(REJECTED) == 1, "Rejected outbox delivery must not automatically retry"
                recipients, payload = next((r, p) for r, p in DELIVERIES if b"Subject: Fixture delivery" in p)
                assert any(b"Subject: POP fixture sent" in p for _, p in DELIVERIES)
                assert any("receiver@example.invalid" in r for r in recipients)
                assert any("hidden@example.invalid" in r for r in recipients)
                assert not re.search(rb"(?im)^Bcc:", payload), "Bcc leaked into MIME headers"
                assert len(MAILBOXES["Sent"]) == 1, "Expected one optional IMAP APPEND"
                sent_payload = next(iter(MAILBOXES["Sent"].values()))["raw"]
                for data in (payload, sent_payload):
                    msg = BytesParser(policy=policy.default).parsebytes(data)
                    assert msg["Bcc"] is None, "Bcc leaked into a stored MIME header"
                    assert msg.get_body(preferencelist=("plain",)).get_content().strip() == "Local test only."
                    html = msg.get_body(preferencelist=("html",)).get_content()
                    assert "<strong>Local test only.</strong>" in html and "tracker.invalid" not in html
                    attachments = list(msg.iter_attachments())
                    assert len(attachments) == 1
                    assert attachments[0].get_filename() == "fixture.bin"
                    assert attachments[0].get_payload(decode=True) == b"\x00\xffABC\n\r\n"
                print("Local TLS IMAP/SMTP, safe HTML, byte-exact MIME attachments, APPEND, MOVE, flags, draft, Bcc durable outbox, POP3 and CalDAV fixtures passed.")
            finally:
                imap.shutdown()
                smtp.shutdown()
                pop.shutdown()
                cal.shutdown()

if __name__ == "__main__":
    run()
