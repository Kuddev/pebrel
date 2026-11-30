"""Independent XGrabKey delivery control on the disposable X11 desktop."""
import ctypes
import ctypes.util
import json
import time


def observe(send):
    x = ctypes.CDLL(ctypes.util.find_library("X11"))
    signatures = {"XOpenDisplay": (ctypes.c_void_p, [ctypes.c_char_p]),
                  "XDefaultRootWindow": (ctypes.c_ulong, [ctypes.c_void_p]),
                  "XStringToKeysym": (ctypes.c_ulong, [ctypes.c_char_p]),
                  "XKeysymToKeycode": (ctypes.c_uint, [ctypes.c_void_p, ctypes.c_ulong]),
                  "XGrabKey": (ctypes.c_int, [ctypes.c_void_p, ctypes.c_int, ctypes.c_uint, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.c_int]),
                  "XUngrabKey": (ctypes.c_int, [ctypes.c_void_p, ctypes.c_int, ctypes.c_uint, ctypes.c_ulong]),
                  "XPending": (ctypes.c_int, [ctypes.c_void_p]),
                  "XNextEvent": (ctypes.c_int, [ctypes.c_void_p, ctypes.c_void_p]),
                  "XSync": (ctypes.c_int, [ctypes.c_void_p, ctypes.c_int]),
                  "XCloseDisplay": (ctypes.c_int, [ctypes.c_void_p])}
    for name,(result,args) in signatures.items():
        f=getattr(x,name); f.restype=result; f.argtypes=args
    display=x.XOpenDisplay(None)
    if not display: raise RuntimeError("reference X11 display unavailable")
    root=x.XDefaultRootWindow(display)
    key=x.XKeysymToKeycode(display,x.XStringToKeysym(b"p"))
    events=[]
    try:
        for locks in (0,2,16,18): x.XGrabKey(display,key,4|8|locks,root,False,1,1)
        x.XSync(display,False)
        send()
        end=time.monotonic()+3
        while time.monotonic()<end:
            while x.XPending(display):
                event=(ctypes.c_long*24)();x.XNextEvent(display,ctypes.byref(event))
                events.append(ctypes.cast(ctypes.byref(event),ctypes.POINTER(ctypes.c_int))[0])
            if 2 in events:break
            time.sleep(.02)
        return {"events":events,"pressed":2 in events}
    finally:
        for locks in (0,2,16,18):x.XUngrabKey(display,key,4|8|locks,root)
        x.XSync(display,False);x.XCloseDisplay(display)
