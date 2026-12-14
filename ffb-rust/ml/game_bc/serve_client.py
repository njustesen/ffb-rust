"""Stands in for serve.py as an agent's model command when one batching server answers many games:

    python serve.py --ckpt X --listen 5701            (once)
    ffb-parity --arena ... --model-cmd "python serve_client.py 5701"

Relays the agent's JSON lines to the server and the replies back. It imports nothing heavy, so
it starts in a fraction of a second; the model lives in the server.
"""
import json
import socket
import sys


def main():
    sock = socket.create_connection(("127.0.0.1", int(sys.argv[1])))
    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    rfile = sock.makefile("rb")
    out = sys.stdout
    out.write(json.dumps({"ready": True}) + "\n")
    out.flush()
    for line in sys.stdin.buffer:
        sock.sendall(line if line.endswith(b"\n") else line + b"\n")
        # the record type is the first or the last key of the line (serde_json writes keys sorted)
        edges = line[:24] + line[-24:]
        if b'"t":"quit"' in edges:
            break
        if b'"t":"roster"' in edges:
            continue                                      # no reply to a roster line
        reply = rfile.readline()
        if not reply:
            break
        out.write(reply.decode("utf-8"))
        out.flush()
    sock.close()


if __name__ == "__main__":
    main()
