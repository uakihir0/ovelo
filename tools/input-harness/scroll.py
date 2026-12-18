#!/usr/bin/env python3
# scroll.py — scroll-wheel events at a position inside the ovelo window.
# usage: python3 scroll.py <content_x> <content_y> <clicks> (negative = scroll down/reveal below)
import ctypes, sys, time
cg = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
class CGPoint(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]
cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, CGPoint, ctypes.c_uint32]
cg.CGEventCreateScrollWheelEvent.restype = ctypes.c_void_p
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
x, y, clicks = float(sys.argv[1]), float(sys.argv[2]), int(sys.argv[3])
X, Y = 620 + x, 131 + y
# move mouse into position first
mv = cg.CGEventCreateMouseEvent(None, 5, CGPoint(X, Y), 0)
cg.CGEventPost(0, mv)
time.sleep(0.05)
for i in range(abs(clicks)):
    d = 1 if clicks > 0 else -1
    ev = cg.CGEventCreateScrollWheelEvent(None, 0, 1, d * -3)
    cg.CGEventPost(0, ev)
    time.sleep(0.03)
print(f"scrolled {clicks}")
