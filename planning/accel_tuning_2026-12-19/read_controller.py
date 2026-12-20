"""Read-only: sends $I, $$ and ? to the grblHAL board and saves the replies. No motion, no writes.
Usage: python3 read_controller.py [/dev/ttyACM0]  -> dump_<time>.txt beside this file."""
import serial, sys, time, pathlib, datetime
port = sys.argv[1] if len(sys.argv) > 1 else "/dev/ttyACM0"
out = pathlib.Path(__file__).parent / f"dump_{datetime.datetime.now():%Y-%m-%d_%H%M}.txt"
s = serial.Serial(port, 115200, timeout=0.5)
time.sleep(0.5); s.reset_input_buffer()
def ask(cmd, wait=2.0):
    s.write(b"\n"); time.sleep(0.2); s.reset_input_buffer()   # clear any parser error state
    s.write(cmd.encode() + b"\n"); buf = b""; t = time.time()
    while time.time() - t < wait:
        buf += s.read(4096)
        if buf.rstrip().endswith((b"ok", b">")) and cmd != "$$": break
    return buf.decode(errors="replace")
text = "\n".join(f"### {c}\n{ask(c, 4.0 if c == '$$' else 1.5)}" for c in ["$I", "$$", "?"])
out.write_text(text); print(text); print("saved", out)
