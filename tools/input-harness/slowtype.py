import ctypes, ctypes.util, sys, time
cg = ctypes.CDLL(ctypes.util.find_library("CoreGraphics"))
cg.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p
cg.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
cg.CGEventKeyboardSetUnicodeString.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_uint16)]
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
cg.CFRelease.argtypes = [ctypes.c_void_p]
for ch in sys.argv[1]:
    u = (ctypes.c_uint16 * 1)(ord(ch))
    for down in (True, False):
        ev = cg.CGEventCreateKeyboardEvent(None, 0, down)
        cg.CGEventKeyboardSetUnicodeString(ev, 1, u)
        cg.CGEventPost(0, ev)
        cg.CFRelease(ev)
    time.sleep(0.12)
print(f"slowtyped {len(sys.argv[1])}")
