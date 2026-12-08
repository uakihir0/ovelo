# GL probe fixes evidence @ 8cb53209

- balancetheball.png — com.jeffliu.balancetheball rendering correctly:
  instructions, ball, target circle, reset label all drawn.
- Fixes in this commit range: glGetString on GL10 interface + GLES10/11
  static mirrors, GL_EXTENSIONS constant correction, eglQueryContext
  implementation (EGL10/EGL14 calling shapes).
- game2048 (KorGE ES1 path) still renders vertically squashed — deeper
  fixed-pipeline/viewport issue under investigation, see investigating.md.
