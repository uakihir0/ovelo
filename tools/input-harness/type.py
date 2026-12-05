import ctypes, ctypes.util, sys
cg = ctypes.CDLL(ctypes.util.find_library("CoreGraphics"))
class CGPoint(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]
cg.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p
cg.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
cg.CGEventKeyboardSetUnicodeString.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_uint16)]
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
cg.CFRelease.argtypes = [ctypes.c_void_p]
text = sys.argv[1]
for ch in text:
    u = (ctypes.c_uint16 * 1)(ord(ch))
    for down in (True, False):
        ev = cg.CGEventCreateKeyboardEvent(None, 0, down)
        cg.CGEventKeyboardSetUnicodeString(ev, 1, u)
        cg.CGEventPost(0, ev)  # kCGHIDEventTap
        cg.CFRelease(ev)
print(f"typed {len(text)} chars")
