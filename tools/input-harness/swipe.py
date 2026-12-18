import ctypes, sys, time
# swipe.py x0 y0 x1 y1 — global coords mouse drag
x0,y0,x1,y1 = [float(a) for a in sys.argv[1:5]]
cg = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
class CGPoint(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]
cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, CGPoint, ctypes.c_uint32]
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
# types: down=1, up=2, dragged=6
cg.CGEventPost(0, cg.CGEventCreateMouseEvent(None, 1, CGPoint(x0,y0), 0))
time.sleep(0.05)
steps = 25
for i in range(1, steps+1):
    x = x0 + (x1-x0)*i/steps
    y = y0 + (y1-y0)*i/steps
    cg.CGEventPost(0, cg.CGEventCreateMouseEvent(None, 6, CGPoint(x,y), 0))
    time.sleep(0.02)
cg.CGEventPost(0, cg.CGEventCreateMouseEvent(None, 2, CGPoint(x1,y1), 0))
print("swiped")
