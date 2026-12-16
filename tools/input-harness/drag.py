#!/usr/bin/env python3
# drag.py — one CGEvent left-drag inside the ovelo window.
# usage: python3 drag.py <content_x> <y0> <y1>
# Content coordinates: x in the 360-wide content area, y in the
# 780-tall content area (below the 32px chrome). Move events are
# spaced 30ms — faster sequences coalesce and the drag collapses
# to its end position (input-harness README).
import ctypes, time, sys
cg = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
class CGPoint(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]
cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, CGPoint, ctypes.c_uint32]
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
x, y0, y1 = float(sys.argv[1]), float(sys.argv[2]), float(sys.argv[3])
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
