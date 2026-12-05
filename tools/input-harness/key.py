import ctypes, ctypes.util, sys, time
cg = ctypes.CDLL(ctypes.util.find_library("CoreGraphics"))
cg.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p
cg.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
cg.CFRelease.argtypes = [ctypes.c_void_p]
kc = int(sys.argv[1])
for down in (True, False):
    ev = cg.CGEventCreateKeyboardEvent(None, kc, down)
    cg.CGEventPost(0, ev)
    cg.CFRelease(ev)
    time.sleep(0.05)
