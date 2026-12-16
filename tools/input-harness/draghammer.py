#!/usr/bin/env python3
# draghammer.py — alternating up/down drag loop for scroll churn.
# usage: python3 draghammer.py [duration_seconds]
# Exercises continuous compose animation + input dispatch — the
# vmlock soak workload (cont.7860/7861).
import ctypes, time, sys
cg = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
class CGPoint(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]
cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, CGPoint, ctypes.c_uint32]
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
def drag(x, y0, y1):
    X = 620 + x
    down = cg.CGEventCreateMouseEvent(None, 1, CGPoint(X, 99 + y0), 0)
    cg.CGEventPost(0, down)
    for i in range(1, 10):
        t = i / 9.0
        e = cg.CGEventCreateMouseEvent(None, 6, CGPoint(X, 99 + y0 + (y1 - y0) * t), 0)
        cg.CGEventPost(0, e)
        time.sleep(0.03)
    up = cg.CGEventCreateMouseEvent(None, 2, CGPoint(X, 99 + y1), 0)
    cg.CGEventPost(0, up)
dur = float(sys.argv[1]) if len(sys.argv) > 1 else 240
t0 = time.time()
n = 0
while time.time() - t0 < dur:
    drag(180.0, 500.0, 120.0)  # up = scroll down
    time.sleep(0.4)
    drag(180.0, 120.0, 500.0)  # down = scroll up
    time.sleep(0.4)
    n += 1
print(f"hammer done {n} cycles")
